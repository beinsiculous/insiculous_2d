//! Transactional control rebinding, physical-control alias detection, pad
//! swapping, and safe per-player / all-player resets for [`InputSettings`].

mod pad;
mod types;

pub use pad::{legacy_implicit_owner, legacy_implicit_source};
pub use types::{
    default_player_template, is_reserved_action, is_reserved_source, reset_templates, PhysicalControl, RebindError,
    RebindOutcome, ResetConflict, ResetOutcome, SourceClass,
};
pub(crate) use types::collision_adjusted_template;

use pad::{assign_pad_swap_validated, resolve_legacy_conflicts, validate_swapped_source_conflicts};

use crate::input_mapping::GameAction;
use crate::player::{mark_cross_player_swap, InputEditOp, InputSettings, PlayerBindings, PlayerId, PlayerSource, SlotDefaults};

impl InputSettings {
    /// Enforce single-owner gamepad assignment transactionally:
    /// - Resolves ownership conflicts on **both** `target_pad` and `player`'s previous pad.
    /// - Rejects any transfer (or clearing to `None`) that would leave a player
    ///   with any bound non-Menu action having only gamepad sources and `pad == None`.
    pub fn assign_pad_swap(
        &mut self,
        player: PlayerId,
        target_pad: Option<u32>,
    ) -> Result<Option<PlayerId>, RebindError> {
        self.assign_pad_swap_internal(player, target_pad, None)
    }

    /// Like [`Self::assign_pad_swap`], validating only the game's explicit
    /// `required_actions` policy (falls back to all bound non-Menu actions when empty).
    pub fn assign_pad_swap_for_actions(
        &mut self,
        player: PlayerId,
        target_pad: Option<u32>,
        required_actions: &[GameAction],
    ) -> Result<Option<PlayerId>, RebindError> {
        self.assign_pad_swap_internal(player, target_pad, Some(required_actions))
    }

    fn assign_pad_swap_internal(
        &mut self,
        player: PlayerId,
        target_pad: Option<u32>,
        required_actions: Option<&[GameAction]>,
    ) -> Result<Option<PlayerId>, RebindError> {
        let index = player.index();
        if index >= self.players_slice().len() {
            return Err(RebindError::UnknownPlayer);
        }
        self.drain_direct_edits();
        let mut candidate = self.players_slice().to_vec();
        let (swapped, touched) =
            assign_pad_swap_validated(&mut candidate, index, target_pad, required_actions)?;
        if let Some(policy) = required_actions {
            self.record_required_actions_policy(policy);
        }
        if !touched.is_empty() {
            self.replace_players_dirty(candidate, &touched);
        }
        self.record_edit_op(InputEditOp::AssignPad {
            player,
            pad: target_pad,
            policy: required_actions
                .filter(|actions| !actions.is_empty())
                .map(|actions| actions.to_vec()),
            swapped_with: swapped,
        });
        Ok(swapped)
    }

    /// Transactionally rebind `(player, action)` to `new_source`:
    /// - Rejects reserved actions (`GameAction::Menu`) and reserved sources (`Escape`, `Start`).
    /// - Scans **all** conflicting bindings matching `new_source.physical_control()`
    ///   (across all local players for keyboard/mouse, or the player's pad scope for pad sources).
    /// - Swaps the replaced same-class binding onto the first conflicting action when valid,
    ///   rejecting any unswappable steal that would leave an action with zero bindings of that class.
    /// - Commits atomically: on `Err` or a genuine no-op, zero bindings are mutated or dirtied.
    pub fn rebind_with_swap(
        &mut self,
        player: PlayerId,
        action: GameAction,
        new_source: PlayerSource,
    ) -> Result<RebindOutcome, RebindError> {
        self.drain_direct_edits();
        let mut candidate = self.players_slice().to_vec();
        let RebindCommit {
            outcome,
            swapped_in,
            touched,
            already_bound,
        } = rebind_in_vec(&mut candidate, player, action, new_source)?;
        let keep_alternates = if already_bound {
            let class = new_source.source_class();
            let same_class: Vec<PlayerSource> = candidate[player.index()]
                .bindings(action)
                .iter()
                .copied()
                .filter(|source| source.source_class() == class)
                .collect();
            if same_class.len() > 1 { same_class } else { Vec::new() }
        } else {
            Vec::new()
        };
        if !touched.is_empty() {
            self.replace_players_dirty(candidate, &touched);
        }
        self.record_edit_op(InputEditOp::Rebind {
            player,
            action,
            source: new_source,
            keep_alternates,
            swapped_in,
        });
        Ok(outcome)
    }

    /// Atomically assign `pad_id` (resolving ownership conflicts on both affected pads
    /// and rejecting any transfer that would strand a bound gameplay action) and rebind
    /// `(player, action)` to `new_source` in a single transaction: on any error, neither
    /// pad assignments nor bindings are mutated.
    pub fn assign_pad_and_rebind(
        &mut self,
        player: PlayerId,
        pad_id: u32,
        action: GameAction,
        new_source: PlayerSource,
    ) -> Result<RebindOutcome, RebindError> {
        self.assign_pad_and_rebind_internal(player, pad_id, action, new_source, None)
    }

    /// Like [`Self::assign_pad_and_rebind`], validating cleared pads against the
    /// game's explicit `required_actions` policy.
    pub fn assign_pad_and_rebind_for_actions(
        &mut self,
        player: PlayerId,
        pad_id: u32,
        action: GameAction,
        new_source: PlayerSource,
        required_actions: &[GameAction],
    ) -> Result<RebindOutcome, RebindError> {
        self.assign_pad_and_rebind_internal(
            player,
            pad_id,
            action,
            new_source,
            Some(required_actions),
        )
    }

    fn assign_pad_and_rebind_internal(
        &mut self,
        player: PlayerId,
        pad_id: u32,
        action: GameAction,
        new_source: PlayerSource,
        required_actions: Option<&[GameAction]>,
    ) -> Result<RebindOutcome, RebindError> {
        let index = player.index();
        if index >= self.players_slice().len() {
            return Err(RebindError::UnknownPlayer);
        }
        self.drain_direct_edits();
        let mut candidate = self.players_slice().to_vec();
        let (pad_swapped_with, mut touched) =
            assign_pad_swap_validated(&mut candidate, index, Some(pad_id), required_actions)?;
        let RebindCommit {
            mut outcome,
            swapped_in,
            touched: rebind_touched,
            already_bound,
        } = rebind_in_vec(&mut candidate, player, action, new_source)?;
        let keep_alternates = if already_bound {
            let class = new_source.source_class();
            let same_class: Vec<PlayerSource> = candidate[index]
                .bindings(action)
                .iter()
                .copied()
                .filter(|source| source.source_class() == class)
                .collect();
            if same_class.len() > 1 { same_class } else { Vec::new() }
        } else {
            Vec::new()
        };
        outcome.pad_swapped_with = pad_swapped_with;
        for idx in rebind_touched {
            if !touched.contains(&idx) {
                touched.push(idx);
            }
        }
        if let Some(policy) = required_actions {
            self.record_required_actions_policy(policy);
        }
        if !touched.is_empty() {
            self.replace_players_dirty(candidate, &touched);
        }
        self.record_edit_op(InputEditOp::AssignPadAndRebind {
            player,
            pad_id,
            action,
            source: new_source,
            policy: required_actions
                .filter(|actions| !actions.is_empty())
                .map(|actions| actions.to_vec()),
            keep_alternates,
            swapped_with: pad_swapped_with,
            swapped_in,
        });
        Ok(outcome)
    }

    /// Atomically reset every configured player slot (`0..player_count()`) to defaults,
    /// keeping untouched materialized slots beyond `persisted_player_count().max(2)`
    /// clean and unpersisted.
    pub fn reset_all_to_defaults(&mut self) {
        self.reset_all_to(&[]);
    }

    /// Like [`Self::reset_all_to_defaults`], with a game's own defaults for the first players and
    /// the engine's for any after them.
    pub fn reset_all_to(&mut self, game_defaults: &[PlayerBindings]) {
        self.drain_direct_edits();
        let game_defaults: Vec<SlotDefaults> = game_defaults
            .iter()
            .map(|slot| {
                let bindings = slot.all_bindings().map(|(action, sources)| (action, sources.to_vec()));
                (slot.pad(), bindings.collect())
            })
            .collect();
        let count = self.players_slice().len().max(2).max(game_defaults.len());
        let persisted = self.persisted_player_count().max(2).max(game_defaults.len()).min(count);
        let mut reset_players = reset_templates(count, &game_defaults);
        for template in reset_players.iter_mut().skip(persisted) {
            template.mark_clean_local_template();
        }
        let touched: Vec<usize> = (0..persisted).collect();
        self.replace_players_dirty(reset_players, &touched);
        self.record_edit_op(InputEditOp::ResetAll { persisted_count: persisted, game_defaults });
    }

    /// Transactionally reset a single player to its default bindings and pad:
    /// swaps pad ownership if another player holds this player's default pad,
    /// clears conflicting shared keyboard/mouse bindings from other players only
    /// when doing so will not strand any action, and rolls back completely on conflict.
    pub fn reset_player_to_defaults(
        &mut self,
        player: PlayerId,
    ) -> Result<ResetOutcome, ResetConflict> {
        self.reset_player_internal(player, None, None)
    }

    /// Like [`Self::reset_player_to_defaults`], validating cleared pads against
    /// the game's explicit `required_actions` policy.
    pub fn reset_player_to_defaults_for_actions(
        &mut self,
        player: PlayerId,
        required_actions: &[GameAction],
    ) -> Result<ResetOutcome, ResetConflict> {
        self.reset_player_internal(player, None, Some(required_actions))
    }

    /// Like [`Self::reset_player_to_defaults_for_actions`], to a game's own defaults for that
    /// player rather than the engine's.
    pub fn reset_player_to(
        &mut self,
        player: PlayerId,
        defaults: PlayerBindings,
        required_actions: &[GameAction],
    ) -> Result<ResetOutcome, ResetConflict> {
        self.reset_player_internal(player, Some(defaults), Some(required_actions))
    }

    fn reset_player_internal(
        &mut self,
        player: PlayerId,
        game_defaults: Option<PlayerBindings>,
        required_actions: Option<&[GameAction]>,
    ) -> Result<ResetOutcome, ResetConflict> {
        let index = player.index();
        if index >= self.players_slice().len() {
            return Ok(ResetOutcome::default());
        }
        self.drain_direct_edits();
        let mut candidate = self.players_slice().to_vec();
        let is_the_games = game_defaults.is_some();
        let template = game_defaults.unwrap_or_else(|| default_player_template(index));
        let desired_pad = template.pad();
        let (pad_swapped_with, pad_touched) =
            assign_pad_swap_validated(&mut candidate, index, desired_pad, required_actions)
                .map_err(|error| match error {
                    RebindError::WouldStrand { player: blocked_by, action } => {
                        ResetConflict { blocked_by, action }
                    }
                    _ => ResetConflict {
                        blocked_by: player,
                        action: GameAction::Action1,
                    },
                })?;
        let mut touched = pad_touched;
        if !touched.contains(&index) {
            touched.push(index);
        }

        // Validate and strip shared keyboard/mouse conflicts on all other players.
        let shared_defaults: Vec<(GameAction, PlayerSource)> = template
            .all_bindings()
            .flat_map(|(action, sources)| {
                sources
                    .iter()
                    .copied()
                    .filter(|source| !source.is_pad_source() && !is_reserved_source(*source))
                    .map(move |source| (action, source))
            })
            .collect();

        for (_, default_source) in &shared_defaults {
            let physical = default_source.physical_control();
            let class = default_source.source_class();
            for (other_index, other_bindings) in candidate.iter_mut().enumerate() {
                if other_index == index {
                    continue;
                }
                let conflicting: Vec<(GameAction, PlayerSource)> = other_bindings
                    .all_bindings()
                    .flat_map(|(other_action, sources)| {
                        sources
                            .iter()
                            .copied()
                            .filter(|source| source.physical_control() == physical)
                            .map(move |source| (other_action, source))
                    })
                    .collect();
                for (other_action, source_to_remove) in conflicting {
                    if is_reserved_action(other_action) {
                        return Err(ResetConflict {
                            blocked_by: PlayerId(other_index as u8),
                            action: other_action,
                        });
                    }
                    other_bindings.unbind(other_action, &source_to_remove);
                    let remaining_in_class = other_bindings
                        .bindings(other_action)
                        .iter()
                        .filter(|source| source.source_class() == class)
                        .count();
                    if remaining_in_class == 0 {
                        return Err(ResetConflict {
                            blocked_by: PlayerId(other_index as u8),
                            action: other_action,
                        });
                    }
                }
            }
        }

        for (_, default_source) in &shared_defaults {
            let physical = default_source.physical_control();
            for (other_index, _) in candidate.iter().enumerate() {
                if other_index != index
                    && self.players_slice()[other_index]
                        .all_bindings()
                        .any(|(_, sources)| sources.iter().any(|source| source.physical_control() == physical))
                    && !touched.contains(&other_index)
                {
                    touched.push(other_index);
                }
            }
        }
        candidate[index] = template;
        if let Some(policy) = required_actions {
            self.record_required_actions_policy(policy);
        }
        self.replace_players_dirty(candidate, &touched);
        if is_the_games {
            // A reset is replayed from the engine's defaults, so this one records what it left.
            self.record_replacement(player);
        } else {
            self.record_edit_op(InputEditOp::ResetPlayer {
                player,
                policy: required_actions
                    .filter(|actions| !actions.is_empty())
                    .map(|actions| actions.to_vec()),
                swapped_with: pad_swapped_with,
            });
        }
        Ok(ResetOutcome { pad_swapped_with })
    }
}

struct RebindCommit {
    outcome: RebindOutcome,
    swapped_in: Option<(PlayerId, GameAction, PlayerSource)>,
    touched: Vec<usize>,
    already_bound: bool,
}

fn rebind_in_vec(
    players: &mut [PlayerBindings],
    player: PlayerId,
    action: GameAction,
    new_source: PlayerSource,
) -> Result<RebindCommit, RebindError> {
    if is_reserved_action(action) {
        return Err(RebindError::ReservedAction);
    }
    if is_reserved_source(new_source) {
        return Err(RebindError::ReservedSource);
    }
    let target_index = player.index();
    if target_index >= players.len() {
        return Err(RebindError::UnknownPlayer);
    }

    let already_bound = players[target_index].bindings(action).contains(&new_source);
    let new_class = new_source.source_class();
    let new_physical = new_source.physical_control();

    // Identify the existing same-class source on (player, action) eligible to swap back.
    let replaced_same_class = if already_bound {
        None
    } else {
        players[target_index]
            .bindings(action)
            .iter()
            .copied()
            .find(|source| source.source_class() == new_class)
            .or_else(|| {
                (new_class == SourceClass::PadAxis && players[target_index].has_legacy_axis(action))
                    .then(|| legacy_implicit_source(action))
                    .flatten()
            })
    };

    // Collect every conflicting binding (and any active legacy implicit left-stick
    // direction) in the applicable device scope.
    let target_pad = players[target_index].pad();
    let mut conflicts: Vec<(usize, GameAction, PlayerSource)> = Vec::new();
    let mut legacy_conflicts: Vec<(usize, GameAction)> = Vec::new();
    let implicit_owner = legacy_implicit_owner(new_source);
    for (other_index, other_bindings) in players.iter().enumerate() {
        let same_scope = if new_source.is_pad_source() {
            other_index == target_index
                || (target_pad.is_some() && other_bindings.pad() == target_pad)
        } else {
            true
        };
        if !same_scope {
            continue;
        }
        if let Some(implicit_action) = implicit_owner {
            if !(other_index == target_index && implicit_action == action)
                && other_bindings.has_legacy_axis(implicit_action)
            {
                legacy_conflicts.push((other_index, implicit_action));
            }
        }
        let mut actions: Vec<GameAction> = other_bindings.all_bindings().map(|(act, _)| act).collect();
        actions.sort_by_key(|act| format!("{act:?}"));
        for other_action in actions {
            if other_index == target_index && other_action == action {
                continue;
            }
            for &source in other_bindings.bindings(other_action) {
                if source.physical_control() == new_physical {
                    conflicts.push((other_index, other_action, source));
                }
            }
        }
    }

    // Validate reserved targets before mutating candidate state.
    for &(_, other_action, _) in &conflicts {
        if is_reserved_action(other_action) {
            return Err(RebindError::ReservedAction);
        }
    }

    let before_swap = players.to_vec();

    // Remove every conflicting source and attempt to place `replaced_same_class`
    // on the first conflicting action if it is valid and non-reserved.
    let mut swapped_with: Option<(PlayerId, GameAction)> = None;
    let mut swapped_out_source: Option<PlayerSource> = None;
    let mut swap_source = replaced_same_class;
    for &(other_index, other_action, conflicting_source) in &conflicts {
        let removed_class = conflicting_source.source_class();
        players[other_index].unbind(other_action, &conflicting_source);
        if swapped_with.is_none() {
            if let Some(old_source) = swap_source {
                if old_source.source_class() == removed_class {
                    if is_reserved_source(old_source) {
                        return Err(RebindError::ReservedSource);
                    }
                    swap_source = None;
                    players[other_index].bind(other_action, old_source);
                    swapped_with = Some((PlayerId(other_index as u8), other_action));
                    swapped_out_source = Some(old_source);
                }
            }
        }
        let remaining_in_class = players[other_index]
            .bindings(other_action)
            .iter()
            .filter(|source| source.source_class() == removed_class)
            .count();
        if remaining_in_class == 0 {
            return Err(RebindError::WouldStrand {
                player: PlayerId(other_index as u8),
                action: other_action,
            });
        }
    }

    resolve_legacy_conflicts(
        players,
        &legacy_conflicts,
        &mut swap_source,
        &mut swapped_with,
        &mut swapped_out_source,
    )?;

    // When confirming an already-bound source, preserve existing alternates and their
    // priority order while cleaning any distinct physical alias on the target action;
    // otherwise replace existing same-class / same-physical-control bindings.
    let swapped_out_physical = swapped_out_source.map(PlayerSource::physical_control);
    let to_remove: Vec<PlayerSource> = players[target_index]
        .bindings(action)
        .iter()
        .copied()
        .filter(|source| {
            if already_bound {
                *source != new_source && source.physical_control() == new_physical
            } else {
                source.source_class() == new_class
                    || source.physical_control() == new_physical
                    || swapped_out_physical == Some(source.physical_control())
            }
        })
        .collect();
    // Confirming a control that a swap left here makes it the player's own.
    let newly_chosen = players[target_index].clear_swapped_in(action, new_source);
    let target_changed = !already_bound
        || newly_chosen
        || !to_remove.is_empty()
        || (matches!(new_source, PlayerSource::PadAxis(..))
            && players[target_index].has_legacy_axis(action));
    for old_source in to_remove {
        players[target_index].unbind(action, &old_source);
    }
    let mut touched = if target_changed { vec![target_index] } else { Vec::new() };
    for &(other_index, _, _) in &conflicts {
        if !touched.contains(&other_index) {
            touched.push(other_index);
        }
    }
    for &(other_index, _) in &legacy_conflicts {
        if !touched.contains(&other_index) {
            touched.push(other_index);
        }
    }
    if !already_bound {
        players[target_index].bind(action, new_source);
    }
    if matches!(new_source, PlayerSource::PadAxis(..)) {
        players[target_index].clear_legacy_axis(action);
    }

    if let (Some((swap_player, swap_action)), Some(swapped_source)) =
        (swapped_with, swapped_out_source)
    {
        validate_swapped_source_conflicts(players, swap_player, swap_action, swapped_source)?;
        let taken = conflicts
            .iter()
            .find(|&&(index, taken_action, _)| index == swap_player.index() && taken_action == swap_action)
            .map_or(new_source, |&(_, _, source)| source);
        mark_cross_player_swap(&before_swap, players, (player, action), (swap_player, swap_action), taken, swapped_source);
    }

    let swapped_in = swapped_with
        .zip(swapped_out_source)
        .map(|((swap_player, swap_action), swapped_source)| (swap_player, swap_action, swapped_source));
    Ok(RebindCommit {
        outcome: RebindOutcome {
            swapped_with,
            pad_swapped_with: None,
        },
        swapped_in,
        touched,
        already_bound,
    })
}

#[cfg(test)]
mod tests;
