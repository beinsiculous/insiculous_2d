//! Player-aware input settings: the universal mapping layer games consume.
//!
//! [`InputSettings`] holds one [`PlayerBindings`] per local player. Bindings
//! are **device-relative**: a [`PlayerSource::PadButton`] means "this player's
//! assigned pad", and the concrete gamepad id lives in a single field per
//! player — re-pointing a player at another pad never rewrites bindings.
//!
//! Actions use the fixed engine vocabulary [`GameAction`], which is what makes
//! one persisted settings schema serve every game (see
//! [`crate::InputMapping`] for game-private action enums).
//!
//! ```
//! use input::{AxisDirection, GameAction, GamepadAxis, InputEvent, InputHandler, InputSettings, PlayerId};
//! use winit::keyboard::KeyCode;
//!
//! let settings = InputSettings::default_two_player();
//! let mut input = InputHandler::new();
//!
//! // W drives player 1's MoveUp; player 2 is on arrows / pad 1
//! input.queue_event(InputEvent::KeyPressed(KeyCode::KeyW));
//! input.process_queued_events();
//! assert!(settings.is_active(PlayerId::P1, GameAction::MoveUp, &input));
//! assert!(!settings.is_active(PlayerId::P2, GameAction::MoveUp, &input));
//!
//! // Merged digital+analog movement, -1.0..=1.0 (+y = up)
//! assert_eq!(settings.move_y(PlayerId::P1, &input), 1.0);
//! ```

mod bindings;
mod edit_log;
mod swap_marks;

pub use bindings::{
    PlayerBindings, SlotOrigin, LEGACY_AXIS_ALL, LEGACY_AXIS_DOWN, LEGACY_AXIS_LEFT,
    LEGACY_AXIS_RIGHT, LEGACY_AXIS_UP,
};
pub use edit_log::{SlotDefaults, DirectBindingEdit, InputEditOp};
pub(crate) use swap_marks::mark_cross_player_swap;
pub use swap_marks::SwappedIn;
use edit_log::{collect_pending_direct_ops, direct_edit_to_op, is_redundant_in_log, next_slot_token};

use crate::gamepad::{AxisDirection, GamepadAxis, GamepadButton};
use crate::input_handler::InputHandler;
use crate::input_mapping::{GameAction, InputSource};
use winit::event::MouseButton;
use winit::keyboard::KeyCode;

/// Identifies a player slot (0-based).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct PlayerId(pub u8);

impl PlayerId {
    /// Player 1
    pub const P1: PlayerId = PlayerId(0);
    /// Player 2
    pub const P2: PlayerId = PlayerId(1);

    /// The player's 0-based slot index
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// A device-relative input source in a player's bindings.
///
/// Pad sources name no gamepad id — they resolve against the owning
/// [`PlayerBindings`]' assigned pad at query time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum PlayerSource {
    /// Keyboard key
    Keyboard(KeyCode),
    /// Mouse button
    Mouse(MouseButton),
    /// A button on this player's assigned pad
    PadButton(GamepadButton),
    /// An analog axis on this player's assigned pad, used as a digital input
    PadAxis(GamepadAxis, AxisDirection),
}

impl PlayerSource {
    /// Concrete source on `pad`; keyboard/mouse pass through.
    pub fn on_pad(self, pad: u32) -> InputSource {
        match self {
            PlayerSource::Keyboard(key) => InputSource::Keyboard(key),
            PlayerSource::Mouse(button) => InputSource::Mouse(button),
            PlayerSource::PadButton(button) => InputSource::Gamepad(pad, button),
            PlayerSource::PadAxis(axis, direction) => {
                InputSource::GamepadAxis(pad, axis, direction)
            }
        }
    }
}

/// Per-player input settings: device assignment + bindings for every local
/// player, evaluated against an [`InputHandler`]'s device state.
#[derive(Debug, Clone)]
pub struct InputSettings {
    players: Vec<PlayerBindings>,
    /// Number of leading player slots that should be persisted; auto-materialized
    /// slots beyond this count stay in-memory until customized.
    persisted_player_count: usize,
    /// Optional game-declared required action policy carried into recovery.
    required_actions_policy: Option<Vec<GameAction>>,
    /// Ordered log of committed mutations since the last successful load/save.
    edit_log: Vec<InputEditOp>,
    /// Per-slot `(token, expected_base_edit_seq)` lineage markers used to detect
    /// whole-slot replacement or stale-clone restoration via `player_mut`.
    slot_tokens: Vec<(u64, u64)>,
    /// Pre-edit snapshot captured lazily before the first mutation since construction
    /// or last durable save, so whole-settings replacement (`from_players`) diffs
    /// against its exact pre-history state rather than final post-swap state.
    initial_snapshot: Option<Vec<PlayerBindings>>,
}

impl Default for InputSettings {
    fn default() -> Self {
        Self::default_two_player()
    }
}

impl InputSettings {
    /// Build settings from explicit per-player bindings. The result starts
    /// clean: construction (e.g. loading a settings file) is not a change
    /// worth re-saving.
    pub fn from_players(mut players: Vec<PlayerBindings>) -> Self {
        let persisted_player_count = players.len();
        let mut slot_tokens = Vec::with_capacity(players.len());
        for player in &mut players {
            player.origin = SlotOrigin::Loaded;
            player.customized = false;
            player.direct_edits.clear();
            slot_tokens.push(player.attach_fresh_token());
        }
        let mut settings = Self {
            players,
            persisted_player_count,
            required_actions_policy: None,
            edit_log: Vec::new(),
            slot_tokens,
            initial_snapshot: None,
        };
        settings.clear_dirty();
        settings
    }

    /// Snapshot of player slots prior to the first recorded edit since construction
    /// or last durable save (used during `Unreadable` recovery to detect whole-settings
    /// replacement via `from_players`).
    #[must_use]
    pub fn pre_edit_snapshot(&self) -> &[PlayerBindings] {
        self.initial_snapshot.as_deref().unwrap_or(&self.players)
    }

    fn capture_initial_snapshot_if_needed(&mut self) {
        if self.initial_snapshot.is_none()
            && self.edit_log.is_empty()
            && self.players.iter().enumerate().all(|(index, player)| {
                player.direct_edits.is_empty() && !self.is_slot_replaced(index)
            })
        {
            self.initial_snapshot = Some(self.players.clone());
        }
    }

    fn is_slot_replaced(&self, index: usize) -> bool {
        let Some(player) = self.players.get(index) else {
            return false;
        };
        let Some(&(expected_token, expected_seq)) = self.slot_tokens.get(index) else {
            return true;
        };
        player.attached_token != Some(expected_token) || player.base_edit_seq != expected_seq
    }

    /// Whether any edit or explicit capture/pad claim was recorded since the
    /// last successful load or save (even if it matched fallback defaults).
    #[must_use]
    pub fn has_pending_recovery_intent(&self) -> bool {
        !self.edit_log.is_empty()
            || self.players.iter().enumerate().any(|(index, player)| {
                !player.direct_edits.is_empty() || self.is_slot_replaced(index)
            })
    }

    /// All committed edits recorded since the last successful load or save, in
    /// global causal order (including any direct `PlayerBindings` edits not yet drained).
    #[must_use]
    pub fn collected_edit_ops(&self) -> Vec<InputEditOp> {
        let mut ops = self.edit_log.clone();
        ops.extend(collect_pending_direct_ops(&self.players, &self.slot_tokens));
        ops
    }

    /// Clear recorded recovery edit history after settings have been durably saved.
    pub fn clear_pending_recovery_intent(&mut self) {
        if !self.has_pending_recovery_intent() && self.initial_snapshot.is_none() {
            return;
        }
        self.edit_log.clear();
        self.initial_snapshot = None;
        self.slot_tokens.resize(self.players.len(), (0, 0));
        for (index, player) in self.players.iter_mut().enumerate() {
            player.direct_edits.clear();
            self.slot_tokens[index] = player.attach_fresh_token();
        }
    }

    pub(crate) fn drain_direct_edits(&mut self) {
        self.capture_initial_snapshot_if_needed();
        let mut pending_direct: Vec<(u64, PlayerId, DirectBindingEdit)> = Vec::new();
        let mut replacements: Vec<InputEditOp> = Vec::new();
        for index in 0..self.players.len() {
            let player_id = PlayerId(index as u8);
            if self.is_slot_replaced(index) {
                replacements.push(self.players[index].replace_op(player_id, &self.players));
                let player = &mut self.players[index];
                player.direct_edits.clear();
                player.dirty = true;
                player.customized = true;
                let stamped = player.attach_fresh_token();
                if index < self.slot_tokens.len() { self.slot_tokens[index] = stamped; } else { self.slot_tokens.push(stamped); }
                self.record_persisted_slot(index);
                continue;
            }
            let player = &mut self.players[index];
            for (seq, edit) in player.direct_edits.drain(..) {
                pending_direct.push((seq, player_id, edit));
            }
            player.base_edit_seq = player.edit_seq;
            self.slot_tokens[index].1 = player.edit_seq;
        }
        pending_direct.sort_by_key(|(seq, _, _)| *seq);
        for (_, player_id, edit) in pending_direct {
            let op = direct_edit_to_op(player_id, &edit, &self.players);
            self.record_edit_op(op);
        }
        self.edit_log.extend(replacements);
    }

    pub(crate) fn record_edit_op(&mut self, op: InputEditOp) {
        if is_redundant_in_log(&self.edit_log, &op) {
            return;
        }
        self.edit_log.push(op);
    }

    /// Record what `player` now has, whole.
    pub(crate) fn record_replacement(&mut self, player: PlayerId) {
        let op = self.players[player.index()].replace_op(player, &self.players);
        self.record_edit_op(op);
    }

    /// Active game-declared required action policy (if any) used to validate
    /// pad removals during live edits and `Unreadable` storage recovery.
    #[must_use]
    pub fn required_actions_policy(&self) -> Option<&[GameAction]> {
        self.required_actions_policy.as_deref()
    }

    /// Set (or clear) the game-declared required action policy for pad transfers
    /// and recovery reconciliation.
    pub fn set_required_actions_policy(&mut self, actions: Option<Vec<GameAction>>) {
        self.required_actions_policy = actions.filter(|list| !list.is_empty());
    }

    pub(crate) fn record_required_actions_policy(&mut self, actions: &[GameAction]) {
        if !actions.is_empty() {
            self.required_actions_policy = Some(actions.to_vec());
        }
    }

    /// Number of leading player slots eligible for persistence.
    #[must_use]
    pub fn persisted_player_count(&self) -> usize {
        let highest_dirty = self
            .players
            .iter()
            .enumerate()
            .rev()
            .find(|(index, bindings)| bindings.dirty || self.is_slot_replaced(*index))
            .map_or(0, |(index, _)| index + 1);
        self.persisted_player_count
            .max(highest_dirty)
            .min(self.players.len())
    }

    pub(crate) fn players_slice(&self) -> &[PlayerBindings] {
        &self.players
    }

    pub(crate) fn record_persisted_slot(&mut self, index: usize) {
        self.persisted_player_count = self
            .persisted_player_count
            .max(index + 1)
            .min(self.players.len());
    }

    pub(crate) fn replace_players_dirty(
        &mut self,
        mut players: Vec<PlayerBindings>,
        touched_indices: &[usize],
    ) {
        let mut promoted = self.persisted_player_count;
        for (index, existing) in self.players.iter().enumerate() {
            if let Some(slot) = players.get_mut(index) {
                slot.direct_edits.clear();
                if existing.dirty {
                    promoted = promoted.max(index + 1);
                    slot.dirty = true;
                    slot.customized = true;
                }
            }
        }
        for slot in players.iter_mut().skip(self.players.len()) {
            slot.direct_edits.clear();
        }
        for &index in touched_indices {
            promoted = promoted.max(index + 1);
            if let Some(slot) = players.get_mut(index) {
                slot.dirty = true;
                slot.customized = true;
            }
        }
        let mut next_tokens = Vec::with_capacity(players.len());
        for (index, slot) in players.iter_mut().enumerate() {
            let token = if touched_indices.contains(&index) || index >= self.slot_tokens.len() {
                next_slot_token()
            } else {
                self.slot_tokens[index].0
            };
            slot.attached_token = Some(token);
            slot.base_edit_seq = slot.edit_seq;
            next_tokens.push((token, slot.edit_seq));
        }
        self.players = players;
        self.slot_tokens = next_tokens;
        self.persisted_player_count = promoted.min(self.players.len());
    }

    /// True if any binding mutation happened since the last [`Self::take_dirty`].
    pub fn is_dirty(&self) -> bool {
        self.players.iter().enumerate().any(|(index, player)| player.dirty || self.is_slot_replaced(index))
    }

    /// True if any binding mutation happened since the last call; clears the
    /// flag. The engine polls this each frame to save settings on change.
    pub fn take_dirty(&mut self) -> bool {
        let dirty = self.is_dirty();
        if !dirty && self.players.iter().all(|player| player.direct_edits.is_empty()) {
            return false;
        }
        if let Some((highest_index, _)) = self.players.iter().enumerate().rev()
            .find(|(index, bindings)| bindings.dirty || self.is_slot_replaced(*index))
        {
            self.record_persisted_slot(highest_index);
        }
        self.drain_direct_edits();
        self.clear_dirty();
        dirty
    }

    /// Re-flag the settings as needing a save (used when a save attempt
    /// failed and should be retried).
    pub fn mark_dirty(&mut self) {
        if let Some(player) = self.players.first_mut() {
            player.dirty = true;
        }
    }

    fn clear_dirty(&mut self) {
        for player in &mut self.players {
            player.dirty = false;
        }
    }

    /// The engine's default two-player pairing:
    ///
    /// - **P1** — WASD movement, Space + left mouse = Action1, LeftShift =
    ///   Action2, Escape = Menu, gamepad **0**
    /// - **P2** — arrow-key movement, Enter = Action1, RightShift = Action2,
    ///   Escape = Menu, gamepad **1**
    ///
    /// Both players' pads bind dpad + left stick to movement, A/B/X/Y to
    /// Action1-4, Start to Menu, Select to Select. 2-player works with zero,
    /// one, or two pads connected.
    pub fn default_two_player() -> Self {
        // Defaults are a baseline, not a player change — start clean.
        Self::from_players(vec![
            crate::rebind::default_player_template(0),
            crate::rebind::default_player_template(1),
        ])
    }

    /// Number of configured player slots
    pub fn player_count(&self) -> usize {
        self.players.len()
    }

    /// Ensure at least `count` player slots exist without marking settings dirty.
    ///
    /// Extra slots start with empty local bindings and no assigned gamepad so
    /// multi-player games can accept remote controllers without rewriting the
    /// host's persisted local bindings.
    pub fn ensure_players(&mut self, count: usize) {
        while self.players.len() < count {
            let mut slot = PlayerBindings::new();
            slot.origin = SlotOrigin::EmptyRemote;
            slot.customized = false;
            self.slot_tokens.push(slot.attach_fresh_token());
            self.players.push(slot);
        }
    }

    /// Ensure at least `count` local player slots exist without marking settings
    /// dirty or expanding [`Self::persisted_player_count`].
    ///
    /// Existing untouched [`SlotOrigin::EmptyRemote`] placeholders within
    /// `0..count` are promoted into collision-adjusted local templates while
    /// loaded and customized slots remain untouched. Newly appended slots are
    /// seeded from [`crate::default_player_template`], avoiding duplicating any
    /// gamepad ID or shared keyboard/mouse control already owned by another player.
    pub fn ensure_local_players(&mut self, count: usize) {
        for slot_index in 0..count.min(self.players.len()) {
            if self.players[slot_index].origin == SlotOrigin::EmptyRemote
                && !self.players[slot_index].customized
            {
                let mut template = crate::rebind::collision_adjusted_template(&self.players, slot_index);
                self.slot_tokens[slot_index] = template.attach_fresh_token();
                self.players[slot_index] = template;
            }
        }
        while self.players.len() < count {
            let slot_index = self.players.len();
            let mut template = crate::rebind::collision_adjusted_template(&self.players, slot_index);
            self.slot_tokens.push(template.attach_fresh_token());
            self.players.push(template);
        }
    }

    /// A player's bindings, if the slot exists
    pub fn player(&self, player: PlayerId) -> Option<&PlayerBindings> {
        self.players.get(player.index())
    }

    /// Mutable access to a player's bindings, if the slot exists
    pub fn player_mut(&mut self, player: PlayerId) -> Option<&mut PlayerBindings> {
        self.drain_direct_edits();
        self.players.get_mut(player.index())
    }

    /// Point a player at a different gamepad (or `None` for no pad)
    pub fn assign_pad(&mut self, player: PlayerId, pad: Option<u32>) {
        self.drain_direct_edits();
        let index = player.index();
        let Some(bindings) = self.players.get_mut(index) else { return };
        let prev = bindings.pad();
        bindings.set_pad(pad);
        bindings.direct_edits.clear();
        if prev != pad {
            let stamped = bindings.attach_fresh_token();
            if index < self.slot_tokens.len() {
                self.slot_tokens[index] = stamped;
            }
            self.record_persisted_slot(index);
        }
        self.record_edit_op(InputEditOp::AssignPad {
            player, pad, policy: None, swapped_with: None,
        });
    }

    /// The gamepad id assigned to a player, if any
    pub fn pad_of(&self, player: PlayerId) -> Option<u32> {
        self.player(player).and_then(|b| b.pad())
    }

    // ================== Action Queries ==================

    /// Check if a player's action is currently active
    pub fn is_active(&self, player: PlayerId, action: GameAction, input: &InputHandler) -> bool {
        let local_active = self
            .player(player)
            .is_some_and(|bindings| bindings.is_active(action, input));
        let remote_active = input.controllers_of(player).any(|state| state.is_action_active(action));
        local_active || remote_active
    }

    /// Check if a player's action became active this frame (strict edge:
    /// pressing a second bound source while one is held does not re-trigger)
    pub fn just_activated(
        &self,
        player: PlayerId,
        action: GameAction,
        input: &InputHandler,
    ) -> bool {
        let local_just_pressed = self
            .player(player)
            .is_some_and(|bindings| bindings.is_just_pressed(action, input));
        let local_was_active = self
            .player(player)
            .is_some_and(|bindings| bindings.was_active(action, input));
        let remote_just_activated =
            input.controllers_of(player).any(|state| state.is_action_just_activated(action));
        let remote_was_active = input.controllers_of(player).any(|state| state.was_action_active(action));
        (local_just_pressed || remote_just_activated) && !(local_was_active || remote_was_active)
    }

    /// Check if the action became active this frame for any player
    pub fn just_activated_any(&self, action: GameAction, input: &InputHandler) -> bool {
        let local_slot_count = self.players.len().min(u8::MAX as usize) as u8;
        if (0..local_slot_count)
            .any(|slot_index| self.just_activated(PlayerId(slot_index), action, input))
        {
            return true;
        }
        input
            .remote_players()
            .iter()
            .filter(|(player_id, _)| player_id.index() >= self.players.len())
            .any(|(player_id, _)| self.just_activated(player_id, action, input))
    }

    /// Check if the action became active this frame for any of the first `seats` players, at this
    /// machine or on a phone. Guests in later seats are not heard.
    pub fn just_activated_first(&self, seats: usize, action: GameAction, input: &InputHandler) -> bool {
        (0..seats.min(u8::MAX as usize)).any(|seat| self.just_activated(PlayerId(seat as u8), action, input))
    }

    /// Check if the action became active this frame at this machine: on any player's own bindings
    /// or its on-screen controls. No guest's phone counts, and neither does a key the player has
    /// moved the action away from.
    pub fn just_activated_locally(&self, action: GameAction, input: &InputHandler) -> bool {
        input.on_screen_controls().is_action_just_activated(action)
            || self.players.iter().any(|bindings| {
                bindings.is_just_pressed(action, input) && !bindings.was_active(action, input)
            })
    }

    // ================== Analog Queries ==================

    /// Horizontal movement in `-1.0..=1.0`: digital MoveLeft/MoveRight
    /// (keys, dpad) merged with the analog magnitude of any `PadAxis` bindings
    /// configured on `MoveLeft` / `MoveRight`, clamped.
    pub fn move_x(&self, player: PlayerId, input: &InputHandler) -> f32 {
        self.merged_move(
            player,
            GameAction::MoveLeft,
            GameAction::MoveRight,
            GamepadAxis::LeftStickX,
            input,
        )
    }

    /// Vertical movement in `-1.0..=1.0` with **+1.0 = up**: digital
    /// MoveDown/MoveUp merged with the analog magnitude of any `PadAxis`
    /// bindings configured on `MoveDown` / `MoveUp`, clamped.
    pub fn move_y(&self, player: PlayerId, input: &InputHandler) -> f32 {
        self.merged_move(
            player,
            GameAction::MoveDown,
            GameAction::MoveUp,
            GamepadAxis::LeftStickY,
            input,
        )
    }

    /// The direction a game's own four actions (left, right, down, up) hold, as a second stick
    /// beside movement: the bound stick once it is past `dead_zone`, and otherwise the keys and
    /// buttons. The two never add up, so a drifting stick cannot turn what a key aims. A
    /// Party Room phone's buttons count as keys.
    pub fn aim(&self, player: PlayerId, actions: [GameAction; 4], dead_zone: f32, input: &InputHandler) -> (f32, f32) {
        let direction = |amount: &dyn Fn(GameAction) -> f32| {
            let [left, right, down, up] = actions.map(amount);
            (right - left, up - down)
        };
        let bindings = self.player(player);
        let stick = direction(&|action| bindings.map_or(0.0, |own| own.bound_axis_magnitude(action, input)));
        if stick.0.hypot(stick.1) > dead_zone {
            return stick;
        }
        direction(&|action| {
            let held = bindings.is_some_and(|own| own.is_active_digital(action, input))
                || input.controllers_of(player).any(|state| state.is_action_active(action));
            if held { 1.0 } else { 0.0 }
        })
    }

    /// Digital direction (−1/0/+1 from non-axis sources) plus the analog
    /// magnitude resolved from configured `PadAxis` bindings, clamped to `-1.0..=1.0`.
    /// Axis-threshold bindings are excluded from the digital half so a half-deflected
    /// stick reads as 0.5, not 1.5.
    fn merged_move(
        &self,
        player: PlayerId,
        negative: GameAction,
        positive: GameAction,
        remote_axis: GamepadAxis,
        input: &InputHandler,
    ) -> f32 {
        let (local_digital, local_analog) = self.player(player).map_or((0.0, 0.0), |bindings| {
            let digital = (bindings.is_active_digital(positive, input) as i8
                - bindings.is_active_digital(negative, input) as i8) as f32;
            let analog = bindings.analog_move_axis(negative, positive, remote_axis, input);
            (digital, analog)
        });
        let remote_combined: f32 = input
            .controllers_of(player)
            .map(|state| match remote_axis {
                GamepadAxis::LeftStickX => state.movement().0,
                GamepadAxis::LeftStickY => state.movement().1,
                _ => state.digital_direction(negative, positive),
            })
            .sum();
        (local_digital + local_analog + remote_combined).clamp(-1.0, 1.0)
    }
}

#[cfg(test)]
#[path = "player_tests.rs"]
mod tests;
