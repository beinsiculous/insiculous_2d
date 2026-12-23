//! Baseline-diff op synthesis for unlogged whole-settings replacements.

use input::{GameAction, InputSettings, PlayerBindings, PlayerId, PlayerSource, SourceClass};

use super::reconcile::CommittedOp;
use super::reconcile_effects::ReplaySwap;
use super::reconcile_ops::ReconcileOp;
use super::reconcile_replay::DirectActionEdit;

/// Synthesize reconciliation ops for any pre-history differences between `baseline`
/// and `local.pre_edit_snapshot()` (e.g. whole-settings replacement via
/// `*ctx.players = InputSettings::from_players(...); ctx.players.mark_dirty()`,
/// even when followed by logged rebinds or swaps).
pub(super) fn synthesize_unexplained_baseline_ops(
    baseline: &InputSettings,
    local: &InputSettings,
) -> Vec<ReconcileOp> {
    let pre_edit = local.pre_edit_snapshot();
    let mut synthesized = Vec::new();
    let limit = pre_edit.len().min(local.persisted_player_count());
    for (index, pre_slot) in pre_edit.iter().enumerate().take(limit) {
        // Only `SlotOrigin::Loaded` slots can carry unlogged state from whole-settings
        // replacement (`InputSettings::from_players`); auto-seeded `LocalTemplate` and
        // `EmptyRemote` slots come exclusively from logged operations.
        if pre_slot.slot_origin() != input::SlotOrigin::Loaded {
            continue;
        }
        let player = PlayerId(index as u8);
        let base_slot = baseline.player(player);
        let base_pad = base_slot.and_then(PlayerBindings::pad);
        let pad_changed = pre_slot.pad() != base_pad;
        let pad_assigned = pad_changed && pre_slot.pad().is_some();
        if pad_assigned {
            synthesized.push(ReconcileOp::AssignPad {
                player,
                pad: pre_slot.pad(),
                policy: None,
                swapped_with: None,
            });
        }
        let mut actions: Vec<GameAction> = pre_slot.all_bindings().map(|(action, _)| action).collect();
        if let Some(slot) = base_slot {
            for (action, _) in slot.all_bindings() {
                if !actions.contains(&action) {
                    actions.push(action);
                }
            }
        }
        for movement in [
            GameAction::MoveLeft,
            GameAction::MoveRight,
            GameAction::MoveDown,
            GameAction::MoveUp,
        ] {
            let pre_legacy = pre_slot.has_legacy_axis(movement);
            let base_legacy = base_slot.is_some_and(|slot| slot.has_legacy_axis(movement));
            if pre_legacy != base_legacy && !actions.contains(&movement) {
                actions.push(movement);
            }
        }
        for action in actions {
            let pre_sources = pre_slot.bindings(action);
            let base_sources = base_slot.map_or(&[][..], |slot| slot.bindings(action));
            let pre_legacy = pre_slot.has_legacy_axis(action);
            let base_legacy = base_slot.is_some_and(|slot| slot.has_legacy_axis(action));
            if pre_sources == base_sources && pre_legacy == base_legacy {
                continue;
            }
            let removed: Vec<PlayerSource> = base_sources
                .iter()
                .copied()
                .filter(|source| !pre_sources.contains(source))
                .collect();
            let added: Vec<PlayerSource> = pre_sources
                .iter()
                .copied()
                .filter(|source| !base_sources.contains(source))
                .collect();
            let reorder_to_local = pre_sources != base_sources;
            let legacy_axis_override = (pre_legacy != base_legacy).then_some(pre_legacy);
            let mut cleared_classes: Vec<SourceClass> = Vec::new();
            for &rem in &removed {
                let class = rem.source_class();
                let survived = base_sources
                    .iter()
                    .any(|s| s.source_class() == class && pre_sources.contains(s));
                if !survived && !cleared_classes.contains(&class) {
                    cleared_classes.push(class);
                }
            }
            let cleared_action = pre_sources != base_sources
                && !pre_legacy
                && (pre_sources.is_empty()
                    || (!removed.is_empty() && !base_sources.iter().any(|s| pre_sources.contains(s))));
            let mut shared_with: Vec<(PlayerId, GameAction, PlayerSource)> = Vec::new();
            if !input::is_reserved_action(action) {
                for &source in pre_sources {
                    if input::is_reserved_source(source) {
                        continue;
                    }
                    let physical = source.physical_control();
                    for (other_index, other_slot) in pre_edit.iter().enumerate().take(limit) {
                        let same_scope = !source.is_pad_source()
                            || other_index == index
                            || (pre_slot.pad().is_some() && other_slot.pad() == pre_slot.pad());
                        if !same_scope { continue; }
                        if let Some(implicit_action) = input::legacy_implicit_owner(source) {
                            if !(other_index == index && implicit_action == action) && other_slot.has_legacy_axis(implicit_action) {
                                let entry = (PlayerId(other_index as u8), implicit_action, source);
                                if !shared_with.contains(&entry) { shared_with.push(entry); }
                            }
                        }
                        for (other_action, other_sources) in other_slot.all_bindings() {
                            if (other_index == index && other_action == action) || input::is_reserved_action(other_action) {
                                continue;
                            }
                            if other_sources.iter().any(|s| s.physical_control() == physical) {
                                let entry = (PlayerId(other_index as u8), other_action, source);
                                if !shared_with.contains(&entry) { shared_with.push(entry); }
                            }
                        }
                    }
                }
            }
            synthesized.push(ReconcileOp::DirectAction(DirectActionEdit {
                player, action, removed, added, cleared_classes, cleared_action,
                protected_sources: Vec::new(), surviving_local: pre_sources.to_vec(),
                reorder_to_local, legacy_axis_override, shared_with,
            }));
        }
        if pad_changed && !pad_assigned {
            synthesized.push(ReconcileOp::AssignPad {
                player, pad: None, policy: None, swapped_with: None,
            });
        }
    }
    synthesized
}

/// Prune a deferred `DirectActionEdit` against a later committed operation,
/// preserving whole-action clears and explicitly retained alternates.
pub(super) fn prune_direct_edit(edit: &mut DirectActionEdit, later_op: &ReconcileOp) {
    let had_additions = !edit.added.is_empty();
    let later_action = match later_op {
        ReconcileOp::DirectAction(later) => Some((later.player, later.action)),
        _ => None,
    };
    for (later_player, later_source) in later_op.claimed_sources() {
        edit.added.retain(|pending_source| {
            let overlaps = pending_source.physical_control() == later_source.physical_control()
                && (!pending_source.is_pad_source() || later_player == edit.player);
            if !overlaps {
                return true;
            }
            if later_op.shares_control_with(edit.player, edit.action, *pending_source) {
                if let Some((share_player, share_action)) = later_action {
                    let entry = (share_player, share_action, *pending_source);
                    if !edit.shared_with.contains(&entry) {
                        edit.shared_with.push(entry);
                    }
                }
                return true;
            }
            false
        });
    }
    // If cross-action supersession removed every addition of a replacement edit
    // (and no later op on this same action installed a replacement source),
    // abort the incomplete replacement so working recovered bindings survive.
    let same_action_rebind = later_op.target_player() == edit.player
        && matches!(
            later_op,
            ReconcileOp::DirectAction(later) if later.action == edit.action && !later.added.is_empty()
        )
        || (later_op.target_player() == edit.player
            && matches!(
                later_op,
                ReconcileOp::Rebind { action, .. }
                | ReconcileOp::AssignPadAndRebind { action, .. } if *action == edit.action
            ));
    if had_additions && edit.added.is_empty() && !same_action_rebind && edit.protected_sources.is_empty() {
        edit.removed.clear();
        edit.cleared_classes.clear();
        edit.cleared_action = false;
        edit.legacy_axis_override = None;
        return;
    }
    if later_op.target_player() != edit.player {
        return;
    }
    match later_op {
        ReconcileOp::DirectAction(later) if later.action == edit.action => {
            edit.added.retain(|source| !later.removed.contains(source));
            edit.removed.retain(|source| !later.added.contains(source));
            if later.legacy_axis_override.is_some() {
                edit.legacy_axis_override = None;
            }
            for &later_source in &later.added {
                if !edit.protected_sources.contains(&later_source) {
                    edit.protected_sources.push(later_source);
                }
            }
        }
        ReconcileOp::Rebind {
            action,
            source,
            keep_alternates,
            ..
        }
        | ReconcileOp::AssignPadAndRebind {
            action,
            source,
            keep_alternates,
            ..
        } if *action == edit.action => {
            let class = source.source_class();
            edit.added
                .retain(|s| s.source_class() != class || (*s != *source && keep_alternates.contains(s)));
            edit.removed.retain(|s| s.source_class() != class);
            edit.cleared_classes.retain(|c| *c != class);
            if class == SourceClass::PadAxis {
                edit.legacy_axis_override = None;
            }
            if !edit.protected_sources.contains(source) {
                edit.protected_sources.push(*source);
            }
        }
        _ => {}
    }
}

/// Track sources installed as swap side effects during replay so a subsequent
/// class-clearing direct unbind can displace recovered baseline bindings while
/// preserving whichever binding the swap actually placed on that action.
pub(super) fn record_swapped_sources(
    before: &InputSettings,
    after: &InputSettings,
    op: &ReconcileOp,
    swapped_in: &mut Vec<ReplaySwap>,
) {
    match op {
        ReconcileOp::Rebind { player, action, source, keep_alternates, .. }
        | ReconcileOp::AssignPadAndRebind { player, action, source, keep_alternates, .. } => {
            if keep_alternates.is_empty() {
                let class = source.source_class();
                swapped_in.retain(|&(owner, act, _, actual)| {
                    !(owner == *player && act == *action && actual.source_class() == class)
                });
            }
            swapped_in.retain(|&(owner, act, _, actual)| {
                after
                    .player(owner)
                    .is_some_and(|slot| slot.bindings(act).contains(&actual))
            });
            let local_swap = op.swapped_in_entry();
            for index in 0..after.player_count() {
                let owner = PlayerId(index as u8);
                let Some(after_slot) = after.player(owner) else {
                    continue;
                };
                for (other_action, after_sources) in after_slot.all_bindings() {
                    if owner == *player && other_action == *action {
                        continue;
                    }
                    let before_sources = before
                        .player(owner)
                        .map_or(&[][..], |slot| slot.bindings(other_action));
                    for &added_source in after_sources {
                        if !before_sources.contains(&added_source) {
                            let local_src = local_swap.and_then(|(local_owner, local_action, local_source)| {
                                (local_owner == owner
                                    && local_action == other_action
                                    && local_source.source_class() == added_source.source_class())
                                .then_some(local_source)
                            });
                            let entry = (owner, other_action, local_src, added_source);
                            if !swapped_in.contains(&entry) {
                                swapped_in.push(entry);
                            }
                        }
                    }
                }
            }
        }
        ReconcileOp::ResetPlayer { player, .. } | ReconcileOp::ReplacePlayer { player, .. } => {
            swapped_in.retain(|(owner, _, _, _)| owner != player);
        }
        ReconcileOp::DirectAction(edit) => {
            let after_bindings = after
                .player(edit.player)
                .map_or(&[][..], |slot| slot.bindings(edit.action));
            swapped_in.retain_mut(|(owner, act, local_src, actual_src)| {
                if *owner != edit.player || *act != edit.action {
                    return true;
                }
                if !after_bindings.contains(actual_src)
                    || edit.removed.contains(actual_src)
                    || local_src.is_some_and(|local_removed| edit.removed.contains(&local_removed))
                {
                    return false;
                }
                if local_src.is_some_and(|local_added| edit.added.contains(&local_added)) {
                    *local_src = None;
                }
                true
            });
        }
        ReconcileOp::AssignPad { .. } => {}
    }
}

/// Collect `(player, action)` pairs whose bindings changed and players whose
/// pad changed between `before` and `after`.
pub(super) fn changed_actions_and_pads(
    before: &InputSettings,
    after: &InputSettings,
) -> (Vec<(PlayerId, GameAction)>, Vec<PlayerId>) {
    let mut actions = Vec::new();
    let mut pads = Vec::new();
    let count = before.player_count().max(after.player_count());
    for index in 0..count {
        let player = PlayerId(index as u8);
        if before.pad_of(player) != after.pad_of(player) {
            pads.push(player);
        }
        let mut seen: Vec<GameAction> = Vec::new();
        if let Some(slot) = before.player(player) {
            for (action, _) in slot.all_bindings() {
                if !seen.contains(&action) {
                    seen.push(action);
                }
            }
        }
        if let Some(slot) = after.player(player) {
            for (action, _) in slot.all_bindings() {
                if !seen.contains(&action) {
                    seen.push(action);
                }
            }
        }
        for movement in [
            GameAction::MoveLeft,
            GameAction::MoveRight,
            GameAction::MoveDown,
            GameAction::MoveUp,
        ] {
            let before_legacy = before.player(player).is_some_and(|slot| slot.has_legacy_axis(movement));
            let after_legacy = after.player(player).is_some_and(|slot| slot.has_legacy_axis(movement));
            if before_legacy != after_legacy && !seen.contains(&movement) {
                seen.push(movement);
            }
        }
        for action in seen {
            let before_src = before.player(player).map_or(&[][..], |slot| slot.bindings(action));
            let after_src = after.player(player).map_or(&[][..], |slot| slot.bindings(action));
            let before_legacy = before.player(player).is_some_and(|slot| slot.has_legacy_axis(action));
            let after_legacy = after.player(player).is_some_and(|slot| slot.has_legacy_axis(action));
            if before_src != after_src || before_legacy != after_legacy {
                actions.push((player, action));
            }
        }
    }
    (actions, pads)
}

/// Partition `committed_ops` into pre-reset (`false`) and post-reset (`true`)
/// subsets, transitively deferring later ops on `target`, later ops that claim
/// a control or pad also claimed by `op`, and any peer op that depends on a
/// binding or pad touched by those deferred ops.
pub(super) fn partition_for_deferred_reset(
    committed_ops: &[CommittedOp],
    op_index: usize,
    op: &ReconcileOp,
    pad_superseded: bool,
) -> Vec<bool> {
    let target = op.target_player();
    let op_claims = op.claimed_sources();
    let op_pad = if pad_superseded { None } else { op.claimed_pad() };
    let mut is_later = vec![false; committed_ops.len()];
    let mut tainted_actions: Vec<(PlayerId, GameAction)> = Vec::new();
    let mut tainted_pads: Vec<PlayerId> = Vec::new();
    for (idx, done) in committed_ops.iter().enumerate() {
        if done.index <= op_index {
            continue;
        }
        let claims_overlap_op = done
            .op
            .claimed_sources()
            .iter()
            .any(|&(done_player, done_source)| {
                op_claims.iter().any(|&(op_player, op_source)| {
                    done_source.physical_control() == op_source.physical_control()
                        && (!done_source.is_pad_source() || done_player == op_player)
                })
            })
            || (op_pad.is_some() && done.op.claimed_pad() == op_pad);
        let op_touches_tainted = match &done.op {
            ReconcileOp::DirectAction(edit) => tainted_actions.contains(&(edit.player, edit.action)),
            ReconcileOp::Rebind { player, action, .. } => tainted_actions.contains(&(*player, *action)),
            ReconcileOp::AssignPad { player, swapped_with, .. } => {
                tainted_pads.contains(player) || swapped_with.is_some_and(|p| tainted_pads.contains(&p))
            }
            ReconcileOp::AssignPadAndRebind { player, action, swapped_with, .. } => {
                tainted_actions.contains(&(*player, *action))
                    || tainted_pads.contains(player)
                    || swapped_with.is_some_and(|p| tainted_pads.contains(&p))
            }
            ReconcileOp::ResetPlayer { player, .. } | ReconcileOp::ReplacePlayer { player, .. } => {
                tainted_pads.contains(player) || tainted_actions.iter().any(|(p, _)| p == player)
            }
        };
        let depends = done.op.target_player() == target
            || claims_overlap_op
            || op_touches_tainted
            || done.affected_actions.iter().any(|pair| tainted_actions.contains(pair))
            || done.affected_pads.iter().any(|player| tainted_pads.contains(player));
        if depends {
            is_later[idx] = true;
            for &pair in &done.affected_actions {
                if !tainted_actions.contains(&pair) {
                    tainted_actions.push(pair);
                }
            }
            for &player in &done.affected_pads {
                if !tainted_pads.contains(&player) {
                    tainted_pads.push(player);
                }
            }
            match &done.op {
                ReconcileOp::DirectAction(edit) => {
                    if !tainted_actions.contains(&(edit.player, edit.action)) {
                        tainted_actions.push((edit.player, edit.action));
                    }
                }
                ReconcileOp::Rebind { player, action, .. }
                | ReconcileOp::AssignPadAndRebind { player, action, .. } => {
                    if !tainted_actions.contains(&(*player, *action)) {
                        tainted_actions.push((*player, *action));
                    }
                }
                _ => {}
            }
        }
    }
    is_later
}

/// Re-materialize untouched runtime slots (`ensure_local_players` / `ensure_players`)
/// that existed in `local` beyond `settings.player_count()`, resolving pad collisions
/// while keeping `settings.persisted_player_count()` unchanged so those temporary
/// slots stay active in memory without being written to JSON.
pub(crate) fn preserve_runtime_slots(settings: &mut InputSettings, local: &InputSettings) {
    let start = settings.player_count().max(local.persisted_player_count());
    for index in start..local.player_count() {
        let origin = local
            .player(PlayerId(index as u8))
            .map(input::PlayerBindings::slot_origin)
            .unwrap_or(input::SlotOrigin::EmptyRemote);
        match origin {
            input::SlotOrigin::LocalTemplate => settings.ensure_local_players(index + 1),
            input::SlotOrigin::EmptyRemote | input::SlotOrigin::Loaded => {
                settings.ensure_players(index + 1)
            }
        }
    }
}

pub(super) fn materialize_slot_if_needed(
    merged: &mut InputSettings,
    local: &InputSettings,
    target_index: usize,
    slots_with_pad_op: &[usize],
    newly_added_slots: &mut Vec<usize>,
) {
    while merged.player_count() <= target_index {
        let slot_index = merged.player_count();
        let origin = local
            .player(PlayerId(slot_index as u8))
            .map(input::PlayerBindings::slot_origin)
            .unwrap_or(input::SlotOrigin::EmptyRemote);
        match origin {
            input::SlotOrigin::LocalTemplate => {
                merged.ensure_local_players(slot_index + 1);
                if slots_with_pad_op.contains(&slot_index) {
                    if let Some(slot) = merged.player_mut(PlayerId(slot_index as u8)) {
                        slot.set_pad(None);
                    }
                }
            }
            input::SlotOrigin::EmptyRemote | input::SlotOrigin::Loaded => {
                merged.ensure_players(slot_index + 1);
            }
        }
        newly_added_slots.push(slot_index);
    }
}

pub(super) fn materialize_swap_peer_if_needed(
    merged: &mut InputSettings,
    local: &InputSettings,
    op: &ReconcileOp,
    pad_superseded: bool,
    slots_with_pad_op: &[usize],
    newly_added_slots: &mut Vec<usize>,
) {
    if pad_superseded { return; }
    let Some(peer) = op.swapped_peer() else { return };
    let target = op.target_player();
    let target_has_pad = merged.pad_of(target).is_some();
    let pad_already_owned = op.claimed_pad().is_some_and(|claimed| {
        (0..merged.player_count()).any(|index| merged.pad_of(PlayerId(index as u8)) == Some(claimed))
    });
    if target_has_pad && !pad_already_owned {
        if peer.index() >= merged.player_count() {
            materialize_slot_if_needed(merged, local, peer.index(), slots_with_pad_op, newly_added_slots);
        }
        if newly_added_slots.contains(&peer.index()) && merged.pad_of(peer).is_none() {
            if let Some(claimed) = op.claimed_pad() {
                if input::default_player_template(peer.index()).pad() == Some(claimed) {
                    if let Some(slot) = merged.player_mut(peer) { slot.set_pad(Some(claimed)); }
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "baseline_tests.rs"]
mod tests;
