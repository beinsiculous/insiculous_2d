//! Per-player device assignment and action binding container ([`PlayerBindings`]).

use crate::input_handler::InputHandler;
use crate::input_mapping::{source_was_pressed, GameAction, InputMapping, InputSource};

use super::edit_log::{next_direct_edit_seq, next_slot_token, DirectBindingEdit, InputEditOp};
use super::{PlayerId, PlayerSource, SwappedIn};

/// Bitmask flags for movement directions using legacy v1 implicit left-stick
/// analog evaluation (`move_x`/`move_y` reads raw left-stick directly for that
/// direction without activating digital action queries or evaluating conflicting
/// `PadAxis` bindings on that direction until edited).
pub const LEGACY_AXIS_LEFT: u8 = 1 << 0;
pub const LEGACY_AXIS_RIGHT: u8 = 1 << 1;
pub const LEGACY_AXIS_DOWN: u8 = 1 << 2;
pub const LEGACY_AXIS_UP: u8 = 1 << 3;
pub const LEGACY_AXIS_ALL: u8 =
    LEGACY_AXIS_LEFT | LEGACY_AXIS_RIGHT | LEGACY_AXIS_DOWN | LEGACY_AXIS_UP;

/// Provenance of a [`PlayerBindings`] slot so recovery knows whether an
/// unedited slot came from disk, an empty remote placeholder, or a local template.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SlotOrigin {
    /// Loaded from defaults/disk (`from_players` / `default_two_player`).
    #[default]
    Loaded,
    /// Auto-created empty placeholder by [`super::InputSettings::ensure_players`].
    EmptyRemote,
    /// Auto-seeded default template by [`super::InputSettings::ensure_local_players`].
    LocalTemplate,
}

/// One player's device assignment and action bindings.
#[derive(Debug, Clone, Default)]
pub struct PlayerBindings {
    /// The gamepad id this player's pad sources resolve against.
    /// `None` makes every `PadButton`/`PadAxis` binding inert.
    pub(super) pad: Option<u32>,
    /// Action → bound sources
    pub(super) mapping: InputMapping<GameAction, PlayerSource>,
    /// Which bindings arrived by a swap with another player.
    pub(super) swapped_in: Vec<SwappedIn>,
    /// True when a mutation actually changed state since the last
    /// [`super::InputSettings::take_dirty`] — drives the engine's save-on-change.
    pub(super) dirty: bool,
    /// Origin of this slot (loaded vs auto-materialized).
    pub(super) origin: SlotOrigin,
    /// True once any pad or binding mutation happened on this slot in this session.
    pub(super) customized: bool,
    /// Direct `bind`/`unbind`/`set_pad` mutations stamped with global sequence
    /// numbers so cross-player direct edits preserve exact chronological order.
    pub(super) direct_edits: Vec<(u64, DirectBindingEdit)>,
    /// Monotonic ownership token stamped by `InputSettings` (`None` while
    /// detached/newly constructed, invalidated on slot mutations so restoring a
    /// stale clone or replacing via `*player_mut(p) = custom` is detected).
    pub(super) attached_token: Option<u64>,
    /// Sequence number of the last direct mutation applied to this slot.
    pub(super) edit_seq: u64,
    /// `edit_seq` value at the last time `InputSettings` attached or drained
    /// this slot's direct edits; detects stale clones written back after edits.
    pub(super) base_edit_seq: u64,
    /// Per-direction bitmask preserving legacy v1 implicit left-stick analog
    /// evaluation for `move_x`/`move_y` without injecting digital stick bindings.
    pub(super) legacy_implicit_axes: u8,
}

impl PlayerBindings {
    /// Create empty bindings with no assigned pad
    pub fn new() -> Self {
        Self::default()
    }

    /// Provenance of this player slot.
    #[must_use]
    pub fn slot_origin(&self) -> SlotOrigin {
        self.origin
    }

    /// Whether this slot has been mutated since construction/loading.
    #[must_use]
    pub fn is_customized(&self) -> bool {
        self.customized
    }

    /// Mark a freshly constructed template slot as an untouched materialized slot.
    pub(crate) fn mark_clean_local_template(&mut self) {
        self.origin = SlotOrigin::LocalTemplate;
        self.dirty = false;
        self.customized = false;
        self.direct_edits.clear();
    }

    /// Snapshot this slot as a whole-slot replacement edit op, recording any
    /// non-reserved shared bindings intentionally shared with peers at this point.
    pub(super) fn replace_op(
        &self,
        player: PlayerId,
        all_players: &[PlayerBindings],
    ) -> InputEditOp {
        let bindings: Vec<(GameAction, Vec<PlayerSource>)> = self
            .all_bindings()
            .map(|(action, sources)| (action, sources.to_vec()))
            .collect();
        let mut shared_with_peers: Vec<(PlayerId, GameAction, PlayerSource)> = Vec::new();
        for (action, sources) in &bindings {
            if crate::rebind::is_reserved_action(*action) {
                continue;
            }
            for &source in sources {
                if source.is_pad_source() || crate::rebind::is_reserved_source(source) {
                    continue;
                }
                let physical = source.physical_control();
                for (other_index, other_slot) in all_players.iter().enumerate() {
                    if other_index == player.index() {
                        continue;
                    }
                    for (other_action, other_sources) in other_slot.all_bindings() {
                        if crate::rebind::is_reserved_action(other_action) {
                            continue;
                        }
                        for &other_source in other_sources {
                            if other_source.physical_control() == physical {
                                let entry =
                                    (PlayerId(other_index as u8), other_action, other_source);
                                if !shared_with_peers.contains(&entry) {
                                    shared_with_peers.push(entry);
                                }
                            }
                        }
                    }
                }
            }
        }
        InputEditOp::ReplacePlayer {
            player,
            pad: self.pad,
            bindings,
            legacy_implicit_axes: self.legacy_implicit_axes,
            shared_with_peers,
        }
    }

    /// The gamepad id assigned to this player, if any
    pub fn pad(&self) -> Option<u32> {
        self.pad
    }

    /// Assign (or clear) this player's gamepad
    pub fn set_pad(&mut self, pad: Option<u32>) {
        if self.pad != pad {
            self.pad = pad;
            self.dirty = true;
            self.customized = true;
            if self.attached_token.is_some() {
                let seq = next_direct_edit_seq();
                self.edit_seq = seq;
                self.direct_edits.push((seq, DirectBindingEdit::SetPad(pad)));
            }
        }
    }

    /// Bitmask of movement directions still using legacy v1 implicit left-stick evaluation.
    #[must_use]
    pub fn legacy_implicit_axes(&self) -> u8 {
        self.legacy_implicit_axes
    }

    /// Initialize `legacy_implicit_axes` without dirtying or recording edits
    /// (for deserialization and detached slot construction).
    pub fn init_legacy_implicit_axes(&mut self, mask: u8) {
        self.legacy_implicit_axes = mask & LEGACY_AXIS_ALL;
    }

    /// Set the bitmask of movement directions using legacy v1 implicit left-stick evaluation.
    pub fn set_legacy_implicit_axes(&mut self, mask: u8) {
        let clamped = mask & LEGACY_AXIS_ALL;
        for movement in [
            GameAction::MoveLeft,
            GameAction::MoveRight,
            GameAction::MoveDown,
            GameAction::MoveUp,
        ] {
            self.set_legacy_axis(movement, (clamped & legacy_axis_bit(movement)) != 0);
        }
    }

    /// Whether `action` still uses legacy v1 implicit left-stick evaluation.
    #[must_use]
    pub fn has_legacy_axis(&self, action: GameAction) -> bool {
        (self.legacy_implicit_axes & legacy_axis_bit(action)) != 0
    }

    /// Clear legacy v1 implicit left-stick evaluation for `action`.
    pub fn clear_legacy_axis(&mut self, action: GameAction) {
        self.set_legacy_axis(action, false);
    }

    /// Enable or disable legacy v1 implicit left-stick evaluation for `action`.
    pub fn set_legacy_axis(&mut self, action: GameAction, enabled: bool) {
        let bit = legacy_axis_bit(action);
        if bit == 0 {
            return;
        }
        let next = if enabled {
            self.legacy_implicit_axes | bit
        } else {
            self.legacy_implicit_axes & !bit
        };
        if next != self.legacy_implicit_axes {
            self.legacy_implicit_axes = next;
            self.dirty = true;
            self.customized = true;
            if self.attached_token.is_some() {
                let same_player_shared = if enabled {
                    crate::rebind::legacy_implicit_source(action).map_or_else(Vec::new, |source| {
                        let physical = source.physical_control();
                        self.mapping
                            .iter()
                            .filter(|(other_action, sources)| {
                                *other_action != action
                                    && !crate::rebind::is_reserved_action(*other_action)
                                    && sources.iter().any(|s| s.physical_control() == physical)
                            })
                            .map(|(other_action, _)| other_action)
                            .collect()
                    })
                } else {
                    Vec::new()
                };
                let seq = next_direct_edit_seq();
                self.edit_seq = seq;
                self.direct_edits.push((
                    seq,
                    DirectBindingEdit::SetLegacyAxis {
                        action,
                        enabled,
                        same_player_shared,
                    },
                ));
            }
        }
    }

    /// Reorder existing bindings for `action` to follow `preferred_order`
    /// without altering membership or clearing legacy implicit stick flags.
    pub fn reorder_bindings(&mut self, action: GameAction, preferred_order: &[PlayerSource]) {
        let current = self.mapping.bindings(action).to_vec();
        let mut reordered: Vec<PlayerSource> = preferred_order
            .iter()
            .copied()
            .filter(|source| current.contains(source))
            .collect();
        for source in &current {
            if !reordered.contains(source) {
                reordered.push(*source);
            }
        }
        if reordered != current {
            for source in &current {
                self.mapping.unbind(action, source);
            }
            for &source in &reordered {
                self.mapping.bind(action, source);
            }
            self.dirty = true;
            self.customized = true;
            if self.attached_token.is_some() {
                let seq = next_direct_edit_seq();
                self.edit_seq = seq;
                self.direct_edits.push((
                    seq,
                    DirectBindingEdit::Reorder {
                        action,
                        order: reordered,
                    },
                ));
            }
        }
    }

    /// Bind a source to an action. Binding the same pair twice is a no-op,
    /// except that a control a swap left here becomes the player's own.
    pub fn bind(&mut self, action: GameAction, source: PlayerSource) {
        let newly_chosen = self.clear_swapped_in(action, source);
        if self.mapping.bind(action, source) || newly_chosen {
            if matches!(source, PlayerSource::PadAxis(..)) {
                self.legacy_implicit_axes &= !legacy_axis_bit(action);
            }
            self.dirty = true;
            self.customized = true;
            if self.attached_token.is_some() {
                let physical = source.physical_control();
                let mut same_player_shared: Vec<GameAction> =
                    if crate::rebind::is_reserved_action(action) || crate::rebind::is_reserved_source(source) {
                        Vec::new()
                    } else {
                        self.mapping
                            .iter()
                            .filter(|(other_action, sources)| {
                                *other_action != action
                                    && !crate::rebind::is_reserved_action(*other_action)
                                    && sources.iter().any(|s| s.physical_control() == physical)
                            })
                            .map(|(other_action, _)| other_action)
                            .collect()
                    };
                if !crate::rebind::is_reserved_action(action) {
                    if let Some(implicit_action) = crate::rebind::legacy_implicit_owner(source) {
                        if implicit_action != action
                            && self.has_legacy_axis(implicit_action)
                            && !same_player_shared.contains(&implicit_action)
                        {
                            same_player_shared.push(implicit_action);
                        }
                    }
                }
                let resulting_sources = self.mapping.bindings(action).to_vec();
                let seq = next_direct_edit_seq();
                self.edit_seq = seq;
                self.direct_edits.push((
                    seq,
                    DirectBindingEdit::Bind {
                        action,
                        source,
                        resulting_sources,
                        same_player_shared,
                    },
                ));
            }
        }
    }

    /// Whether `source` drives `action`, a stick that a save from before sticks had bindings
    /// still moves by included.
    pub fn is_driven_by(&self, action: GameAction, source: PlayerSource) -> bool {
        let by_an_old_save =
            self.has_legacy_axis(action) && crate::rebind::legacy_implicit_source(action) == Some(source);
        by_an_old_save || self.bindings(action).contains(&source)
    }

    /// Remove one source from an action's bindings
    pub fn unbind(&mut self, action: GameAction, source: &PlayerSource) {
        if self.mapping.unbind(action, source) {
            self.clear_swapped_in(action, *source);
            if matches!(source, PlayerSource::PadAxis(..)) {
                self.legacy_implicit_axes &= !legacy_axis_bit(action);
            }
            self.dirty = true;
            self.customized = true;
            if self.attached_token.is_some() {
                let remaining_sources = self.mapping.bindings(action).to_vec();
                let retained_legacy_axis = self.has_legacy_axis(action);
                let seq = next_direct_edit_seq();
                self.edit_seq = seq;
                self.direct_edits.push((
                    seq,
                    DirectBindingEdit::Unbind {
                        action,
                        source: *source,
                        remaining_sources,
                        retained_legacy_axis,
                    },
                ));
            }
        }
    }

    /// All sources bound to an action
    pub fn bindings(&self, action: GameAction) -> &[PlayerSource] {
        self.mapping.bindings(action)
    }

    /// All (action, sources) pairs, for persistence and inspection
    pub fn all_bindings(&self) -> impl Iterator<Item = (GameAction, &[PlayerSource])> {
        self.mapping.iter()
    }

    /// Resolve a device-relative source to a concrete [`InputSource`].
    /// Pad sources resolve to `None` when no pad is assigned.
    pub fn resolve(&self, source: PlayerSource) -> Option<InputSource> {
        match source {
            PlayerSource::Keyboard(key) => Some(InputSource::Keyboard(key)),
            PlayerSource::Mouse(button) => Some(InputSource::Mouse(button)),
            PlayerSource::PadButton(..) | PlayerSource::PadAxis(..) => {
                self.pad.map(|id| source.on_pad(id))
            }
        }
    }

    /// Resolved sources for an action, filtered by `keep`
    fn resolved_sources<'a>(
        &'a self,
        action: GameAction,
        keep: impl Fn(&PlayerSource) -> bool + 'a,
    ) -> impl Iterator<Item = InputSource> + 'a {
        self.bindings(action)
            .iter()
            .filter(move |s| keep(s))
            .filter_map(|s| self.resolve(*s))
    }

    pub(super) fn is_active(&self, action: GameAction, input: &InputHandler) -> bool {
        self.resolved_sources(action, |_| true)
            .any(|source| input.is_source_pressed(&source))
    }

    pub(super) fn is_just_pressed(&self, action: GameAction, input: &InputHandler) -> bool {
        self.resolved_sources(action, |_| true)
            .any(|source| input.is_source_just_pressed(&source))
    }

    pub(super) fn was_active(&self, action: GameAction, input: &InputHandler) -> bool {
        self.resolved_sources(action, |_| true)
            .any(|source| source_was_pressed(&source, input))
    }

    pub(super) fn was_active_at_frame_start(&self, action: GameAction, input: &InputHandler) -> bool {
        self.resolved_sources(action, |_| true)
            .any(|source| input.was_source_pressed_at_frame_start(&source))
    }

    pub(super) fn resolved_action_sources(&self, action: GameAction) -> Vec<InputSource> {
        self.resolved_sources(action, |_| true).collect()
    }

    /// Whether any bound local source for `action` was active at `release_serial`,
    /// stayed active through the rest of the frame, and is still held now.
    pub(super) fn is_held_across_serial(
        &self,
        action: GameAction,
        release_serial: u32,
        input: &InputHandler,
    ) -> bool {
        self.resolved_sources(action, |_| true).any(|source| {
            if !input.is_source_pressed(&source) {
                return false;
            }
            let mut active_at_release = input.was_source_pressed_at_frame_start(&source);
            let mut released_after = false;
            for &(serial, ref transition_source, next_active) in input.local_transitions() {
                if *transition_source != source {
                    continue;
                }
                if serial <= release_serial {
                    active_at_release = next_active;
                } else if !next_active {
                    released_after = true;
                }
            }
            active_at_release && !released_after
        })
    }

    /// Whether any bound local source for `action` transitioned on strictly after `release_serial`.
    pub(super) fn was_activated_after_serial(
        &self,
        action: GameAction,
        release_serial: u32,
        input: &InputHandler,
    ) -> bool {
        self.resolved_sources(action, |_| true).any(|source| {
            input.local_transitions().iter().any(|&(serial, ref transition_source, next_active)| {
                serial > release_serial && *transition_source == source && next_active
            })
        })
    }

    /// Stamp this slot with a freshly minted attachment token and sync its base sequence.
    pub(super) fn attach_fresh_token(&mut self) -> (u64, u64) {
        let token = next_slot_token();
        self.attached_token = Some(token);
        self.base_edit_seq = self.edit_seq;
        (token, self.edit_seq)
    }

    /// Maximum positive deflection (`0.0..=1.0`) across all `PadAxis` bindings
    /// configured for `action` on this player's assigned pad.
    pub(super) fn bound_axis_magnitude(&self, action: GameAction, input: &InputHandler) -> f32 {
        let Some(pad) = self.pad else {
            return 0.0;
        };
        let Some(gamepad) = input.gamepads().get_gamepad(pad) else {
            return 0.0;
        };
        let mut max_magnitude = 0.0_f32;
        for &source in self.bindings(action) {
            if let PlayerSource::PadAxis(axis, direction) = source {
                let raw = gamepad.axis_value(axis);
                let directed = match direction {
                    crate::gamepad::AxisDirection::Positive => raw.max(0.0),
                    crate::gamepad::AxisDirection::Negative => (-raw).max(0.0),
                };
                max_magnitude = max_magnitude.max(directed);
            }
        }
        max_magnitude
    }

    /// Maximum positive deflection (`0.0..=1.0`) across `PadAxis` bindings for `action`
    /// evaluated as of `target_serial` within the current frame.
    pub(super) fn bound_axis_magnitude_at_serial(
        &self,
        action: GameAction,
        target_serial: u32,
        input: &InputHandler,
    ) -> f32 {
        let Some(pad) = self.pad else {
            return 0.0;
        };
        let mut max_magnitude = 0.0_f32;
        for &source in self.bindings(action) {
            if let PlayerSource::PadAxis(axis, direction) = source {
                let raw = input.gamepads().axis_value_at_serial(pad, axis, target_serial);
                let directed = match direction {
                    crate::gamepad::AxisDirection::Positive => raw.max(0.0),
                    crate::gamepad::AxisDirection::Negative => (-raw).max(0.0),
                };
                max_magnitude = max_magnitude.max(directed);
            }
        }
        max_magnitude
    }

    /// Signed analog movement in `-1.0..=1.0`: each direction uses legacy v1 raw
    /// left-stick evaluation while its bit is set in `legacy_implicit_axes`, and
    /// configured `PadAxis` bindings otherwise.
    pub(super) fn analog_move_axis(
        &self,
        negative: GameAction,
        positive: GameAction,
        legacy_axis: crate::gamepad::GamepadAxis,
        input: &InputHandler,
    ) -> f32 {
        let legacy_raw = self
            .pad
            .and_then(|pad| input.gamepads().get_gamepad(pad))
            .map_or(0.0, |gamepad| gamepad.axis_value(legacy_axis));
        let positive_mag = if (self.legacy_implicit_axes & legacy_axis_bit(positive)) != 0 {
            legacy_raw.max(0.0)
        } else {
            self.bound_axis_magnitude(positive, input)
        };
        let negative_mag = if (self.legacy_implicit_axes & legacy_axis_bit(negative)) != 0 {
            (-legacy_raw).max(0.0)
        } else {
            self.bound_axis_magnitude(negative, input)
        };
        positive_mag - negative_mag
    }

    /// Like `is_active`, but only over digital (non-axis) sources — used by
    /// the merged movement queries so analog granularity isn't flattened to
    /// ±1 by the axis' own threshold binding.
    pub(super) fn is_active_digital(&self, action: GameAction, input: &InputHandler) -> bool {
        self.resolved_sources(action, |s| !matches!(s, PlayerSource::PadAxis(..)))
            .any(|source| input.is_source_pressed(&source))
    }

    /// Whether any non-axis local source bound to `action` was active at or before `target_serial`.
    pub(super) fn is_active_digital_at_serial(
        &self,
        action: GameAction,
        target_serial: u32,
        input: &InputHandler,
    ) -> bool {
        self.resolved_sources(action, |source| !matches!(source, PlayerSource::PadAxis(..)))
            .any(|source| input.is_source_active_at_serial(&source, target_serial))
    }
}

fn legacy_axis_bit(action: GameAction) -> u8 {
    match action {
        GameAction::MoveLeft => LEGACY_AXIS_LEFT,
        GameAction::MoveRight => LEGACY_AXIS_RIGHT,
        GameAction::MoveDown => LEGACY_AXIS_DOWN,
        GameAction::MoveUp => LEGACY_AXIS_UP,
        _ => 0,
    }
}
