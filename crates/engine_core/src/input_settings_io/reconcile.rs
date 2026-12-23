//! Non-destructive ordered-operation reconciliation for `Unreadable` input recovery.

use input::{GameAction, InputEditOp, InputSettings, PlayerBindings, PlayerId, RebindError};

use super::reconcile_baseline::{
    changed_actions_and_pads, materialize_slot_if_needed, materialize_swap_peer_if_needed,
    partition_for_deferred_reset, preserve_runtime_slots, prune_direct_edit,
    record_swapped_sources, synthesize_unexplained_baseline_ops,
};
use super::reconcile_effects::{
    reapply_later_effects, restore_pre_op_binding_order, superseded_by_failed_ops, ReplaySwap,
};
use super::reconcile_ops::{coalesce_ops, ReconcileOp};
use super::reconcile_replay::{
    has_physical_collision, replay_direct_action, replay_replace_player,
    reset_player_bindings_preserving_pads, strip_pad_bindings, ReplacePlayerReplay,
};

/// Outcome of reconciling local `Unreadable`-session edits onto recovered bindings.
#[derive(Debug, Clone)]
pub(crate) struct ReconcileOutcome {
    pub settings: InputSettings,
    pub rejected_pad_transfers: Vec<(PlayerId, RebindError)>,
}

struct ReplayContext<'a> {
    local: &'a InputSettings,
    base_merged: &'a InputSettings,
    baseline: &'a InputSettings,
    global_policy: Option<&'a [GameAction]>,
}

pub(super) struct CommittedOp {
    pub(super) index: usize,
    pub(super) op: ReconcileOp,
    pub(super) affected_actions: Vec<(PlayerId, GameAction)>,
    pub(super) affected_pads: Vec<PlayerId>,
    pub(super) pad_superseded: bool,
    pub(super) binding_superseded: bool,
    pub(super) protected_later: Vec<(PlayerId, GameAction, input::PlayerSource)>,
}

/// Reconcile local input edits made while a slot was `Unreadable` onto `fresh`
/// recovered bindings, returning the merged [`InputSettings`].
#[cfg(test)]
pub(crate) fn reconcile_recovered_input(
    fresh: InputSettings,
    local: &InputSettings,
    baseline: &InputSettings,
) -> InputSettings {
    reconcile_recovered_input_checked(fresh, local, baseline).settings
}

/// Reconcile local input edits made while a slot was `Unreadable` onto `fresh`
/// recovered bindings by replaying the ordered committed edit log transactionally.
pub(crate) fn reconcile_recovered_input_checked(
    fresh: InputSettings,
    local: &InputSettings,
    baseline: &InputSettings,
) -> ReconcileOutcome {
    let global_policy = local.required_actions_policy().map(|actions| actions.to_vec());
    let raw_ops = local.collected_edit_ops();

    // If `ResetAll` occurred in the session, start from defaults for the slots
    // that existed when `ResetAll` ran and replay only edits after it.
    let last_reset_all = raw_ops
        .iter()
        .enumerate()
        .rev()
        .find_map(|(index, op)| match op {
            InputEditOp::ResetAll { persisted_count } => Some((index, *persisted_count)),
            _ => None,
        });
    let (mut merged, ops_slice) = if let Some((reset_index, reset_count)) = last_reset_all {
        let reset_players: Vec<PlayerBindings> = (0..reset_count.max(2))
            .map(input::default_player_template)
            .collect();
        (InputSettings::from_players(reset_players), &raw_ops[reset_index + 1..])
    } else {
        (fresh.clone(), &raw_ops[..])
    };

    let base_merged = merged.clone();
    let initial_slot_count = merged.player_count();
    let mut ops = if last_reset_all.is_none() {
        synthesize_unexplained_baseline_ops(baseline, local)
    } else {
        Vec::new()
    };
    ops.extend(coalesce_ops(ops_slice));
    let replay_ctx = ReplayContext {
        local,
        base_merged: &fresh,
        baseline,
        global_policy: global_policy.as_deref(),
    };
    let mut active_ops: Vec<(usize, ReconcileOp)> = ops.into_iter().enumerate().collect();
    let (merged, newly_added_slots, final_errors) = loop {
        // Track every slot that has an explicit pad op anywhere in the batch so an
        // earlier keyboard edit never seeds a synthetic template pad that a later
        // pad op could swap onto an existing player.
        let slots_with_pad_op: Vec<usize> = active_ops
            .iter()
            .filter(|(_, op)| op.is_pad_op())
            .map(|(_, op)| op.target_player().index())
            .collect();
        merged = base_merged.clone();
        let mut newly_added_slots: Vec<usize> = Vec::new();
        let mut pending: Vec<(usize, ReconcileOp)> = active_ops.clone();
        let mut committed_ops: Vec<CommittedOp> = Vec::new();
        let mut replay_swapped: Vec<ReplaySwap> = Vec::new();
        let (final_remaining, pass_final_errors) = loop {
            let before_len = pending.len();
            let mut remaining: Vec<(usize, ReconcileOp)> = Vec::new();
            let mut pass_errors: Vec<(PlayerId, RebindError)> = Vec::new();

        for (op_index, mut op) in pending {
            if let ReconcileOp::DirectAction(ref mut edit) = op {
                for done in &committed_ops {
                    if done.index > op_index {
                        prune_direct_edit(edit, &done.op);
                    }
                }
                if edit.added.is_empty()
                    && edit.removed.is_empty()
                    && edit.cleared_classes.is_empty()
                    && !edit.cleared_action
                    && !edit.reorder_to_local
                    && edit.legacy_axis_override.is_none()
                {
                    continue;
                }
            }
            let pad_superseded = committed_ops
                .iter()
                .any(|done| done.index > op_index && done.op.supersedes_pad(&op));
            let binding_superseded = committed_ops
                .iter()
                .any(|done| done.index > op_index && done.op.supersedes_binding(&op));
            if op.is_fully_superseded(pad_superseded, binding_superseded) {
                continue;
            }
            let target = op.target_player();
            materialize_slot_if_needed(
                &mut merged,
                local,
                target.index(),
                &slots_with_pad_op,
                &mut newly_added_slots,
            );
            let before_snapshot = merged.clone();
            let before_added_len = newly_added_slots.len();
            materialize_swap_peer_if_needed(
                &mut merged,
                local,
                &op,
                pad_superseded,
                &slots_with_pad_op,
                &mut newly_added_slots,
            );
            let mut recorded_protected: Vec<(PlayerId, GameAction, input::PlayerSource)> = Vec::new();
            let mut reconstructed_mask: Option<Vec<bool>> = None;
            let apply_result = if matches!(
                op,
                ReconcileOp::ResetPlayer { .. } | ReconcileOp::ReplacePlayer { .. }
            ) {
                let cross_player_touched_target = committed_ops.iter().any(|done| {
                    done.index > op_index
                        && done.op.target_player() != target
                        && (done.affected_actions.iter().any(|(player, _)| *player == target)
                            || (!pad_superseded && done.affected_pads.contains(&target)))
                });
                if cross_player_touched_target {
                    Err(RebindError::WouldStrand {
                        player: target,
                        action: GameAction::Action1,
                    })
                } else {
                    // Rebuild from `base_merged` in causal order, deferring later ops on
                    // `target` together with any peer ops that depend on their side effects.
                    let is_later = partition_for_deferred_reset(&committed_ops, op_index, &op, pad_superseded);
                    let (mut pre_ops, mut later_ops): (Vec<&CommittedOp>, Vec<&CommittedOp>) = (Vec::new(), Vec::new());
                    for (done, &later) in committed_ops.iter().zip(is_later.iter()) {
                        if later { later_ops.push(done); } else { pre_ops.push(done); }
                    }

                    let mut trial = base_merged.clone();
                    let mut trial_added: Vec<usize> = Vec::new();
                    let mut trial_swapped: Vec<ReplaySwap> = Vec::new();
                    let mut run_step = |step_op: &ReconcileOp,
                                        sup: (bool, bool),
                                        prot: &[(PlayerId, GameAction, input::PlayerSource)]|
                     -> Result<(), RebindError> {
                        materialize_slot_if_needed(
                            &mut trial, local, step_op.target_player().index(),
                            &slots_with_pad_op, &mut trial_added,
                        );
                        materialize_swap_peer_if_needed(
                            &mut trial, local, step_op, sup.0, &slots_with_pad_op, &mut trial_added,
                        );
                        apply_with_protected(&mut trial, step_op, &replay_ctx, sup, prot, &mut trial_swapped)
                    };
                    let mut res = Ok(());
                    for prev in pre_ops {
                        if let Err(err) = run_step(&prev.op, (prev.pad_superseded, prev.binding_superseded), &prev.protected_later) {
                            res = Err(err);
                            break;
                        }
                    }
                    if res.is_ok() {
                        res = run_step(&op, (pad_superseded, binding_superseded), &[]);
                    }
                    if res.is_ok() {
                        for later in later_ops {
                            if let Err(err) = run_step(&later.op, (later.pad_superseded, later.binding_superseded), &later.protected_later) {
                                res = Err(err);
                                break;
                            }
                        }
                    }
                    if res.is_ok() {
                        merged = trial;
                        replay_swapped = trial_swapped;
                        for idx in trial_added {
                            if !newly_added_slots.contains(&idx) {
                                newly_added_slots.push(idx);
                            }
                        }
                        reconstructed_mask = Some(is_later);
                    }
                    res
                }
            } else {
                // When retrying a deferred `Rebind` / `AssignPadAndRebind` after a later
                // `DirectAction` already added alternate keys on the same `(player, action)`,
                // preserve those later-added sources across the class replacement.
                recorded_protected = match &op {
                    ReconcileOp::Rebind { player, action, source, keep_alternates, .. }
                    | ReconcileOp::AssignPadAndRebind { player, action, source, keep_alternates, .. }
                        if !binding_superseded =>
                    {
                        let op_physical = source.physical_control();
                        let mut kept: Vec<(PlayerId, GameAction, input::PlayerSource)> = Vec::new();
                        let mut retain = |owner: PlayerId, act: GameAction, candidate: input::PlayerSource| {
                            if merged.player(owner).is_some_and(|slot| slot.bindings(act).contains(&candidate))
                                && !kept.contains(&(owner, act, candidate))
                            {
                                kept.push((owner, act, candidate));
                            }
                        };
                        for &alt in keep_alternates {
                            if alt.physical_control() != op_physical { retain(*player, *action, alt); }
                        }
                        for done in &committed_ops {
                            if done.index <= op_index { continue; }
                            if let ReconcileOp::DirectAction(later) = &done.op {
                                if later.player == *player && later.action == *action {
                                    for &later_source in &later.added {
                                        if later_source.physical_control() != op_physical {
                                            retain(*player, *action, later_source);
                                        }
                                    }
                                } else if done.op.shares_control_with(*player, *action, *source) {
                                    for &later_source in &later.added {
                                        if later_source.physical_control() == op_physical {
                                            retain(later.player, later.action, later_source);
                                        }
                                    }
                                }
                            } else if let ReconcileOp::ReplacePlayer { player: later_player, bindings, .. } = &done.op {
                                if done.op.shares_control_with(*player, *action, *source) {
                                    for (later_action, sources) in bindings {
                                        for &later_source in sources {
                                            if later_source.physical_control() == op_physical {
                                                retain(*later_player, *later_action, later_source);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        kept
                    }
                    _ => Vec::new(),
                };
                apply_with_protected(
                    &mut merged,
                    &op,
                    &replay_ctx,
                    (pad_superseded, binding_superseded),
                    &recorded_protected,
                    &mut replay_swapped,
                )
            };
            match apply_result {
                Ok(()) => {
                    let (initial_actions, _) = changed_actions_and_pads(&before_snapshot, &merged);
                    reapply_later_effects(
                        &mut merged, target, op_index, &initial_actions, &committed_ops, &replay_swapped,
                    );
                    let (affected_actions, affected_pads) =
                        changed_actions_and_pads(&before_snapshot, &merged);
                    let committed = CommittedOp {
                        index: op_index,
                        op,
                        affected_actions,
                        affected_pads,
                        pad_superseded,
                        binding_superseded,
                        protected_later: recorded_protected,
                    };
                    if let Some(is_later) = reconstructed_mask {
                        let mut reordered = Vec::with_capacity(committed_ops.len() + 1);
                        let mut deferred_later = Vec::new();
                        for (done, later) in committed_ops.drain(..).zip(is_later) {
                            if later {
                                deferred_later.push(done);
                            } else {
                                reordered.push(done);
                            }
                        }
                        reordered.push(committed);
                        reordered.extend(deferred_later);
                        committed_ops = reordered;
                    } else {
                        committed_ops.push(committed);
                    }
                }
                Err(error) => {
                    merged = before_snapshot;
                    newly_added_slots.truncate(before_added_len);
                    pass_errors.push((target, error));
                    remaining.push((op_index, op));
                }
            }
        }

            if remaining.is_empty() || remaining.len() == before_len {
                break (remaining, pass_errors);
            }
            pending = remaining;
        };
        let dropped = superseded_by_failed_ops(&committed_ops, &final_remaining);
        if dropped.is_empty() {
            break (merged, newly_added_slots, pass_final_errors);
        }
        active_ops.retain(|(index, _)| !dropped.contains(index));
    };

    for &(player_id, error) in &final_errors {
        log::warn!("Input recovery skipped conflicting edit for {:?}: {:?}", player_id, error);
    }

    // Strip inert pad bindings from newly added slots whose pad remained None,
    // and drop trailing newly added slots that retained no usable non-Menu control.
    let mut final_players: Vec<PlayerBindings> = (0..merged.player_count())
        .map(|index| merged.player(PlayerId(index as u8)).cloned().unwrap_or_default())
        .collect();
    for index in newly_added_slots {
        if index < final_players.len() && final_players[index].pad().is_none() {
            strip_pad_bindings(&mut final_players[index]);
            let has_usable_non_menu = final_players[index]
                .all_bindings()
                .any(|(action, sources)| action != GameAction::Menu && !sources.is_empty());
            if !has_usable_non_menu {
                final_players[index] = PlayerBindings::new();
            }
        }
    }
    while final_players.len() > initial_slot_count
        && final_players
            .last()
            .is_some_and(|slot| slot.pad().is_none() && slot.all_bindings().next().is_none())
    {
        final_players.pop();
    }

    let mut settings = InputSettings::from_players(final_players);
    settings.set_required_actions_policy(global_policy);
    preserve_runtime_slots(&mut settings, local);
    ReconcileOutcome {
        settings,
        rejected_pad_transfers: final_errors,
    }
}

fn apply_with_protected(
    merged: &mut InputSettings,
    op: &ReconcileOp,
    replay_ctx: &ReplayContext<'_>,
    superseded: (bool, bool),
    protected_later: &[(PlayerId, GameAction, input::PlayerSource)],
    swapped_in: &mut Vec<ReplaySwap>,
) -> Result<(), RebindError> {
    let before = merged.clone();
    let res = if protected_later.is_empty() {
        apply_reconcile_op(merged, op, replay_ctx, superseded, swapped_in)
    } else {
        let target = op.target_player();
        let op_rebind = match op {
            ReconcileOp::Rebind { action, source, .. }
            | ReconcileOp::AssignPadAndRebind { action, source, .. } => {
                Some((*action, source.physical_control()))
            }
            _ => None,
        };
        let mut trial = merged.clone();
        for &(prot_player, prot_action, prot_source) in protected_later {
            if let Some(slot) = trial.player_mut(prot_player) {
                slot.unbind(prot_action, &prot_source);
            }
        }
        let inner = apply_reconcile_op(&mut trial, op, replay_ctx, superseded, swapped_in);
        if inner.is_ok() {
            for &(prot_player, prot_action, prot_source) in protected_later {
                let shared_with_rebind = op_rebind.is_some_and(|(op_act, op_phys)| {
                    prot_source.physical_control() == op_phys
                        && !(prot_player == target && prot_action == op_act)
                });
                if !shared_with_rebind
                    && has_physical_collision(&trial, prot_player, prot_action, prot_source, Some(&before))
                {
                    return Err(RebindError::WouldStrand { player: prot_player, action: prot_action });
                }
                if let Some(slot) = trial.player_mut(prot_player) {
                    slot.bind(prot_action, prot_source);
                }
            }
            restore_pre_op_binding_order(&before, &mut trial, op, protected_later);
            *merged = trial;
        }
        inner
    };
    if res.is_ok() {
        record_swapped_sources(&before, merged, op, swapped_in);
    }
    res
}

fn apply_reconcile_op(
    merged: &mut InputSettings,
    op: &ReconcileOp,
    replay_ctx: &ReplayContext<'_>,
    (pad_superseded, binding_superseded): (bool, bool),
    swapped_in: &[ReplaySwap],
) -> Result<(), RebindError> {
    let local = replay_ctx.local;
    let global_policy = replay_ctx.global_policy;
    match op {
        ReconcileOp::AssignPad { player, pad, policy, .. } => {
            match policy.as_deref() {
                Some(required_actions) => {
                    merged.assign_pad_swap_for_actions(*player, *pad, required_actions)?;
                }
                None => {
                    merged.assign_pad_swap(*player, *pad)?;
                }
            }
            Ok(())
        }
        ReconcileOp::AssignPadAndRebind {
            player,
            pad_id,
            action,
            source,
            policy,
            ..
        } => {
            if pad_superseded {
                if source.is_pad_source() && merged.pad_of(*player).is_none() {
                    return Err(RebindError::WouldStrand {
                        player: *player,
                        action: *action,
                    });
                }
                return merged.rebind_with_swap(*player, *action, *source).map(|_| ());
            }
            if binding_superseded {
                match policy.as_deref() {
                    Some(required_actions) => {
                        merged.assign_pad_swap_for_actions(*player, Some(*pad_id), required_actions)?;
                    }
                    None => {
                        merged.assign_pad_swap(*player, Some(*pad_id))?;
                    }
                }
                return Ok(());
            }
            match policy.as_deref() {
                Some(required_actions) => {
                    merged.assign_pad_and_rebind_for_actions(
                        *player,
                        *pad_id,
                        *action,
                        *source,
                        required_actions,
                    )?;
                }
                None => {
                    merged.assign_pad_and_rebind(*player, *pad_id, *action, *source)?;
                }
            }
            Ok(())
        }
        ReconcileOp::Rebind {
            player,
            action,
            source,
            ..
        } => {
            if source.is_pad_source() && merged.pad_of(*player).is_none() {
                let action_is_pad_only_locally = local
                    .player(*player)
                    .is_some_and(|slot| {
                        let sources = slot.bindings(*action);
                        !sources.is_empty() && sources.iter().all(|s| s.is_pad_source())
                    });
                if action_is_pad_only_locally {
                    if pad_superseded {
                        return Err(RebindError::WouldStrand {
                            player: *player,
                            action: *action,
                        });
                    }
                    let Some(fallback_pad) = local.pad_of(*player) else {
                        return Err(RebindError::WouldStrand {
                            player: *player,
                            action: *action,
                        });
                    };
                    return match global_policy {
                        Some(required_actions) => merged
                            .assign_pad_and_rebind_for_actions(
                                *player,
                                fallback_pad,
                                *action,
                                *source,
                                required_actions,
                            )
                            .map(|_| ()),
                        None => merged
                            .assign_pad_and_rebind(*player, fallback_pad, *action, *source)
                            .map(|_| ()),
                    };
                }
            }
            merged.rebind_with_swap(*player, *action, *source).map(|_| ())
        }
        ReconcileOp::ResetPlayer { player, policy, .. } => {
            if pad_superseded {
                return reset_player_bindings_preserving_pads(merged, *player, policy.as_deref());
            }
            let result = match policy.as_deref() {
                Some(required_actions) => {
                    merged.reset_player_to_defaults_for_actions(*player, required_actions)
                }
                None => merged.reset_player_to_defaults(*player),
            };
            result
                .map(|_| ())
                .map_err(|conflict| RebindError::WouldStrand {
                    player: conflict.blocked_by,
                    action: conflict.action,
                })
        }
        ReconcileOp::ReplacePlayer {
            player, pad, bindings, legacy_implicit_axes, shared_with_peers,
        } => replay_replace_player(
            merged,
            (replay_ctx.base_merged, replay_ctx.baseline),
            &ReplacePlayerReplay {
                player: *player, pad: *pad, bindings,
                legacy_implicit_axes: *legacy_implicit_axes, shared_with_peers,
            },
            (pad_superseded, binding_superseded),
        ),
        ReconcileOp::DirectAction(edit) => {
            replay_direct_action(merged, edit, local, global_policy, pad_superseded, swapped_in)
        }
    }
}
