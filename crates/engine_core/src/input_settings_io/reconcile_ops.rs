//! Coalescing and orthogonal pad/binding supersession rules for input recovery ops.

use input::{GameAction, InputEditOp, PlayerId, PlayerSource};

use super::reconcile_effects::{
    clears_legacy_direction, push_reorder, push_set_legacy_axis, update_clear_flags,
    update_rebind_provenance,
};
use super::reconcile_replay::DirectActionEdit;

#[derive(Clone)]
pub(super) enum ReconcileOp {
    AssignPad { player: PlayerId, pad: Option<u32>, policy: Option<Vec<GameAction>>, swapped_with: Option<PlayerId> },
    Rebind {
        player: PlayerId, action: GameAction, source: PlayerSource,
        keep_alternates: Vec<PlayerSource>, swapped_in: Option<(PlayerId, GameAction, PlayerSource)>,
    },
    AssignPadAndRebind {
        player: PlayerId, pad_id: u32, action: GameAction, source: PlayerSource,
        policy: Option<Vec<GameAction>>, keep_alternates: Vec<PlayerSource>,
        swapped_with: Option<PlayerId>, swapped_in: Option<(PlayerId, GameAction, PlayerSource)>,
    },
    ResetPlayer { player: PlayerId, policy: Option<Vec<GameAction>>, swapped_with: Option<PlayerId> },
    ReplacePlayer {
        player: PlayerId, pad: Option<u32>, bindings: Vec<(GameAction, Vec<PlayerSource>)>,
        legacy_implicit_axes: u8, shared_with_peers: Vec<(PlayerId, GameAction, PlayerSource)>,
    },
    DirectAction(DirectActionEdit),
}

impl ReconcileOp {
    pub(super) fn target_player(&self) -> PlayerId {
        match self {
            Self::AssignPad { player, .. }
            | Self::Rebind { player, .. }
            | Self::AssignPadAndRebind { player, .. }
            | Self::ResetPlayer { player, .. }
            | Self::ReplacePlayer { player, .. } => *player,
            Self::DirectAction(edit) => edit.player,
        }
    }

    pub(super) fn is_pad_op(&self) -> bool {
        matches!(
            self,
            Self::AssignPad { .. } | Self::AssignPadAndRebind { .. } | Self::ReplacePlayer { .. }
        )
    }

    pub(super) fn swapped_peer(&self) -> Option<PlayerId> {
        match self {
            Self::AssignPad { swapped_with, .. }
            | Self::AssignPadAndRebind { swapped_with, .. }
            | Self::ResetPlayer { swapped_with, .. } => *swapped_with,
            _ => None,
        }
    }

    pub(super) fn claimed_pad(&self) -> Option<u32> {
        match self {
            Self::AssignPad { pad, .. } | Self::ReplacePlayer { pad, .. } => *pad,
            Self::AssignPadAndRebind { pad_id, .. } => Some(*pad_id),
            Self::ResetPlayer { player, .. } => Some(player.index() as u32),
            _ => None,
        }
    }

    pub(super) fn supersedes_pad(&self, earlier: &Self) -> bool {
        let same_player_pad_op = self.target_player() == earlier.target_player()
            && matches!(
                self,
                Self::AssignPad { .. }
                    | Self::AssignPadAndRebind { .. }
                    | Self::ResetPlayer { .. }
                    | Self::ReplacePlayer { .. }
            );
        let same_pad_claimed =
            self.claimed_pad().is_some() && self.claimed_pad() == earlier.claimed_pad();
        same_player_pad_op || same_pad_claimed
    }

    pub(super) fn claimed_sources(&self) -> Vec<(PlayerId, PlayerSource)> {
        match self {
            Self::Rebind { player, source, .. }
            | Self::AssignPadAndRebind { player, source, .. } => vec![(*player, *source)],
            Self::ReplacePlayer { player, bindings, .. } => bindings
                .iter()
                .flat_map(|(_, sources)| sources.iter().copied())
                .map(|source| (*player, source))
                .collect(),
            Self::ResetPlayer { player, .. } => input::default_player_template(player.index())
                .all_bindings()
                .flat_map(|(_, sources)| sources.iter().copied())
                .filter(|source| !input::is_reserved_source(*source))
                .map(|source| (*player, source))
                .collect(),
            Self::DirectAction(edit) => edit.added.iter().copied().map(|source| (edit.player, source)).collect(),
            Self::AssignPad { .. } => Vec::new(),
        }
    }

    pub(super) fn shares_control_with(
        &self,
        other_player: PlayerId,
        other_action: GameAction,
        source: PlayerSource,
    ) -> bool {
        let physical = source.physical_control();
        let list = match self {
            Self::DirectAction(later) => later.shared_with.as_slice(),
            Self::ReplacePlayer { shared_with_peers, .. } => shared_with_peers.as_slice(),
            _ => return false,
        };
        list.iter().any(|&(peer, peer_action, shared_src)| {
            peer == other_player
                && peer_action == other_action
                && shared_src.physical_control() == physical
        })
    }

    pub(super) fn supersedes_binding(&self, earlier: &Self) -> bool {
        let later_claims = self.claimed_sources();
        if !later_claims.is_empty() {
            let earlier_claims = earlier.claimed_sources();
            let earlier_action = match earlier {
                Self::DirectAction(edit) => Some(edit.action),
                Self::Rebind { action, .. } | Self::AssignPadAndRebind { action, .. } => Some(*action),
                _ => None,
            };
            if !earlier_claims.is_empty()
                && earlier_claims.iter().all(|&(earlier_player, earlier_source)| {
                    let shared = earlier_action.is_some_and(|act| {
                        self.shares_control_with(earlier_player, act, earlier_source)
                    });
                    !shared
                        && later_claims.iter().any(|&(later_player, later_source)| {
                            later_source.physical_control() == earlier_source.physical_control()
                                && (!earlier_source.is_pad_source() || later_player == earlier_player)
                        })
                })
                && !matches!(earlier, Self::ResetPlayer { .. } | Self::ReplacePlayer { .. })
                && !matches!(earlier, Self::DirectAction(edit) if !edit.removed.is_empty())
            {
                return true;
            }
        }
        if self.target_player() != earlier.target_player() {
            return false;
        }
        match (self, earlier) {
            (Self::ResetPlayer { .. } | Self::ReplacePlayer { .. }, _) => true,
            (
                Self::Rebind { action, source, keep_alternates, .. }
                | Self::AssignPadAndRebind { action, source, keep_alternates, .. },
                Self::Rebind {
                    action: earlier_action,
                    source: earlier_source,
                    ..
                }
                | Self::AssignPadAndRebind {
                    action: earlier_action,
                    source: earlier_source,
                    ..
                },
            ) => {
                action == earlier_action
                    && source.source_class() == earlier_source.source_class()
                    && (*earlier_source == *source || !keep_alternates.contains(earlier_source))
            }
            (
                Self::Rebind { action, source, keep_alternates, .. }
                | Self::AssignPadAndRebind { action, source, keep_alternates, .. },
                Self::DirectAction(edit),
            ) => {
                edit.action == *action
                    && !edit.cleared_action
                    && !edit.reorder_to_local
                    && (edit.legacy_axis_override.is_none()
                        || matches!(source, PlayerSource::PadAxis(..)))
                    && edit
                        .cleared_classes
                        .iter()
                        .all(|class| *class == source.source_class())
                    && edit.added.iter().all(|direct_source| {
                        direct_source.source_class() == source.source_class()
                            && (*direct_source == *source || !keep_alternates.contains(direct_source))
                    })
                    && edit
                        .removed
                        .iter()
                        .all(|direct_source| direct_source.source_class() == source.source_class())
            }
            (
                Self::DirectAction(later_edit),
                Self::Rebind { action, source, .. }
                | Self::AssignPadAndRebind { action, source, .. },
            ) => later_edit.action == *action && later_edit.removed.contains(source),
            (Self::DirectAction(later_edit), Self::DirectAction(earlier_edit)) => {
                later_edit.action == earlier_edit.action
                    && (!earlier_edit.cleared_action || later_edit.cleared_action)
                    && (!earlier_edit.reorder_to_local || later_edit.reorder_to_local)
                    && (earlier_edit.legacy_axis_override.is_none()
                        || later_edit.legacy_axis_override.is_some())
                    && earlier_edit.cleared_classes.iter().all(|class| {
                        later_edit.cleared_action || later_edit.cleared_classes.contains(class)
                    })
                    && earlier_edit
                        .added
                        .iter()
                        .all(|source| later_edit.removed.contains(source))
                    && earlier_edit
                        .removed
                        .iter()
                        .all(|source| later_edit.added.contains(source))
            }
            _ => false,
        }
    }

    pub(super) fn is_fully_superseded(&self, pad_superseded: bool, binding_superseded: bool) -> bool {
        match self {
            Self::AssignPad { .. } => pad_superseded,
            Self::Rebind { .. } | Self::DirectAction(_) => binding_superseded,
            Self::AssignPadAndRebind { .. }
            | Self::ResetPlayer { .. }
            | Self::ReplacePlayer { .. } => pad_superseded && binding_superseded,
        }
    }

    pub(super) fn swapped_in_entry(&self) -> Option<(PlayerId, GameAction, PlayerSource)> {
        match self {
            Self::Rebind { swapped_in, .. } | Self::AssignPadAndRebind { swapped_in, .. } => {
                *swapped_in
            }
            _ => None,
        }
    }

    fn is_barrier_for(&self, player: PlayerId, action: GameAction, moving_addition: bool) -> bool {
        match self {
            Self::ResetPlayer { player: other, swapped_with, .. } => {
                moving_addition || *other == player || *swapped_with == Some(player)
            }
            Self::ReplacePlayer { player: other, .. } => moving_addition || *other == player,
            Self::Rebind { player: other, action: other_action, swapped_in, .. }
            | Self::AssignPadAndRebind { player: other, action: other_action, swapped_in, .. } => {
                moving_addition
                    || (*other == player && *other_action == action)
                    || swapped_in.is_some_and(|(swap_player, swap_action, _)| {
                        swap_player == player && swap_action == action
                    })
            }
            Self::AssignPad { player: other, pad, swapped_with, .. } => {
                moving_addition
                    && ((*other == player && pad.is_none()) || *swapped_with == Some(player))
            }
            Self::DirectAction(other) => {
                (other.player == player && other.action == action)
                    || (moving_addition && !other.added.is_empty())
            }
        }
    }

    fn claims_physical(&self, player: PlayerId, source: PlayerSource) -> bool {
        let matches_physical = |claim_player: PlayerId, claim_source: PlayerSource| {
            claim_source.physical_control() == source.physical_control()
                && (!source.is_pad_source() || claim_player == player)
        };
        self.claimed_sources()
            .iter()
            .any(|&(claim_player, claim_source)| matches_physical(claim_player, claim_source))
            || self
                .swapped_in_entry()
                .is_some_and(|(swap_player, _, swap_source)| matches_physical(swap_player, swap_source))
    }
}

pub(super) fn coalesce_ops(raw_ops: &[InputEditOp]) -> Vec<ReconcileOp> {
    let mut coalesced: Vec<ReconcileOp> = Vec::with_capacity(raw_ops.len());
    // Track sources added during this session across action/op boundaries so an
    // unbind separated by an unrelated edit still recognizes that only session-added
    // sources remain in the class and protects those already-installed additions.
    let mut session_added: Vec<(PlayerId, GameAction, PlayerSource)> = Vec::new();
    let mut baseline_removed: Vec<(PlayerId, GameAction, PlayerSource)> = Vec::new();
    for op in raw_ops {
        match op {
            InputEditOp::AssignPad { player, pad, policy, swapped_with } => {
                coalesced.push(ReconcileOp::AssignPad {
                    player: *player, pad: *pad, policy: policy.clone(), swapped_with: *swapped_with,
                });
            }
            InputEditOp::Rebind { player, action, source, keep_alternates, swapped_in } => {
                update_rebind_provenance(
                    &mut session_added, &mut baseline_removed,
                    *player, *action, *source, keep_alternates, *swapped_in,
                );
                coalesced.push(ReconcileOp::Rebind {
                    player: *player, action: *action, source: *source,
                    keep_alternates: keep_alternates.clone(), swapped_in: *swapped_in,
                });
            }
            InputEditOp::AssignPadAndRebind {
                player, pad_id, action, source, policy, keep_alternates, swapped_with, swapped_in,
            } => {
                update_rebind_provenance(
                    &mut session_added, &mut baseline_removed,
                    *player, *action, *source, keep_alternates, *swapped_in,
                );
                coalesced.push(ReconcileOp::AssignPadAndRebind {
                    player: *player, pad_id: *pad_id, action: *action, source: *source,
                    policy: policy.clone(), keep_alternates: keep_alternates.clone(),
                    swapped_with: *swapped_with, swapped_in: *swapped_in,
                });
            }
            InputEditOp::ResetPlayer { player, policy, swapped_with } => {
                session_added.retain(|(owner, _, _)| owner != player);
                baseline_removed.retain(|(owner, _, _)| owner != player);
                coalesced.push(ReconcileOp::ResetPlayer {
                    player: *player, policy: policy.clone(), swapped_with: *swapped_with,
                });
            }
            InputEditOp::ReplacePlayer {
                player, pad, bindings, legacy_implicit_axes, shared_with_peers,
            } => {
                session_added.retain(|(owner, _, _)| owner != player);
                baseline_removed.retain(|(owner, _, _)| owner != player);
                coalesced.push(ReconcileOp::ReplacePlayer {
                    player: *player, pad: *pad, bindings: bindings.clone(),
                    legacy_implicit_axes: *legacy_implicit_axes,
                    shared_with_peers: shared_with_peers.clone(),
                });
            }
            InputEditOp::ResetAll { .. } => {
                session_added.clear();
                baseline_removed.clear();
            }
            InputEditOp::Bind { player, action, source, resulting_sources, shared_with } => {
                if !baseline_removed.contains(&(*player, *action, *source))
                    && !session_added.contains(&(*player, *action, *source))
                {
                    session_added.push((*player, *action, *source));
                }
                let axis_override = clears_legacy_direction(*action, *source).then_some(false);
                let new_shared: Vec<(PlayerId, GameAction, PlayerSource)> = shared_with
                    .iter()
                    .map(|&(peer, peer_action)| (peer, peer_action, *source))
                    .collect();
                if let Some(ReconcileOp::DirectAction(edit)) = coalesced.last_mut() {
                    if edit.player == *player && edit.action == *action {
                        if edit.removed.contains(source) {
                            edit.removed.retain(|old| old != source);
                            edit.reorder_to_local = true;
                        }
                        if !edit.added.contains(source) {
                            edit.added.push(*source);
                        }
                        edit.shared_with.retain(|(_, _, src)| src != source);
                        edit.shared_with.extend(new_shared);
                        if axis_override.is_some() {
                            edit.legacy_axis_override = axis_override;
                        }
                        edit.surviving_local = resulting_sources.clone();
                        continue;
                    }
                }
                // If an earlier pure-removal DirectAction for the same (player, action)
                // exists with no barrier in between, merge it forward so the clear+bind
                // replacement executes atomically (preserving recovered controls on conflict
                // and supplying displaced sources as swap candidates).
                let earlier_pure_removal = coalesced
                    .iter()
                    .enumerate()
                    .rev()
                    .find_map(|(index, existing)| match existing {
                        ReconcileOp::DirectAction(edit)
                            if edit.player == *player
                                && edit.action == *action
                                && edit.added.is_empty()
                                && !edit.removed.is_empty() =>
                        {
                            Some(index)
                        }
                        _ => None,
                    });
                if let Some(prev_index) = earlier_pure_removal {
                    let has_barrier = coalesced[prev_index + 1..]
                        .iter()
                        .any(|between| between.is_barrier_for(*player, *action, false));
                    if !has_barrier {
                        let intervening_claims_removed = match &coalesced[prev_index] {
                            ReconcileOp::DirectAction(prev) => coalesced[prev_index + 1..]
                                .iter()
                                .any(|between| prev.removed.iter().any(|&rem| between.claims_physical(*player, rem))),
                            _ => true,
                        };
                        if !intervening_claims_removed {
                            if let ReconcileOp::DirectAction(mut prev) = coalesced.remove(prev_index) {
                                if prev.removed.contains(source) {
                                    prev.removed.retain(|old| old != source);
                                    prev.reorder_to_local = true;
                                }
                                prev.added.push(*source);
                                prev.shared_with.retain(|(_, _, src)| src != source);
                                prev.shared_with.extend(new_shared);
                                if axis_override.is_some() {
                                    prev.legacy_axis_override = axis_override;
                                }
                                prev.surviving_local = resulting_sources.clone();
                                coalesced.push(ReconcileOp::DirectAction(prev));
                                continue;
                            }
                        } else if let ReconcileOp::DirectAction(prev) = &mut coalesced[prev_index] {
                            let forwarded_classes = std::mem::take(&mut prev.cleared_classes);
                            let forwarded_action = std::mem::replace(&mut prev.cleared_action, false);
                            let forwarded_protected = std::mem::take(&mut prev.protected_sources);
                            coalesced.push(ReconcileOp::DirectAction(DirectActionEdit {
                                player: *player, action: *action, removed: Vec::new(), added: vec![*source],
                                cleared_classes: forwarded_classes, cleared_action: forwarded_action,
                                protected_sources: forwarded_protected,
                                surviving_local: resulting_sources.clone(), reorder_to_local: false,
                                legacy_axis_override: axis_override, shared_with: new_shared,
                            }));
                            continue;
                        }
                    }
                }
                coalesced.push(ReconcileOp::DirectAction(DirectActionEdit {
                    player: *player, action: *action, removed: Vec::new(), added: vec![*source],
                    cleared_classes: Vec::new(), cleared_action: false, protected_sources: Vec::new(),
                    surviving_local: resulting_sources.clone(), reorder_to_local: false,
                    legacy_axis_override: axis_override, shared_with: new_shared,
                }));
            }
            InputEditOp::Unbind {
                player, action, source, remaining_sources, retained_legacy_axis,
            } => {
                let was_session_added = session_added
                    .iter()
                    .position(|entry| entry == &(*player, *action, *source))
                    .map(|index| {
                        session_added.remove(index);
                    })
                    .is_some();
                if !was_session_added && !baseline_removed.contains(&(*player, *action, *source)) {
                    baseline_removed.push((*player, *action, *source));
                }
                let class = source.source_class();
                let axis_override = clears_legacy_direction(*action, *source).then_some(false);
                let is_newly_added = |rem: &PlayerSource, edit_added: &[PlayerSource]| {
                    edit_added.contains(rem) || session_added.contains(&(*player, *action, *rem))
                };
                if let Some(ReconcileOp::DirectAction(edit)) = coalesced.last_mut() {
                    if edit.player == *player && edit.action == *action {
                        edit.surviving_local = remaining_sources.clone();
                        edit.protected_sources.retain(|protected| protected != source);
                        if axis_override.is_some() {
                            edit.legacy_axis_override = axis_override;
                        }
                        if let Some(added_index) = edit.added.iter().position(|added| added == source) {
                            edit.added.remove(added_index);
                            edit.shared_with.retain(|(_, _, src)| src != source);
                            if was_session_added {
                                let class_cleared = !remaining_sources
                                    .iter()
                                    .any(|rem| rem.source_class() == class && !is_newly_added(rem, &edit.added));
                                let action_cleared = !remaining_sources
                                    .iter()
                                    .any(|rem| !is_newly_added(rem, &edit.added));
                                if class_cleared
                                    && edit
                                        .removed
                                        .iter()
                                        .any(|removed| removed.source_class() == class)
                                    && !edit.cleared_classes.contains(&class)
                                {
                                    edit.cleared_classes.push(class);
                                }
                                if !*retained_legacy_axis && action_cleared && !edit.removed.is_empty() {
                                    edit.cleared_action = true;
                                }
                                continue;
                            }
                        }
                        if !edit.removed.contains(source) {
                            edit.removed.push(*source);
                        }
                        if !was_session_added {
                            update_clear_flags(edit, *player, *action, class, remaining_sources, &session_added, *retained_legacy_axis);
                        }
                        continue;
                    }
                }
                let earlier_pure_add = coalesced
                    .iter()
                    .enumerate()
                    .rev()
                    .find_map(|(index, existing)| match existing {
                        ReconcileOp::DirectAction(edit)
                            if edit.player == *player
                                && edit.action == *action
                                && edit.removed.is_empty()
                                && !edit.added.is_empty() =>
                        {
                            Some(index)
                        }
                        _ => None,
                    });
                if let Some(prev_index) = earlier_pure_add {
                    let prev_added_claimed = match &coalesced[prev_index] {
                        ReconcileOp::DirectAction(prev) => coalesced[prev_index + 1..]
                            .iter()
                            .any(|between| {
                                prev.added
                                    .iter()
                                    .any(|&added| between.claims_physical(*player, added))
                            }),
                        _ => true,
                    };
                    let blocked = prev_added_claimed
                        || coalesced[prev_index + 1..].iter().any(|between| {
                            between.is_barrier_for(*player, *action, true)
                                || between.claims_physical(*player, *source)
                        });
                    if !blocked {
                        if let ReconcileOp::DirectAction(mut prev) = coalesced.remove(prev_index) {
                            prev.surviving_local = remaining_sources.clone();
                            prev.protected_sources.retain(|protected| protected != source);
                            if axis_override.is_some() {
                                prev.legacy_axis_override = axis_override;
                            }
                            let cancelled_added = prev
                                .added
                                .iter()
                                .position(|added| added == source)
                                .map(|added_index| {
                                    prev.added.remove(added_index);
                                    prev.shared_with.retain(|(_, _, src)| src != source);
                                })
                                .is_some();
                            if !cancelled_added || !was_session_added {
                                if !prev.removed.contains(source) {
                                    prev.removed.push(*source);
                                }
                                if !was_session_added {
                                    update_clear_flags(&mut prev, *player, *action, class, remaining_sources, &session_added, *retained_legacy_axis);
                                }
                            }
                            if !prev.added.is_empty()
                                || !prev.removed.is_empty()
                                || prev.legacy_axis_override.is_some()
                                || prev.reorder_to_local
                            {
                                coalesced.push(ReconcileOp::DirectAction(prev));
                            }
                            continue;
                        }
                    }
                }
                let mut unbind_edit = DirectActionEdit {
                    player: *player, action: *action, removed: vec![*source], added: Vec::new(),
                    cleared_classes: Vec::new(), cleared_action: false, protected_sources: Vec::new(),
                    surviving_local: remaining_sources.clone(), reorder_to_local: false,
                    legacy_axis_override: axis_override, shared_with: Vec::new(),
                };
                if !was_session_added {
                    update_clear_flags(&mut unbind_edit, *player, *action, class, remaining_sources, &session_added, *retained_legacy_axis);
                }
                coalesced.push(ReconcileOp::DirectAction(unbind_edit));
            }
            InputEditOp::SetLegacyAxis { player, action, enabled, shared_with } => {
                push_set_legacy_axis(&mut coalesced, *player, *action, *enabled, shared_with);
            }
            InputEditOp::Reorder { player, action, order } => {
                push_reorder(&mut coalesced, *player, *action, order);
            }
        }
    }
    coalesced
}
