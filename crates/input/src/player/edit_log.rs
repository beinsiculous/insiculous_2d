//! Causal edit-log types and compaction helpers for [`super::InputSettings`].

use std::sync::atomic::{AtomicU64, Ordering};

use crate::input_mapping::GameAction;

use super::{PlayerBindings, PlayerId, PlayerSource};

/// One player's default pad and controls, as a reset records them.
pub type SlotDefaults = (Option<u32>, Vec<(GameAction, Vec<PlayerSource>)>);

/// One committed input-settings mutation recorded in causal order so
/// `Unreadable` storage recovery can replay exact local intent atomically.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputEditOp {
    AssignPad {
        player: PlayerId,
        pad: Option<u32>,
        policy: Option<Vec<GameAction>>,
        swapped_with: Option<PlayerId>,
    },
    Rebind {
        player: PlayerId,
        action: GameAction,
        source: PlayerSource,
        keep_alternates: Vec<PlayerSource>,
        swapped_in: Option<(PlayerId, GameAction, PlayerSource)>,
    },
    AssignPadAndRebind {
        player: PlayerId,
        pad_id: u32,
        action: GameAction,
        source: PlayerSource,
        policy: Option<Vec<GameAction>>,
        keep_alternates: Vec<PlayerSource>,
        swapped_with: Option<PlayerId>,
        swapped_in: Option<(PlayerId, GameAction, PlayerSource)>,
    },
    ResetPlayer {
        player: PlayerId,
        policy: Option<Vec<GameAction>>,
        swapped_with: Option<PlayerId>,
    },
    ReplacePlayer {
        player: PlayerId,
        pad: Option<u32>,
        bindings: Vec<(GameAction, Vec<PlayerSource>)>,
        legacy_implicit_axes: u8,
        shared_with_peers: Vec<(PlayerId, GameAction, PlayerSource)>,
    },
    ResetAll {
        persisted_count: usize,
        /// The pad and controls of each player the game has defaults of its own for.
        game_defaults: Vec<SlotDefaults>,
    },
    Bind {
        player: PlayerId,
        action: GameAction,
        source: PlayerSource,
        resulting_sources: Vec<PlayerSource>,
        shared_with: Vec<(PlayerId, GameAction)>,
    },
    Unbind {
        player: PlayerId,
        action: GameAction,
        source: PlayerSource,
        remaining_sources: Vec<PlayerSource>,
        retained_legacy_axis: bool,
    },
    SetLegacyAxis {
        player: PlayerId,
        action: GameAction,
        enabled: bool,
        shared_with: Vec<(PlayerId, GameAction)>,
    },
    Reorder {
        player: PlayerId,
        action: GameAction,
        order: Vec<PlayerSource>,
    },
}

impl InputEditOp {
    fn interferes_with_pad(&self, player: PlayerId, pad: Option<u32>) -> bool {
        match self {
            Self::ResetAll { .. } => true,
            Self::AssignPad { player: other, pad: other_pad, swapped_with, .. } => {
                *other == player
                    || *swapped_with == Some(player)
                    || (pad.is_some() && *other_pad == pad)
            }
            Self::AssignPadAndRebind { player: other, pad_id, swapped_with, .. } => {
                *other == player || *swapped_with == Some(player) || pad == Some(*pad_id)
            }
            Self::ResetPlayer { player: other, swapped_with, .. } => {
                *other == player
                    || *swapped_with == Some(player)
                    || pad == Some(other.index() as u32)
            }
            Self::ReplacePlayer { player: other, pad: other_pad, .. } => {
                *other == player || (pad.is_some() && *other_pad == pad)
            }
            Self::Rebind { player: other, .. }
            | Self::Bind { player: other, .. }
            | Self::Unbind { player: other, .. }
            | Self::SetLegacyAxis { player: other, .. }
            | Self::Reorder { player: other, .. } => *other == player,
        }
    }

    fn interferes_with_binding(
        &self,
        player: PlayerId,
        action: GameAction,
        source: PlayerSource,
    ) -> bool {
        let same_phys = |other_player: PlayerId, other_source: PlayerSource| {
            other_source.physical_control() == source.physical_control()
                && (!source.is_pad_source() || other_player == player)
        };
        match self {
            Self::ResetAll { .. } => true,
            Self::ResetPlayer { player: other, .. } | Self::ReplacePlayer { player: other, .. } => {
                *other == player || !source.is_pad_source()
            }
            Self::AssignPad { player: other, swapped_with, .. } => {
                *other == player || *swapped_with == Some(player)
            }
            Self::Rebind {
                player: other,
                action: other_action,
                source: other_source,
                swapped_in,
                ..
            } => {
                (*other == player && *other_action == action)
                    || same_phys(*other, *other_source)
                    || swapped_in.is_some_and(|(sp, sa, ss)| {
                        (sp == player && sa == action) || same_phys(sp, ss)
                    })
            }
            Self::AssignPadAndRebind {
                player: other,
                source: other_source,
                swapped_with,
                swapped_in,
                ..
            } => {
                *other == player
                    || *swapped_with == Some(player)
                    || same_phys(*other, *other_source)
                    || swapped_in.is_some_and(|(sp, sa, ss)| {
                        (sp == player && sa == action) || same_phys(sp, ss)
                    })
            }
            Self::Bind {
                player: other,
                action: other_action,
                source: other_source,
                ..
            }
            | Self::Unbind {
                player: other,
                action: other_action,
                source: other_source,
                ..
            } => (*other == player && *other_action == action) || same_phys(*other, *other_source),
            Self::SetLegacyAxis {
                player: other,
                action: other_action,
                ..
            } => *other == player && (*other_action == action || source.is_pad_source()),
            Self::Reorder {
                player: other,
                action: other_action,
                ..
            } => *other == player && *other_action == action,
        }
    }
}

/// Whether `op` is already present in `log` with no intervening operation that
/// could alter its effect or ordering dependency (keeping interleaved idempotent
/// assignments bounded in memory and recovery work).
pub(super) fn is_redundant_in_log(log: &[InputEditOp], op: &InputEditOp) -> bool {
    if log.last() == Some(op) {
        return true;
    }
    match op {
        InputEditOp::AssignPad { player, pad, .. } => {
            for existing in log.iter().rev() {
                if existing == op {
                    return true;
                }
                if existing.interferes_with_pad(*player, *pad) {
                    return false;
                }
            }
            false
        }
        InputEditOp::Rebind { player, action, source, .. }
        | InputEditOp::Bind { player, action, source, .. } => {
            for existing in log.iter().rev() {
                if existing == op {
                    return true;
                }
                if existing.interferes_with_binding(*player, *action, *source) {
                    return false;
                }
            }
            false
        }
        InputEditOp::AssignPadAndRebind { player, pad_id, action, source, .. } => {
            for existing in log.iter().rev() {
                if existing == op {
                    return true;
                }
                if existing.interferes_with_pad(*player, Some(*pad_id))
                    || existing.interferes_with_binding(*player, *action, *source)
                {
                    return false;
                }
            }
            false
        }
        _ => false,
    }
}

/// Direct binding/pad mutation recorded on an attached [`PlayerBindings`] slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DirectBindingEdit {
    Bind {
        action: GameAction,
        source: PlayerSource,
        resulting_sources: Vec<PlayerSource>,
        same_player_shared: Vec<GameAction>,
    },
    Unbind {
        action: GameAction,
        source: PlayerSource,
        remaining_sources: Vec<PlayerSource>,
        retained_legacy_axis: bool,
    },
    SetPad(Option<u32>),
    SetLegacyAxis {
        action: GameAction,
        enabled: bool,
        same_player_shared: Vec<GameAction>,
    },
    Reorder {
        action: GameAction,
        order: Vec<PlayerSource>,
    },
}

pub(super) fn collect_pending_direct_ops(
    players: &[PlayerBindings],
    slot_tokens: &[(u64, u64)],
) -> Vec<InputEditOp> {
    let mut pending_direct: Vec<(u64, PlayerId, &DirectBindingEdit)> = Vec::new();
    let mut replacements: Vec<InputEditOp> = Vec::new();
    for (index, player) in players.iter().enumerate() {
        let player_id = PlayerId(index as u8);
        let replaced = slot_tokens.get(index).is_none_or(|&(token, seq)| {
            player.attached_token != Some(token) || player.base_edit_seq != seq
        });
        if replaced {
            replacements.push(player.replace_op(player_id, players));
            continue;
        }
        for (seq, edit) in &player.direct_edits {
            pending_direct.push((*seq, player_id, edit));
        }
    }
    pending_direct.sort_by_key(|(seq, _, _)| *seq);
    let mut ops: Vec<InputEditOp> = pending_direct
        .into_iter()
        .map(|(_, player_id, edit)| direct_edit_to_op(player_id, edit, players))
        .collect();
    ops.extend(replacements);
    ops
}

pub(super) fn direct_edit_to_op(
    player: PlayerId,
    edit: &DirectBindingEdit,
    players: &[PlayerBindings],
) -> InputEditOp {
    match edit {
        DirectBindingEdit::Bind {
            action,
            source,
            resulting_sources,
            same_player_shared,
        } => {
            let shared_with =
                collect_shared_peers(player, *action, *source, same_player_shared, players);
            InputEditOp::Bind {
                player,
                action: *action,
                source: *source,
                resulting_sources: resulting_sources.clone(),
                shared_with,
            }
        }
        DirectBindingEdit::Unbind {
            action,
            source,
            remaining_sources,
            retained_legacy_axis,
        } => InputEditOp::Unbind {
            player,
            action: *action,
            source: *source,
            remaining_sources: remaining_sources.clone(),
            retained_legacy_axis: *retained_legacy_axis,
        },
        DirectBindingEdit::SetPad(pad) => InputEditOp::AssignPad {
            player,
            pad: *pad,
            policy: None,
            swapped_with: None,
        },
        DirectBindingEdit::SetLegacyAxis {
            action,
            enabled,
            same_player_shared,
        } => {
            let shared_with = if *enabled {
                crate::rebind::legacy_implicit_source(*action).map_or_else(Vec::new, |source| {
                    collect_shared_peers(player, *action, source, same_player_shared, players)
                })
            } else {
                Vec::new()
            };
            InputEditOp::SetLegacyAxis {
                player,
                action: *action,
                enabled: *enabled,
                shared_with,
            }
        }
        DirectBindingEdit::Reorder { action, order } => InputEditOp::Reorder {
            player,
            action: *action,
            order: order.clone(),
        },
    }
}

static NEXT_DIRECT_EDIT_SEQ: AtomicU64 = AtomicU64::new(1);
static NEXT_SLOT_TOKEN: AtomicU64 = AtomicU64::new(1);

pub(super) fn next_direct_edit_seq() -> u64 {
    NEXT_DIRECT_EDIT_SEQ.fetch_add(1, Ordering::Relaxed)
}

pub(super) fn next_slot_token() -> u64 {
    NEXT_SLOT_TOKEN.fetch_add(1, Ordering::Relaxed)
}

fn collect_shared_peers(
    player: PlayerId,
    action: GameAction,
    source: PlayerSource,
    same_player_shared: &[GameAction],
    players: &[PlayerBindings],
) -> Vec<(PlayerId, GameAction)> {
    let mut shared_with: Vec<(PlayerId, GameAction)> = same_player_shared
        .iter()
        .copied()
        .map(|other_action| (player, other_action))
        .collect();
    if crate::rebind::is_reserved_action(action) || crate::rebind::is_reserved_source(source) {
        return shared_with;
    }
    let target_pad = players.get(player.index()).and_then(PlayerBindings::pad);
    let physical = source.physical_control();
    for (other_index, other_slot) in players.iter().enumerate() {
        if other_index == player.index() {
            continue;
        }
        let same_scope = !source.is_pad_source()
            || (target_pad.is_some() && other_slot.pad() == target_pad);
        if !same_scope {
            continue;
        }
        if let Some(implicit_action) = crate::rebind::legacy_implicit_owner(source) {
            if other_slot.has_legacy_axis(implicit_action) {
                let entry = (PlayerId(other_index as u8), implicit_action);
                if !shared_with.contains(&entry) {
                    shared_with.push(entry);
                }
            }
        }
        for (other_action, other_sources) in other_slot.all_bindings() {
            if !crate::rebind::is_reserved_action(other_action)
                && other_sources.iter().any(|s| s.physical_control() == physical)
            {
                let entry = (PlayerId(other_index as u8), other_action);
                if !shared_with.contains(&entry) {
                    shared_with.push(entry);
                }
            }
        }
    }
    shared_with
}
