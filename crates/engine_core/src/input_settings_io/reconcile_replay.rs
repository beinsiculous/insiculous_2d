//! Transactional replay helpers for direct `PlayerBindings` edits during recovery.

use input::{
    GameAction, InputSettings, PlayerBindings, PlayerId, PlayerSource, RebindError, SourceClass,
};

use super::reconcile_effects::{is_removed_or_swapped, is_replay_swapped, ReplaySwap};

/// Coalesced direct `bind`/`unbind` edit batch on one `(player, action)`.
#[derive(Clone)]
pub(super) struct DirectActionEdit {
    pub(super) player: PlayerId,
    pub(super) action: GameAction,
    pub(super) removed: Vec<PlayerSource>,
    pub(super) added: Vec<PlayerSource>,
    pub(super) cleared_classes: Vec<SourceClass>,
    pub(super) cleared_action: bool,
    pub(super) protected_sources: Vec<PlayerSource>,
    /// Sources present on `(player, action)` immediately after this op in local
    /// history (never future bindings installed by later ops).
    pub(super) surviving_local: Vec<PlayerSource>,
    /// Reorder existing bindings on `(player, action)` to match `surviving_local`
    /// priority order (used for order-only whole-settings replacements).
    pub(super) reorder_to_local: bool,
    /// Explicit per-direction override for `legacy_implicit_axes` synthesized from
    /// whole-settings replacements (`Some(false)` disables legacy stick fallback;
    /// `Some(true)` enables it).
    pub(super) legacy_axis_override: Option<bool>,
    /// Intentional non-reserved sharing `(other_player, other_action, source)`
    /// captured at the exact point in history when each addition was recorded.
    pub(super) shared_with: Vec<(PlayerId, GameAction, PlayerSource)>,
}

/// Apply a coalesced direct `bind`/`unbind` batch transactionally:
/// - Preserves unrelated alternate bindings of the same class on pure additions.
/// - Displaces recovered bindings of cleared/replaced classes (or the whole
///   action when cleared locally).
/// - Validates pad-only results atomically with the player's local pad claim.
/// - Restores surviving non-pad local sources if removals leave a pad-less
///   action with only inert pad bindings.
pub(super) fn replay_direct_action(
    merged: &mut InputSettings,
    edit: &DirectActionEdit,
    local: &InputSettings,
    policy: Option<&[GameAction]>,
    pad_superseded: bool,
    swapped_in: &[ReplaySwap],
) -> Result<(), RebindError> {
    let player_id = edit.player;
    let action = edit.action;
    let expected_sources: &[PlayerSource] = &edit.surviving_local;

    let mut trial = merged.clone();

    let has_membership_edit = !edit.added.is_empty()
        || !edit.removed.is_empty()
        || edit.cleared_action
        || !edit.cleared_classes.is_empty();
    let pad_only_result = has_membership_edit
        && !expected_sources.is_empty()
        && expected_sources.iter().all(|source| source.is_pad_source());
    if pad_only_result && trial.pad_of(player_id).is_none() {
        if pad_superseded {
            return Err(RebindError::WouldStrand {
                player: player_id,
                action,
            });
        }
        let Some(desired_pad) = local.pad_of(player_id) else {
            return Err(RebindError::WouldStrand {
                player: player_id,
                action,
            });
        };
        match policy {
            Some(required_actions) => {
                trial.assign_pad_swap_for_actions(player_id, Some(desired_pad), required_actions)?;
            }
            None => {
                trial.assign_pad_swap(player_id, Some(desired_pad))?;
            }
        }
    }

    let cleared_classes = &edit.cleared_classes;
    let cleared_entire_action = edit.cleared_action;

    let mut swap_candidates: Vec<PlayerSource> = Vec::new();
    if let Some(slot) = trial.player_mut(player_id) {
        let clears_legacy_axis = cleared_classes.contains(&SourceClass::PadAxis)
            || edit.removed.iter().any(|s| matches!(s, PlayerSource::PadAxis(..)))
            || edit.added.iter().any(|s| matches!(s, PlayerSource::PadAxis(..)));
        let preserve_legacy = !clears_legacy_axis && edit.legacy_axis_override.is_none();
        let preserved_legacy_mask = preserve_legacy.then(|| slot.legacy_implicit_axes());
        let has_active_legacy = slot.has_legacy_axis(action);
        if clears_legacy_axis {
            slot.clear_legacy_axis(action);
        }
        let is_protected = |existing: &PlayerSource| {
            edit.protected_sources.contains(existing)
                || (edit.protected_sources.iter().any(|protected| protected.source_class() == existing.source_class())
                    && is_replay_swapped(swapped_in, player_id, action, *existing))
        };
        let to_displace: Vec<PlayerSource> = slot
            .bindings(action)
            .iter()
            .copied()
            .filter(|existing| {
                !edit.added.contains(existing)
                    && (is_removed_or_swapped(&edit.removed, swapped_in, player_id, action, *existing)
                        || (!is_protected(existing)
                            && (cleared_classes.contains(&existing.source_class())
                                || (cleared_entire_action
                                    && (!matches!(existing, PlayerSource::PadAxis(..))
                                        || !has_active_legacy
                                        || clears_legacy_axis)))))
            })
            .collect();
        for displaced in to_displace {
            slot.unbind(action, &displaced);
            if !input::is_reserved_source(displaced) && !swap_candidates.contains(&displaced) {
                swap_candidates.push(displaced);
            }
        }
        if let Some(mask) = preserved_legacy_mask {
            slot.init_legacy_implicit_axes(mask);
        }
    }

    for &source in &edit.added {
        install_source(&mut trial, player_id, action, source, &edit.shared_with, expected_sources, &mut swap_candidates)?;
    }

    let intentionally_emptied = cleared_entire_action
        && edit.added.is_empty()
        && (expected_sources.is_empty() || !edit.protected_sources.is_empty());
    if has_membership_edit && !expected_sources.is_empty() && !intentionally_emptied {
        let restore: Vec<PlayerSource> = trial
            .player(player_id)
            .map(|slot| {
                if slot.bindings(action).is_empty() {
                    expected_sources.to_vec()
                } else if !has_usable_binding(slot, action) {
                    expected_sources
                        .iter()
                        .copied()
                        .filter(|source| {
                            !source.is_pad_source() && !slot.bindings(action).contains(source)
                        })
                        .collect()
                } else {
                    Vec::new()
                }
            })
            .unwrap_or_default();
        for source in restore {
            install_source(&mut trial, player_id, action, source, &edit.shared_with, expected_sources, &mut swap_candidates)?;
        }
    }

    if edit.reorder_to_local {
        if let Some(slot) = trial.player_mut(player_id) {
            slot.reorder_bindings(action, expected_sources);
        }
    }

    if let Some(enable_legacy) = edit.legacy_axis_override {
        if enable_legacy {
            if let Some(implicit_source) = input::legacy_implicit_source(action) {
                resolve_source_conflicts(&mut trial, player_id, action, implicit_source, &edit.shared_with, &mut swap_candidates)?;
            }
        }
        if let Some(slot) = trial.player_mut(player_id) {
            slot.set_legacy_axis(action, enable_legacy);
        }
    }

    *merged = trial;
    Ok(())
}

/// Remove all gamepad sources from `player` (used when a newly added slot could
/// not obtain a gamepad during recovery).
pub(super) fn strip_pad_bindings(player: &mut PlayerBindings) {
    let pad_bindings: Vec<(GameAction, PlayerSource)> = player
        .all_bindings()
        .flat_map(|(action, sources)| {
            sources
                .iter()
                .copied()
                .filter(|source| source.is_pad_source())
                .map(move |source| (action, source))
        })
        .collect();
    for (action, source) in pad_bindings {
        player.unbind(action, &source);
    }
}

fn install_source(
    trial: &mut InputSettings,
    player_id: PlayerId,
    action: GameAction,
    source: PlayerSource,
    shared_with: &[(PlayerId, GameAction, PlayerSource)],
    local_sources: &[PlayerSource],
    swap_candidates: &mut Vec<PlayerSource>,
) -> Result<(), RebindError> {
    if input::is_reserved_action(action) || input::is_reserved_source(source) {
        if let Some(slot) = trial.player_mut(player_id) {
            slot.bind(action, source);
        }
        return Ok(());
    }
    resolve_source_conflicts(trial, player_id, action, source, shared_with, swap_candidates)?;
    if let Some(slot) = trial.player_mut(player_id) {
        let alias_to_remove: Vec<PlayerSource> = slot
            .bindings(action)
            .iter()
            .copied()
            .filter(|existing| {
                *existing != source
                    && !local_sources.contains(existing)
                    && existing.physical_control() == source.physical_control()
            })
            .collect();
        for alias in alias_to_remove {
            slot.unbind(action, &alias);
        }
        slot.bind(action, source);
    }
    Ok(())
}

fn has_usable_binding(slot: &PlayerBindings, action: GameAction) -> bool {
    let has_pad = slot.pad().is_some();
    slot.bindings(action)
        .iter()
        .any(|source| has_pad || !source.is_pad_source())
}

fn sorted_actions(bindings: &PlayerBindings) -> Vec<GameAction> {
    let mut actions: Vec<GameAction> = bindings.all_bindings().map(|(action, _)| action).collect();
    actions.sort_by_key(|action| format!("{action:?}"));
    actions
}

pub(super) fn resolve_source_conflicts(
    trial: &mut InputSettings,
    target_player: PlayerId,
    target_action: GameAction,
    new_source: PlayerSource,
    shared_with: &[(PlayerId, GameAction, PlayerSource)],
    swap_candidates: &mut Vec<PlayerSource>,
) -> Result<(), RebindError> {
    let target_index = target_player.index();
    let target_pad = trial.pad_of(target_player);
    let new_physical = new_source.physical_control();
    let mut conflicts: Vec<(usize, GameAction, PlayerSource)> = Vec::new();
    let mut legacy_conflicts: Vec<(usize, GameAction)> = Vec::new();
    let implicit_owner = input::legacy_implicit_owner(new_source);
    let is_shared_at_edit = |other_id: PlayerId, other_action: GameAction| {
        !input::is_reserved_action(other_action)
            && shared_with.iter().any(|&(peer_id, peer_action, shared_src)| {
                peer_id == other_id
                    && peer_action == other_action
                    && shared_src.physical_control() == new_physical
            })
    };
    for other_index in 0..trial.player_count() {
        let other_id = PlayerId(other_index as u8);
        let Some(other_bindings) = trial.player(other_id) else { continue };
        let same_scope = !new_source.is_pad_source()
            || other_index == target_index
            || (target_pad.is_some() && other_bindings.pad() == target_pad);
        if !same_scope {
            continue;
        }
        if let Some(implicit_action) = implicit_owner {
            if !(other_index == target_index && implicit_action == target_action)
                && other_bindings.has_legacy_axis(implicit_action)
                && !is_shared_at_edit(other_id, implicit_action)
            {
                legacy_conflicts.push((other_index, implicit_action));
            }
        }
        for other_action in sorted_actions(other_bindings) {
            if other_index == target_index && other_action == target_action {
                continue;
            }
            let shared_at_edit = is_shared_at_edit(other_id, other_action);
            for &source in other_bindings.bindings(other_action) {
                if !shared_at_edit && source.physical_control() == new_physical {
                    conflicts.push((other_index, other_action, source));
                }
            }
        }
    }

    for &(_, other_action, _) in &conflicts {
        if input::is_reserved_action(other_action) { return Err(RebindError::ReservedAction); }
    }

    for (other_index, other_action, conflicting_source) in conflicts {
        let other_id = PlayerId(other_index as u8);
        if let Some(other_bindings) = trial.player_mut(other_id) {
            other_bindings.unbind(other_action, &conflicting_source);
        }
        swap_or_strand(trial, other_id, other_action, conflicting_source.source_class(), swap_candidates)?;
    }

    for (other_index, implicit_action) in legacy_conflicts {
        let other_id = PlayerId(other_index as u8);
        if let Some(other_bindings) = trial.player_mut(other_id) {
            other_bindings.clear_legacy_axis(implicit_action);
        }
        swap_or_strand(trial, other_id, implicit_action, SourceClass::PadAxis, swap_candidates)?;
    }
    Ok(())
}

fn swap_or_strand(
    trial: &mut InputSettings,
    other_id: PlayerId,
    other_action: GameAction,
    removed_class: SourceClass,
    swap_candidates: &mut Vec<PlayerSource>,
) -> Result<(), RebindError> {
    if let Some(candidate_position) = swap_candidates.iter().position(|candidate| {
        candidate.source_class() == removed_class
            && !has_physical_collision(trial, other_id, other_action, *candidate, None)
    }) {
        let candidate = swap_candidates.remove(candidate_position);
        if let Some(other_bindings) = trial.player_mut(other_id) {
            other_bindings.bind(other_action, candidate);
        }
    }
    let remaining_in_class = trial.player(other_id).map_or(0, |other_bindings| {
        other_bindings
            .bindings(other_action)
            .iter()
            .filter(|source| source.source_class() == removed_class)
            .count()
    });
    if remaining_in_class == 0 {
        return Err(RebindError::WouldStrand { player: other_id, action: other_action });
    }
    Ok(())
}

pub(super) fn has_physical_collision(
    settings: &InputSettings,
    owner_id: PlayerId,
    owner_action: GameAction,
    candidate: PlayerSource,
    ignore_preexisting_in: Option<&InputSettings>,
) -> bool {
    let owner_index = owner_id.index();
    let owner_pad = settings.pad_of(owner_id);
    let physical = candidate.physical_control();
    let owner_had_candidate = ignore_preexisting_in
        .and_then(|before| before.player(owner_id))
        .is_some_and(|slot| slot.bindings(owner_action).iter().any(|s| s.physical_control() == physical));
    for check_index in 0..settings.player_count() {
        let check_id = PlayerId(check_index as u8);
        let Some(check_bindings) = settings.player(check_id) else { continue };
        let same_scope = !candidate.is_pad_source()
            || check_index == owner_index
            || (owner_pad.is_some() && check_bindings.pad() == owner_pad);
        if !same_scope { continue; }
        if let Some(implicit_action) = input::legacy_implicit_owner(candidate) {
            if !(check_index == owner_index && implicit_action == owner_action)
                && check_bindings.has_legacy_axis(implicit_action)
            {
                let preexisting = owner_had_candidate
                    && ignore_preexisting_in
                        .and_then(|before| before.player(check_id))
                        .is_some_and(|slot| slot.has_legacy_axis(implicit_action));
                if !preexisting { return true; }
            }
        }
        for (check_action, sources) in check_bindings.all_bindings() {
            if check_index == owner_index && check_action == owner_action { continue; }
            if sources.iter().any(|source| source.physical_control() == physical) {
                let preexisting = owner_had_candidate
                    && !input::is_reserved_action(check_action)
                    && ignore_preexisting_in
                        .and_then(|before| before.player(check_id))
                        .is_some_and(|slot| slot.bindings(check_action).iter().any(|s| s.physical_control() == physical));
                if !preexisting { return true; }
            }
        }
    }
    false
}

/// Reset `player`'s bindings to defaults while preserving every player's current
/// pad assignment (used when a deferred `ResetPlayer`'s pad claim was superseded
/// by a later committed pad operation).
pub(super) fn reset_player_bindings_preserving_pads(
    merged: &mut InputSettings,
    player: PlayerId,
    policy: Option<&[GameAction]>,
) -> Result<(), RebindError> {
    let mut trial = merged.clone();
    let mut template = input::default_player_template(player.index());
    template.set_pad(trial.pad_of(player));
    // Reject atomically if preserving `pad: None` would make any previously usable
    // gameplay action (under the applicable policy) unusable under the default template.
    if trial.pad_of(player).is_none() {
        if let Some(existing_slot) = merged.player(player) {
            for (action, sources) in existing_slot.all_bindings() {
                if input::is_reserved_action(action) || sources.is_empty() { continue; }
                if let Some(required) = policy {
                    if !required.contains(&action) { continue; }
                }
                if has_usable_binding(existing_slot, action) && !has_usable_binding(&template, action) {
                    return Err(RebindError::WouldStrand { player, action });
                }
            }
        }
    }
    let shared_sources: Vec<(GameAction, PlayerSource)> = template
        .all_bindings()
        .flat_map(|(action, sources)| sources.iter().copied().map(move |source| (action, source)))
        .filter(|(_, source)| !source.is_pad_source() && !input::is_reserved_source(*source))
        .collect();
    strip_peer_shared_conflicts(&mut trial, player, &shared_sources, None)?;
    if let Some(slot) = trial.player_mut(player) {
        *slot = template;
    }
    *merged = trial;
    Ok(())
}

/// Parameters for replaying a whole-slot replacement (`*player_mut(p) = custom`).
pub(super) struct ReplacePlayerReplay<'a> {
    pub(super) player: PlayerId,
    pub(super) pad: Option<u32>,
    pub(super) bindings: &'a [(GameAction, Vec<PlayerSource>)],
    pub(super) legacy_implicit_axes: u8,
    pub(super) shared_with_peers: &'a [(PlayerId, GameAction, PlayerSource)],
}

/// Replay a whole-slot replacement (`*player_mut(p) = custom`) transactionally,
/// validating shared keyboard/mouse conflicts and pad ownership against peers.
pub(super) fn replay_replace_player(
    merged: &mut InputSettings,
    provenance: (&InputSettings, &InputSettings),
    spec: &ReplacePlayerReplay<'_>,
    (pad_superseded, binding_superseded): (bool, bool),
) -> Result<(), RebindError> {
    let player = spec.player;
    let pad = spec.pad;
    let bindings = spec.bindings;
    let legacy_implicit_axes = spec.legacy_implicit_axes;
    let shared_with_peers = spec.shared_with_peers;
    let mut trial = merged.clone();
    if !binding_superseded {
        let mut shared_sources: Vec<(GameAction, PlayerSource)> = Vec::new();
        let mut replacement = PlayerBindings::new();
        replacement.set_pad(trial.pad_of(player));
        for (action, sources) in bindings {
            for &source in sources {
                let already_bound = [
                    trial.player(player),
                    provenance.0.player(player),
                    provenance.1.player(player),
                ]
                .into_iter()
                .flatten()
                .any(|slot| slot.bindings(*action).contains(&source));
                if !already_bound
                    && !input::is_reserved_action(*action)
                    && input::is_reserved_source(source)
                {
                    return Err(RebindError::ReservedSource);
                }
                if !source.is_pad_source() && !input::is_reserved_source(source) {
                    shared_sources.push((*action, source));
                }
                replacement.bind(*action, source);
            }
        }
        replacement.init_legacy_implicit_axes(legacy_implicit_axes);
        strip_peer_shared_conflicts(&mut trial, player, &shared_sources, Some(shared_with_peers))?;
        if let Some(slot) = trial.player_mut(player) {
            *slot = replacement;
        }
    }
    if !pad_superseded && pad != trial.pad_of(player) {
        match pad {
            Some(new_pad) => {
                let owned_by_other = (0..trial.player_count()).any(|index| {
                    index != player.index()
                        && trial.pad_of(PlayerId(index as u8)) == Some(new_pad)
                });
                if owned_by_other {
                    trial.assign_pad_swap(player, Some(new_pad))?;
                } else if let Some(slot) = trial.player_mut(player) {
                    slot.set_pad(Some(new_pad));
                }
            }
            None => {
                if let Some(slot) = trial.player_mut(player) {
                    slot.set_pad(None);
                }
            }
        }
    }
    // If pad supersession withheld a pad that this replacement's bindings rely on,
    // reject atomically so we never replace working controls with pad-only bindings
    // on a pad-less slot.
    if !binding_superseded && pad_superseded && pad.is_some() && trial.pad_of(player).is_none() {
        if let Some(slot) = trial.player(player) {
            for (action, sources) in bindings {
                if !input::is_reserved_action(*action)
                    && !sources.is_empty()
                    && !has_usable_binding(slot, *action)
                {
                    return Err(RebindError::WouldStrand {
                        player,
                        action: *action,
                    });
                }
            }
        }
    }
    *merged = trial;
    Ok(())
}

fn strip_peer_shared_conflicts(
    trial: &mut InputSettings,
    target: PlayerId,
    shared_sources: &[(GameAction, PlayerSource)],
    shared_with_peers: Option<&[(PlayerId, GameAction, PlayerSource)]>,
) -> Result<(), RebindError> {
    for &(_, shared) in shared_sources {
        let physical = shared.physical_control();
        let class = shared.source_class();
        for other_index in 0..trial.player_count() {
            if other_index == target.index() {
                continue;
            }
            let other_id = PlayerId(other_index as u8);
            let conflicting: Vec<(GameAction, PlayerSource)> = trial
                .player(other_id)
                .map(|slot| {
                    slot.all_bindings()
                        .flat_map(|(other_action, sources)| {
                            sources
                                .iter()
                                .copied()
                                .filter(|source| source.physical_control() == physical)
                                .map(move |source| (other_action, source))
                        })
                        .collect()
                })
                .unwrap_or_default();
            for (other_action, source_to_remove) in conflicting {
                let shared_at_edit = shared_with_peers.is_some_and(|peers| {
                    !input::is_reserved_action(other_action)
                        && peers.iter().any(|&(peer_id, peer_action, peer_source)| {
                            peer_id == other_id
                                && peer_action == other_action
                                && peer_source.physical_control() == physical
                        })
                });
                if shared_at_edit {
                    continue;
                }
                if input::is_reserved_action(other_action) {
                    return Err(RebindError::ReservedAction);
                }
                let Some(other_slot) = trial.player_mut(other_id) else {
                    continue;
                };
                other_slot.unbind(other_action, &source_to_remove);
                let remaining_in_class = other_slot
                    .bindings(other_action)
                    .iter()
                    .filter(|source| source.source_class() == class)
                    .count();
                if remaining_in_class == 0 {
                    return Err(RebindError::WouldStrand {
                        player: other_id,
                        action: other_action,
                    });
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "replay_tests.rs"]
mod tests;
