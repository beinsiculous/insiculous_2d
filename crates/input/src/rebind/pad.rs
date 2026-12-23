//! Gamepad single-owner assignment and strand validation helpers for rebinding.

use crate::gamepad::{AxisDirection, GamepadAxis};
use crate::input_mapping::GameAction;
use crate::player::{PlayerBindings, PlayerId, PlayerSource};

use super::{is_reserved_action, is_reserved_source, RebindError, SourceClass};

/// Assign `target_pad` to `players[index]` while guaranteeing single ownership
/// on **both** `target_pad` and `players[index]`'s previous pad.
///
/// Any player left with `pad == None` is checked via [`stranded_action_if_pad_cleared`]
/// against `required_actions` (`None` = validate every bound non-Menu action;
/// `Some(actions)` = validate the explicit game policy list).
pub(super) fn assign_pad_swap_validated(
    players: &mut [PlayerBindings],
    index: usize,
    target_pad: Option<u32>,
    required_actions: Option<&[GameAction]>,
) -> Result<(Option<PlayerId>, Vec<usize>), RebindError> {
    let previous_pad = players[index].pad();
    let target_owners: Vec<usize> = target_pad
        .map(|pad| other_owners_of(players, index, pad))
        .unwrap_or_default();
    let previous_owners: Vec<usize> = previous_pad
        .filter(|_| previous_pad != target_pad)
        .map(|pad| other_owners_of(players, index, pad))
        .unwrap_or_default();

    if previous_pad == target_pad && target_owners.is_empty() {
        return Ok((None, Vec::new()));
    }

    struct CandidateLayout {
        primary_swap: Option<PlayerId>,
        updates: Vec<(usize, Option<u32>)>,
    }

    // Build candidate pad-owner layouts for the affected slots so neither `target_pad`
    // nor `previous_pad` can retain duplicate owners after committing. When multiple
    // players compete for `previous_pad`, try each candidate as the keeper (preferring
    // players that cannot safely drop their pad) so feasibility never depends on slot order.
    let mut candidate_layouts: Vec<CandidateLayout> = Vec::new();
    match (target_owners.is_empty(), previous_pad.filter(|_| previous_pad != target_pad)) {
        (true, None) => {
            candidate_layouts.push(CandidateLayout {
                primary_swap: None,
                updates: vec![(index, target_pad)],
            });
        }
        (true, Some(prev)) => {
            if previous_owners.len() <= 1 {
                candidate_layouts.push(CandidateLayout {
                    primary_swap: None,
                    updates: vec![(index, target_pad)],
                });
            } else {
                for &keeper in &previous_owners {
                    let mut updates = vec![(index, target_pad), (keeper, Some(prev))];
                    for &other in &previous_owners {
                        if other != keeper {
                            updates.push((other, None));
                        }
                    }
                    candidate_layouts.push(CandidateLayout { primary_swap: None, updates });
                }
            }
        }
        (false, None) => {
            let mut updates = vec![(index, target_pad)];
            for &owner in &target_owners {
                updates.push((owner, None));
            }
            let primary_swap = target_owners.first().map(|&slot| PlayerId(slot as u8));
            candidate_layouts.push(CandidateLayout { primary_swap, updates });
        }
        (false, Some(prev)) => {
            let mut contenders: Vec<usize> = Vec::with_capacity(previous_owners.len() + target_owners.len());
            contenders.extend_from_slice(&previous_owners);
            contenders.extend_from_slice(&target_owners);
            for &keeper in &contenders {
                let mut updates = vec![(index, target_pad), (keeper, Some(prev))];
                for &other in &contenders {
                    if other != keeper {
                        updates.push((other, None));
                    }
                }
                let primary_swap = if target_owners.contains(&keeper) {
                    Some(PlayerId(keeper as u8))
                } else {
                    target_owners.first().map(|&slot| PlayerId(slot as u8))
                };
                candidate_layouts.push(CandidateLayout { primary_swap, updates });
            }
        }
    }

    let mut first_error: Option<RebindError> = None;
    for CandidateLayout { primary_swap, updates } in candidate_layouts {
        let mut trial = players.to_vec();
        let mut touched = Vec::with_capacity(updates.len());
        for &(slot, new_pad) in &updates {
            trial[slot].set_pad(new_pad);
            if !touched.contains(&slot) {
                touched.push(slot);
            }
        }
        match validate_cleared_pads(&trial, &touched, required_actions) {
            Ok(()) => {
                players.clone_from_slice(&trial);
                return Ok((primary_swap, touched));
            }
            Err(error) => {
                if first_error.is_none() {
                    first_error = Some(error);
                }
            }
        }
    }

    Err(first_error.unwrap_or(RebindError::UnknownPlayer))
}

fn other_owners_of(players: &[PlayerBindings], excluded: usize, pad: u32) -> Vec<usize> {
    players
        .iter()
        .enumerate()
        .filter(|(other_index, bindings)| *other_index != excluded && bindings.pad() == Some(pad))
        .map(|(other_index, _)| other_index)
        .collect()
}

fn validate_cleared_pads(
    players: &[PlayerBindings],
    touched: &[usize],
    required_actions: Option<&[GameAction]>,
) -> Result<(), RebindError> {
    for &affected in touched {
        if players[affected].pad().is_none() {
            if let Some(action) = stranded_action_if_pad_cleared(&players[affected], required_actions) {
                return Err(RebindError::WouldStrand {
                    player: PlayerId(affected as u8),
                    action,
                });
            }
        }
    }
    Ok(())
}

/// Returns the first gameplay action that would become unusable if `bindings`'s
/// gamepad were cleared to `None`.
///
/// When `required_actions` is `Some(policy)` (non-empty), checks every non-Menu
/// action listed by the game policy; otherwise checks **every** bound non-Menu
/// action so secondary or custom gameplay actions are never silently stranded.
pub(super) fn stranded_action_if_pad_cleared(
    bindings: &PlayerBindings,
    required_actions: Option<&[GameAction]>,
) -> Option<GameAction> {
    if let Some(policy) = required_actions.filter(|actions| !actions.is_empty()) {
        return policy
            .iter()
            .copied()
            .find(|&action| is_action_pad_only(bindings, action));
    }

    let mut actions: Vec<GameAction> = bindings.all_bindings().map(|(action, _)| action).collect();
    for movement in [
        GameAction::MoveLeft,
        GameAction::MoveRight,
        GameAction::MoveDown,
        GameAction::MoveUp,
    ] {
        if bindings.has_legacy_axis(movement) && !actions.contains(&movement) {
            actions.push(movement);
        }
    }
    actions.sort_by_key(|action| format!("{action:?}"));
    actions
        .into_iter()
        .find(|&action| is_action_pad_only(bindings, action))
}

fn is_action_pad_only(bindings: &PlayerBindings, action: GameAction) -> bool {
    if is_reserved_action(action) {
        return false;
    }
    let sources = bindings.bindings(action);
    let has_any_pad = bindings.has_legacy_axis(action)
        || sources.iter().any(|source| source.is_pad_source());
    let has_non_pad = sources.iter().any(|source| !source.is_pad_source());
    has_any_pad && !has_non_pad
}

/// Movement action that implicitly owns a v1 left-stick `PadAxis` source.
#[must_use]
pub fn legacy_implicit_owner(source: PlayerSource) -> Option<GameAction> {
    match source {
        PlayerSource::PadAxis(GamepadAxis::LeftStickX, AxisDirection::Negative) => {
            Some(GameAction::MoveLeft)
        }
        PlayerSource::PadAxis(GamepadAxis::LeftStickX, AxisDirection::Positive) => {
            Some(GameAction::MoveRight)
        }
        PlayerSource::PadAxis(GamepadAxis::LeftStickY, AxisDirection::Negative) => {
            Some(GameAction::MoveDown)
        }
        PlayerSource::PadAxis(GamepadAxis::LeftStickY, AxisDirection::Positive) => {
            Some(GameAction::MoveUp)
        }
        _ => None,
    }
}

/// Implicit v1 left-stick `PadAxis` source for a movement action.
#[must_use]
pub fn legacy_implicit_source(action: GameAction) -> Option<PlayerSource> {
    match action {
        GameAction::MoveLeft => {
            Some(PlayerSource::PadAxis(GamepadAxis::LeftStickX, AxisDirection::Negative))
        }
        GameAction::MoveRight => {
            Some(PlayerSource::PadAxis(GamepadAxis::LeftStickX, AxisDirection::Positive))
        }
        GameAction::MoveDown => {
            Some(PlayerSource::PadAxis(GamepadAxis::LeftStickY, AxisDirection::Negative))
        }
        GameAction::MoveUp => {
            Some(PlayerSource::PadAxis(GamepadAxis::LeftStickY, AxisDirection::Positive))
        }
        _ => None,
    }
}

/// Clear displaced legacy implicit movement axes with the same swap and
/// strand-validation semantics as explicit `PadAxis` binding conflicts.
pub(super) fn resolve_legacy_conflicts(
    players: &mut [PlayerBindings],
    legacy_conflicts: &[(usize, GameAction)],
    swap_source: &mut Option<PlayerSource>,
    swapped_with: &mut Option<(PlayerId, GameAction)>,
    swapped_out_source: &mut Option<PlayerSource>,
) -> Result<(), RebindError> {
    for &(other_index, implicit_action) in legacy_conflicts {
        players[other_index].clear_legacy_axis(implicit_action);
        if swapped_with.is_none() {
            if let Some(old_source) = *swap_source {
                if old_source.source_class() == SourceClass::PadAxis {
                    if is_reserved_source(old_source) {
                        return Err(RebindError::ReservedSource);
                    }
                    *swap_source = None;
                    players[other_index].bind(implicit_action, old_source);
                    *swapped_with = Some((PlayerId(other_index as u8), implicit_action));
                    *swapped_out_source = Some(old_source);
                }
            }
        }
        let remaining_pad_axes = players[other_index]
            .bindings(implicit_action)
            .iter()
            .filter(|source| source.source_class() == SourceClass::PadAxis)
            .count();
        if remaining_pad_axes == 0 {
            return Err(RebindError::WouldStrand {
                player: PlayerId(other_index as u8),
                action: implicit_action,
            });
        }
    }
    Ok(())
}

/// Verify that an outgoing swapped source's physical control has no remaining
/// cross-action collision in its device scope (explicit or legacy implicit).
pub(super) fn validate_swapped_source_conflicts(
    players: &[PlayerBindings],
    swap_player: PlayerId,
    swap_action: GameAction,
    swapped_source: PlayerSource,
) -> Result<(), RebindError> {
    let swap_index = swap_player.index();
    let swap_pad = players[swap_index].pad();
    let swap_physical = swapped_source.physical_control();
    for (check_index, check_bindings) in players.iter().enumerate() {
        let same_scope = if swapped_source.is_pad_source() {
            check_index == swap_index
                || (swap_pad.is_some() && check_bindings.pad() == swap_pad)
        } else {
            true
        };
        if !same_scope {
            continue;
        }
        if let Some(implicit_swap_action) = legacy_implicit_owner(swapped_source) {
            if !(check_index == swap_index && implicit_swap_action == swap_action)
                && check_bindings.has_legacy_axis(implicit_swap_action)
            {
                return Err(RebindError::WouldStrand {
                    player: PlayerId(check_index as u8),
                    action: implicit_swap_action,
                });
            }
        }
        for (check_action, sources) in check_bindings.all_bindings() {
            if check_index == swap_index && check_action == swap_action {
                continue;
            }
            if sources.iter().any(|source| source.physical_control() == swap_physical) {
                return Err(RebindError::WouldStrand {
                    player: PlayerId(check_index as u8),
                    action: check_action,
                });
            }
        }
    }
    Ok(())
}
