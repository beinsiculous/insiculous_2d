//! Post-replay ordering, swap-recipient effect reapplication, and clear-flag helpers.

use input::{GameAction, InputSettings, PlayerId, PlayerSource, SourceClass};

use super::reconcile::CommittedOp;
use super::reconcile_ops::ReconcileOp;
use super::reconcile_replay::{resolve_source_conflicts, DirectActionEdit};

pub(super) type ReplaySwap = (PlayerId, GameAction, Option<PlayerSource>, PlayerSource);

pub(super) fn is_replay_swapped(
    swapped_in: &[ReplaySwap],
    player: PlayerId,
    action: GameAction,
    source: PlayerSource,
) -> bool {
    swapped_in
        .iter()
        .any(|&(owner, act, _, actual)| owner == player && act == action && actual == source)
}

pub(super) fn is_removed_or_swapped(
    removed: &[PlayerSource],
    swapped_in: &[ReplaySwap],
    player: PlayerId,
    action: GameAction,
    existing: PlayerSource,
) -> bool {
    removed.contains(&existing)
        || swapped_in.iter().any(|&(owner, act, local_src, actual)| {
            owner == player
                && act == action
                && actual == existing
                && local_src.is_some_and(|local_removed| removed.contains(&local_removed))
        })
}

pub(super) fn restore_pre_op_binding_order(
    before: &InputSettings,
    trial: &mut InputSettings,
    op: &ReconcileOp,
    protected_later: &[(PlayerId, GameAction, PlayerSource)],
) {
    let (op_action, op_source, keep_alternates) = match op {
        ReconcileOp::Rebind { action, source, keep_alternates, .. }
        | ReconcileOp::AssignPadAndRebind { action, source, keep_alternates, .. } => {
            (*action, *source, keep_alternates.as_slice())
        }
        _ => return,
    };
    let target = op.target_player();
    let mut pairs: Vec<(PlayerId, GameAction)> = Vec::new();
    for &(player, action, _) in protected_later {
        if !pairs.contains(&(player, action)) {
            pairs.push((player, action));
        }
    }
    for (player, action) in pairs {
        let Some(before_slot) = before.player(player) else { continue };
        let Some(trial_slot) = trial.player_mut(player) else { continue };
        let original = before_slot.bindings(action);
        if player == target && action == op_action {
            if !keep_alternates.is_empty() {
                trial_slot.reorder_bindings(action, keep_alternates);
            } else if original.contains(&op_source) {
                trial_slot.reorder_bindings(action, original);
            }
        } else {
            trial_slot.reorder_bindings(action, original);
        }
    }
}

pub(super) fn reapply_later_effects(
    merged: &mut InputSettings,
    target: PlayerId,
    op_index: usize,
    affected_actions: &[(PlayerId, GameAction)],
    committed_ops: &[CommittedOp],
    swapped_in: &[ReplaySwap],
) {
    let mut later_ops: Vec<(usize, &DirectActionEdit)> = committed_ops
        .iter()
        .filter_map(|done| match &done.op {
            ReconcileOp::DirectAction(later)
                if done.index > op_index
                    && (later.player == target
                        || affected_actions.contains(&(later.player, later.action))) =>
            {
                Some((done.index, later))
            }
            _ => None,
        })
        .collect();
    if later_ops.is_empty() {
        return;
    }
    later_ops.sort_by_key(|(index, _)| *index);
    for (later_index, later) in later_ops {
        if affected_actions.contains(&(later.player, later.action)) {
            if let Some(slot) = merged.player_mut(later.player) {
                let mut targets: Vec<PlayerSource> = later.removed.clone();
                for &(owner, act, local_src, actual) in swapped_in {
                    if owner == later.player
                        && act == later.action
                        && local_src.is_some_and(|src| later.removed.contains(&src))
                        && !targets.contains(&actual)
                    {
                        targets.push(actual);
                    }
                }
                for removed in targets {
                    let readded = later.added.contains(&removed)
                        || committed_ops.iter().any(|after| {
                            after.index > later_index
                                && (after.op.claimed_sources().contains(&(later.player, removed))
                                    || after.op.swapped_in_entry()
                                        == Some((later.player, later.action, removed)))
                        });
                    if !readded {
                        slot.unbind(later.action, &removed);
                    }
                }
            }
        }
        if later.reorder_to_local {
            if let Some(slot) = merged.player_mut(later.player) {
                slot.reorder_bindings(later.action, &later.surviving_local);
            }
        }
        if let Some(enable_legacy) = later.legacy_axis_override {
            let later_axis_rebind = committed_ops.iter().any(|after| {
                after.index > later_index
                    && match &after.op {
                        ReconcileOp::Rebind { player, action, source, .. }
                        | ReconcileOp::AssignPadAndRebind { player, action, source, .. } => {
                            *player == later.player
                                && *action == later.action
                                && matches!(source, PlayerSource::PadAxis(..))
                        }
                        _ => false,
                    }
            });
            if !later_axis_rebind {
                let mut trial = merged.clone();
                let ok = !enable_legacy
                    || input::legacy_implicit_source(later.action).is_none_or(|src| {
                        resolve_source_conflicts(
                            &mut trial,
                            later.player,
                            later.action,
                            src,
                            &later.shared_with,
                            &mut Vec::new(),
                        )
                        .is_ok()
                    });
                if ok {
                    if let Some(slot) = trial.player_mut(later.player) {
                        slot.set_legacy_axis(later.action, enable_legacy);
                    }
                    *merged = trial;
                }
            }
        }
    }
}

pub(super) fn update_clear_flags(
    edit: &mut DirectActionEdit,
    player: PlayerId,
    action: GameAction,
    class: SourceClass,
    remaining_sources: &[PlayerSource],
    session_added: &[(PlayerId, GameAction, PlayerSource)],
    retained_legacy_axis: bool,
) {
    let is_newly_added = |rem: &PlayerSource| {
        edit.added.contains(rem) || session_added.contains(&(player, action, *rem))
    };
    let class_cleared = !remaining_sources
        .iter()
        .any(|rem| rem.source_class() == class && !is_newly_added(rem));
    let action_cleared =
        !retained_legacy_axis && !remaining_sources.iter().any(|rem| !is_newly_added(rem));
    if class_cleared && !edit.cleared_classes.contains(&class) {
        edit.cleared_classes.push(class);
    }
    edit.cleared_action |= action_cleared;
    for &rem in remaining_sources {
        if session_added.contains(&(player, action, rem)) && !edit.protected_sources.contains(&rem) {
            edit.protected_sources.push(rem);
        }
    }
}

pub(super) fn update_rebind_provenance(
    session_added: &mut Vec<(PlayerId, GameAction, PlayerSource)>,
    baseline_removed: &mut Vec<(PlayerId, GameAction, PlayerSource)>,
    player: PlayerId,
    action: GameAction,
    source: PlayerSource,
    keep_alternates: &[PlayerSource],
    swapped_in: Option<(PlayerId, GameAction, PlayerSource)>,
) {
    if keep_alternates.is_empty() {
        let class = source.source_class();
        session_added.retain(|(owner, act, src)| {
            !(*owner == player && *act == action && src.source_class() == class)
        });
        baseline_removed.retain(|(owner, act, src)| {
            !(*owner == player && *act == action && src.source_class() == class)
        });
    }
    if let Some(entry) = swapped_in {
        baseline_removed.retain(|removed| removed != &entry);
        if !session_added.contains(&entry) {
            session_added.push(entry);
        }
    }
}

pub(super) fn clears_legacy_direction(action: GameAction, source: PlayerSource) -> bool {
    matches!(source, PlayerSource::PadAxis(..))
        && matches!(
            action,
            GameAction::MoveLeft | GameAction::MoveRight | GameAction::MoveDown | GameAction::MoveUp
        )
}

pub(super) fn push_set_legacy_axis(
    coalesced: &mut Vec<ReconcileOp>,
    player: PlayerId,
    action: GameAction,
    enabled: bool,
    shared_with: &[(PlayerId, GameAction)],
) {
    let legacy_shared: Vec<(PlayerId, GameAction, PlayerSource)> = if enabled {
        input::legacy_implicit_source(action).map_or_else(Vec::new, |src| {
            shared_with.iter().map(|&(peer, peer_action)| (peer, peer_action, src)).collect()
        })
    } else {
        Vec::new()
    };
    if let Some(ReconcileOp::DirectAction(edit)) = coalesced.last_mut() {
        if edit.player == player && edit.action == action {
            edit.legacy_axis_override = Some(enabled);
            edit.shared_with.extend(legacy_shared);
            return;
        }
    }
    coalesced.push(ReconcileOp::DirectAction(DirectActionEdit {
        player, action, removed: Vec::new(), added: Vec::new(),
        cleared_classes: Vec::new(), cleared_action: false, protected_sources: Vec::new(),
        surviving_local: Vec::new(), reorder_to_local: false,
        legacy_axis_override: Some(enabled), shared_with: legacy_shared,
    }));
}

pub(super) fn push_reorder(
    coalesced: &mut Vec<ReconcileOp>,
    player: PlayerId,
    action: GameAction,
    order: &[PlayerSource],
) {
    if let Some(ReconcileOp::DirectAction(edit)) = coalesced.last_mut() {
        if edit.player == player && edit.action == action {
            edit.surviving_local = order.to_vec();
            edit.reorder_to_local = true;
            return;
        }
    }
    coalesced.push(ReconcileOp::DirectAction(DirectActionEdit {
        player, action, removed: Vec::new(), added: Vec::new(),
        cleared_classes: Vec::new(), cleared_action: false, protected_sources: Vec::new(),
        surviving_local: order.to_vec(), reorder_to_local: true,
        legacy_axis_override: None, shared_with: Vec::new(),
    }));
}

pub(super) fn superseded_by_failed_ops(
    committed_ops: &[CommittedOp],
    remaining: &[(usize, ReconcileOp)],
) -> Vec<usize> {
    committed_ops
        .iter()
        .filter(|done| {
            let pad_superseded = remaining.iter().any(|(failed_index, failed_op)| {
                *failed_index > done.index
                    && failed_op.target_player() == done.op.target_player()
                    && failed_op.supersedes_pad(&done.op)
            });
            let binding_superseded = remaining.iter().any(|(failed_index, failed_op)| {
                *failed_index > done.index
                    && failed_op.target_player() == done.op.target_player()
                    && failed_op.supersedes_binding(&done.op)
            });
            done.op.is_fully_superseded(pad_superseded, binding_superseded)
        })
        .map(|done| done.index)
        .collect()
}

#[cfg(test)]
mod tests {
    use input::{GameAction, InputSettings, PlayerId, PlayerSource};
    use winit::keyboard::KeyCode;

    use crate::input_settings_io::{load_or_create, recover_and_save_input, save};

    #[test]
    fn rejected_clone_restoration_rolls_back_canceled_rebind_and_keeps_independent_edits() {
        let dir = std::env::temp_dir().join(format!(
            "insiculous_rejected_clone_rollback_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let primary_path = dir.join("primary.json");

        let baseline = InputSettings::default_two_player();
        let mut local = InputSettings::default_two_player();
        let original_p1 = local.player(PlayerId::P1).expect("P1").clone();
        local
            .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyQ))
            .expect("temporary P1 MoveUp = Q");
        local
            .rebind_with_swap(PlayerId::P2, GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyR))
            .expect("independent P2 Action1 = R");
        *local.player_mut(PlayerId::P1).expect("P1") = original_p1;

        let mut primary = InputSettings::default_two_player();
        primary
            .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyK))
            .expect("primary P1 MoveUp = K");
        primary
            .rebind_with_swap(PlayerId::P2, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyW))
            .expect("primary P2 sole MoveUp = W");
        save(&primary_path, &primary).expect("save primary");

        let (recovered, _) = recover_and_save_input(
            &primary_path, None, &local, &baseline, true, false, None,
        )
        .expect("recover after rejected clone restoration");
        let keyboard_only = |settings: &InputSettings, player: PlayerId, action: GameAction| -> Vec<PlayerSource> {
            settings
                .player(player)
                .expect("player")
                .bindings(action)
                .iter()
                .copied()
                .filter(|source| matches!(source, PlayerSource::Keyboard(_)))
                .collect()
        };
        assert_eq!(keyboard_only(&recovered, PlayerId::P1, GameAction::MoveUp), vec![PlayerSource::Keyboard(KeyCode::KeyK)]);
        assert_eq!(keyboard_only(&recovered, PlayerId::P2, GameAction::MoveUp), vec![PlayerSource::Keyboard(KeyCode::KeyW)]);
        assert_eq!(keyboard_only(&recovered, PlayerId::P2, GameAction::Action1), vec![PlayerSource::Keyboard(KeyCode::KeyR)]);

        let reloaded = load_or_create(&primary_path);
        assert_eq!(keyboard_only(&reloaded, PlayerId::P1, GameAction::MoveUp), vec![PlayerSource::Keyboard(KeyCode::KeyK)]);
        assert_eq!(keyboard_only(&reloaded, PlayerId::P2, GameAction::MoveUp), vec![PlayerSource::Keyboard(KeyCode::KeyW)]);
        assert_eq!(keyboard_only(&reloaded, PlayerId::P2, GameAction::Action1), vec![PlayerSource::Keyboard(KeyCode::KeyR)]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unbind_of_swapped_in_key_removes_recovered_outgoing_key() {
        let dir = std::env::temp_dir().join(format!(
            "insiculous_unbind_swapped_recovered_key_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let primary_path = dir.join("primary.json");

        let baseline = InputSettings::default_two_player();
        let mut local = InputSettings::default_two_player();
        // Locally MoveUp=W, MoveDown=S -> rebind MoveUp=S swaps W onto MoveDown, then unbind W.
        local
            .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyS))
            .expect("swap MoveUp W with MoveDown S");
        local
            .player_mut(PlayerId::P1)
            .expect("P1")
            .unbind(GameAction::MoveDown, &PlayerSource::Keyboard(KeyCode::KeyW));

        // Recovered file has MoveUp=K, MoveDown=S -> replay swaps K onto MoveDown.
        let mut primary = InputSettings::default_two_player();
        primary
            .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyK))
            .expect("primary MoveUp = K");
        save(&primary_path, &primary).expect("save primary");

        let (recovered, _) = recover_and_save_input(
            &primary_path, None, &local, &baseline, true, false, None,
        )
        .expect("recover swap + unbind of swapped-in key");
        let keyboard_only = |settings: &InputSettings, action: GameAction| -> Vec<PlayerSource> {
            settings
                .player(PlayerId::P1)
                .expect("P1")
                .bindings(action)
                .iter()
                .copied()
                .filter(|source| matches!(source, PlayerSource::Keyboard(_)))
                .collect()
        };
        assert_eq!(keyboard_only(&recovered, GameAction::MoveUp), vec![PlayerSource::Keyboard(KeyCode::KeyS)]);
        assert!(keyboard_only(&recovered, GameAction::MoveDown).is_empty(), "swapped-in K must be removed");

        let reloaded = load_or_create(&primary_path);
        assert_eq!(keyboard_only(&reloaded, GameAction::MoveUp), vec![PlayerSource::Keyboard(KeyCode::KeyS)]);
        assert!(keyboard_only(&reloaded, GameAction::MoveDown).is_empty(), "reloaded MoveDown must stay keyboard-free");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn explicit_rebind_invalidates_prior_swap_provenance_before_later_unbind() {
        let dir = std::env::temp_dir().join(format!(
            "insiculous_rebind_invalidates_swap_provenance_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let primary_path = dir.join("primary.json");

        let baseline = InputSettings::default_two_player();
        let mut local = InputSettings::default_two_player();
        // 1. MoveUp = S swaps W onto MoveDown.
        local
            .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyS))
            .expect("MoveUp = S");
        // 2. Explicitly rebind MoveDown = K (replaces keyboard class).
        local
            .rebind_with_swap(PlayerId::P1, GameAction::MoveDown, PlayerSource::Keyboard(KeyCode::KeyK))
            .expect("MoveDown = K");
        // 3. Bind W onto MoveDown, 4. Action3 = Q, 5. Unbind W from MoveDown -> MoveDown = [K].
        local
            .player_mut(PlayerId::P1)
            .expect("P1")
            .bind(GameAction::MoveDown, PlayerSource::Keyboard(KeyCode::KeyW));
        local
            .rebind_with_swap(PlayerId::P1, GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ))
            .expect("Action3 = Q");
        local
            .player_mut(PlayerId::P1)
            .expect("P1")
            .unbind(GameAction::MoveDown, &PlayerSource::Keyboard(KeyCode::KeyW));

        let mut primary = InputSettings::default_two_player();
        primary
            .rebind_with_swap(PlayerId::P1, GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyK))
            .expect("primary MoveUp = K");
        save(&primary_path, &primary).expect("save primary");

        let (recovered, _) = recover_and_save_input(
            &primary_path, None, &local, &baseline, true, false, None,
        )
        .expect("recover after rebind invalidates swap provenance");
        let keyboard_only = |settings: &InputSettings, action: GameAction| -> Vec<PlayerSource> {
            settings
                .player(PlayerId::P1)
                .expect("P1")
                .bindings(action)
                .iter()
                .copied()
                .filter(|source| matches!(source, PlayerSource::Keyboard(_)))
                .collect()
        };
        assert_eq!(keyboard_only(&recovered, GameAction::MoveUp), vec![PlayerSource::Keyboard(KeyCode::KeyS)]);
        assert_eq!(keyboard_only(&recovered, GameAction::MoveDown), vec![PlayerSource::Keyboard(KeyCode::KeyK)]);
        assert_eq!(keyboard_only(&recovered, GameAction::Action3), vec![PlayerSource::Keyboard(KeyCode::KeyQ)]);

        let reloaded = load_or_create(&primary_path);
        assert_eq!(keyboard_only(&reloaded, GameAction::MoveUp), vec![PlayerSource::Keyboard(KeyCode::KeyS)]);
        assert_eq!(keyboard_only(&reloaded, GameAction::MoveDown), vec![PlayerSource::Keyboard(KeyCode::KeyK)]);
        assert_eq!(keyboard_only(&reloaded, GameAction::Action3), vec![PlayerSource::Keyboard(KeyCode::KeyQ)]);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
