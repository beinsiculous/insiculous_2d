//! Gamepad input handling.
//!
//! Tracks gamepad state (buttons, axes) driven by incoming events from the
//! hardware backend (`engine_core::gamepad_backend`). Gamepads are
//! auto-registered when their first event is processed.

use crate::button_tracker::ButtonTracker;
use crate::input_mapping::AXIS_ACTIVATION_THRESHOLD;
use std::collections::HashMap;

/// Represents a gamepad button
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum GamepadButton {
    A,
    B,
    X,
    Y,
    LeftBumper,
    RightBumper,
    LeftTrigger,
    RightTrigger,
    LeftStick,
    RightStick,
    Start,
    Select,
    DPadUp,
    DPadDown,
    DPadLeft,
    DPadRight,
}

impl GamepadButton {
    pub(crate) const ALL: [Self; 16] = [
        Self::A, Self::B, Self::X, Self::Y,
        Self::LeftBumper, Self::RightBumper, Self::LeftTrigger, Self::RightTrigger,
        Self::LeftStick, Self::RightStick, Self::Start, Self::Select,
        Self::DPadUp, Self::DPadDown, Self::DPadLeft, Self::DPadRight,
    ];
}

/// Represents a gamepad axis.
///
/// Stick Y axes follow the gilrs convention: **positive = up**.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum GamepadAxis {
    LeftStickX,
    /// Positive = up
    LeftStickY,
    RightStickX,
    /// Positive = up
    RightStickY,
    LeftTrigger,
    RightTrigger,
}

impl GamepadAxis {
    pub(crate) const ALL: [Self; 6] = [
        Self::LeftStickX,
        Self::LeftStickY,
        Self::RightStickX,
        Self::RightStickY,
        Self::LeftTrigger,
        Self::RightTrigger,
    ];
}

/// Which half of an axis' range counts as "pressed" when an analog axis is
/// used like a digital button (e.g. stick-left bound to a MoveLeft action).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum AxisDirection {
    /// Axis value at or above `+threshold` (stick right / stick up / trigger pulled)
    Positive,
    /// Axis value at or below `-threshold` (stick left / stick down)
    Negative,
}

/// Whether `value` is past `threshold` in the given direction.
fn axis_past_threshold(value: f32, direction: AxisDirection, threshold: f32) -> bool {
    match direction {
        AxisDirection::Positive => value >= threshold,
        AxisDirection::Negative => value <= -threshold,
    }
}

/// Discrete cardinal direction selected by a stick driving menus with
/// release and cone hysteresis so diagonal jitter cannot repeat edges.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum MenuStickDirection {
    #[default]
    Neutral,
    Up,
    Down,
    Left,
    Right,
}

impl MenuStickDirection {
    pub(crate) fn bit(self) -> u8 {
        match self {
            Self::Neutral => 0,
            Self::Up => 1 << 0,
            Self::Down => 1 << 1,
            Self::Left => 1 << 2,
            Self::Right => 1 << 3,
        }
    }
}

/// Below this magnitude a latched cardinal menu direction releases back to neutral,
/// separating release from `AXIS_ACTIVATION_THRESHOLD` (0.50).
const MENU_RELEASE_THRESHOLD: f32 = 0.35;
/// Extra axis margin required before a latched diagonal stick switches to the
/// orthogonal axis while its current axis remains above `MENU_RELEASE_THRESHOLD`.
const MENU_CONE_HYSTERESIS: f32 = 0.15;

/// Advance a 5-state Schmitt-trigger menu direction from `(x, y)` (`+y` = up).
/// Ties from neutral break vertical so diagonal pushes scroll menus predictably.
/// DRY twin: `insiculous_web/src/lib/party-room/guest-session.js::stepMenuDirection`.
pub(crate) fn step_menu_direction(
    current: MenuStickDirection,
    x: f32,
    y: f32,
    is_active: impl Fn(f32) -> bool,
) -> MenuStickDirection {
    let from_neutral = |axis_x: f32, axis_y: f32| -> MenuStickDirection {
        let abs_x = axis_x.abs();
        let abs_y = axis_y.abs();
        if !is_active(abs_x) && !is_active(abs_y) {
            MenuStickDirection::Neutral
        } else if abs_x > abs_y {
            if axis_x >= 0.0 { MenuStickDirection::Right } else { MenuStickDirection::Left }
        } else if axis_y >= 0.0 {
            MenuStickDirection::Up
        } else {
            MenuStickDirection::Down
        }
    };
    let advance_axis = |lead: f32, orthogonal: f32, stay, ortho_pos, ortho_neg| -> MenuStickDirection {
        if is_active((-lead).max(0.0)) {
            from_neutral(x, y)
        } else if is_active(orthogonal.abs())
            && (lead < MENU_RELEASE_THRESHOLD || orthogonal.abs() > lead + MENU_CONE_HYSTERESIS)
        {
            if orthogonal >= 0.0 { ortho_pos } else { ortho_neg }
        } else if lead >= MENU_RELEASE_THRESHOLD {
            stay
        } else {
            MenuStickDirection::Neutral
        }
    };
    match current {
        MenuStickDirection::Neutral => from_neutral(x, y),
        MenuStickDirection::Right => advance_axis(
            x,
            y,
            MenuStickDirection::Right,
            MenuStickDirection::Up,
            MenuStickDirection::Down,
        ),
        MenuStickDirection::Left => advance_axis(
            -x,
            y,
            MenuStickDirection::Left,
            MenuStickDirection::Up,
            MenuStickDirection::Down,
        ),
        MenuStickDirection::Up => advance_axis(
            y,
            x,
            MenuStickDirection::Up,
            MenuStickDirection::Right,
            MenuStickDirection::Left,
        ),
        MenuStickDirection::Down => advance_axis(
            -y,
            x,
            MenuStickDirection::Down,
            MenuStickDirection::Right,
            MenuStickDirection::Left,
        ),
    }
}

/// Represents the state of a single gamepad
#[derive(Debug, Default, Clone)]
pub struct GamepadState {
    /// Button press state
    buttons: ButtonTracker<GamepadButton>,
    /// Combined trigger button+axis state (`LeftTrigger` / `RightTrigger`) so
    /// digital and analog trigger reports deduplicate across frames while
    /// preserving genuine within-frame release-and-repress cycles.
    combined_triggers: ButtonTracker<GamepadButton>,
    /// Current axis values
    axis_values: HashMap<GamepadAxis, f32>,
    /// Axis values as of the end of the previous frame (snapshotted in
    /// [`GamepadState::clear_frame_state`]) — enables axis edge detection.
    prev_axis_values: HashMap<GamepadAxis, f32>,
    /// Chronological axis updates observed this frame as `(serial, axis, value)`.
    axis_transitions: Vec<(u32, GamepadAxis, f32)>,
    /// Left-stick menu direction latched at the end of the previous frame so
    /// split X and Y axis events arriving in one frame evaluate together.
    prev_left_stick_menu_dir: MenuStickDirection,
}

fn trigger_pair_for_button(button: GamepadButton) -> Option<(GamepadButton, GamepadAxis)> {
    match button {
        GamepadButton::LeftTrigger => Some((GamepadButton::LeftTrigger, GamepadAxis::LeftTrigger)),
        GamepadButton::RightTrigger => Some((GamepadButton::RightTrigger, GamepadAxis::RightTrigger)),
        _ => None,
    }
}

fn trigger_pair_for_axis(axis: GamepadAxis) -> Option<(GamepadButton, GamepadAxis)> {
    match axis {
        GamepadAxis::LeftTrigger => Some((GamepadButton::LeftTrigger, GamepadAxis::LeftTrigger)),
        GamepadAxis::RightTrigger => Some((GamepadButton::RightTrigger, GamepadAxis::RightTrigger)),
        _ => None,
    }
}

impl GamepadState {
    /// Create a new gamepad state
    pub fn new() -> Self {
        Self::default()
    }

    fn sync_combined_trigger(&mut self, button: GamepadButton, axis: GamepadAxis) {
        let active = self.buttons.is_pressed(button)
            || self.axis_active(axis, AxisDirection::Positive, AXIS_ACTIVATION_THRESHOLD);
        let was_combined = self.combined_triggers.is_pressed(button);
        if active && !was_combined {
            self.combined_triggers.press(button);
        } else if !active && was_combined {
            self.combined_triggers.release(button);
        }
    }

    /// Update the gamepad state with a button press event
    pub fn handle_button_press(&mut self, button: GamepadButton) {
        self.buttons.press(button);
        if let Some((trigger_button, trigger_axis)) = trigger_pair_for_button(button) {
            self.sync_combined_trigger(trigger_button, trigger_axis);
        }
    }

    /// Update the gamepad state with a button release event
    pub fn handle_button_release(&mut self, button: GamepadButton) {
        self.buttons.release(button);
        if let Some((trigger_button, trigger_axis)) = trigger_pair_for_button(button) {
            self.sync_combined_trigger(trigger_button, trigger_axis);
        }
    }

    /// Update an axis value
    pub fn update_axis(&mut self, axis: GamepadAxis, value: f32) {
        self.axis_values.insert(axis, value);
        if let Some((trigger_button, trigger_axis)) = trigger_pair_for_axis(axis) {
            self.sync_combined_trigger(trigger_button, trigger_axis);
        }
    }

    pub(crate) fn update_axis_at(&mut self, serial: u32, axis: GamepadAxis, value: f32) {
        self.update_axis(axis, value);
        self.axis_transitions.push((serial, axis, value));
    }

    /// Value of `axis` as of `target_serial` within the current frame.
    pub fn axis_value_at_serial(&self, axis: GamepadAxis, target_serial: u32) -> f32 {
        let mut value = self.prev_axis_value(axis);
        for &(serial, transition_axis, next_value) in &self.axis_transitions {
            if serial > target_serial {
                break;
            }
            if transition_axis == axis {
                value = next_value;
            }
        }
        value
    }

    pub(crate) fn axis_transitions(&self) -> impl Iterator<Item = (u32, GamepadAxis)> + '_ {
        self.axis_transitions
            .iter()
            .map(|&(serial, axis, _)| (serial, axis))
    }

    /// Release every currently active source on disconnect while keeping frame-start state
    /// intact so chronological handoff checks can still evaluate earlier events this frame.
    pub(crate) fn disconnect_at(
        &mut self,
        pad_id: u32,
        serial: u32,
    ) -> Vec<crate::input_mapping::InputSource> {
        let mut released = Vec::new();
        for button in GamepadButton::ALL {
            if self.is_source_button_pressed(button) {
                released.push(crate::input_mapping::InputSource::Gamepad(pad_id, button));
            }
        }
        for axis in GamepadAxis::ALL {
            let current = self.axis_value(axis);
            if current != 0.0 {
                self.axis_transitions.push((serial, axis, 0.0));
            }
            for direction in [AxisDirection::Positive, AxisDirection::Negative] {
                if self.axis_active(axis, direction, AXIS_ACTIVATION_THRESHOLD) {
                    released.push(crate::input_mapping::InputSource::GamepadAxis(
                        pad_id, axis, direction,
                    ));
                }
            }
        }
        self.buttons.clear_current_only();
        self.combined_triggers.clear_current_only();
        self.axis_values.clear();
        released
    }

    /// Check if a button is currently pressed (raw digital button state)
    pub fn is_button_pressed(&self, button: GamepadButton) -> bool {
        self.buttons.is_pressed(button)
    }

    /// Check if a button was just pressed this frame (raw digital button state)
    pub fn is_button_just_pressed(&self, button: GamepadButton) -> bool {
        self.buttons.is_just_pressed(button)
    }

    /// Check if a button was just released this frame (raw digital button state)
    pub fn is_button_just_released(&self, button: GamepadButton) -> bool {
        self.buttons.is_just_released(button)
    }

    /// Check if a button was held at the end of the previous frame (raw digital button state)
    pub fn was_button_pressed(&self, button: GamepadButton) -> bool {
        self.buttons.was_pressed(button)
    }

    /// Source-level button query: uses combined button+axis tracking for triggers
    /// and raw button tracking for all other buttons.
    pub(crate) fn is_source_button_pressed(&self, button: GamepadButton) -> bool {
        if trigger_pair_for_button(button).is_some() {
            self.combined_triggers.is_pressed(button)
        } else {
            self.buttons.is_pressed(button)
        }
    }

    pub(crate) fn is_source_button_just_pressed(&self, button: GamepadButton) -> bool {
        if trigger_pair_for_button(button).is_some() {
            self.combined_triggers.is_just_pressed(button)
        } else {
            self.buttons.is_just_pressed(button)
        }
    }

    pub(crate) fn is_source_button_just_released(&self, button: GamepadButton) -> bool {
        if trigger_pair_for_button(button).is_some() {
            self.combined_triggers.is_just_released(button)
        } else {
            self.buttons.is_just_released(button)
        }
    }

    pub(crate) fn was_source_button_pressed(&self, button: GamepadButton) -> bool {
        if trigger_pair_for_button(button).is_some() {
            self.combined_triggers.was_pressed(button)
        } else {
            self.buttons.was_pressed(button)
        }
    }

    /// Buttons that went down this frame, in the order they did.
    pub fn just_pressed_buttons(&self) -> &[GamepadButton] {
        self.buttons.just_pressed_buttons()
    }

    /// Get the value of an axis
    pub fn axis_value(&self, axis: GamepadAxis) -> f32 {
        *self.axis_values.get(&axis).unwrap_or(&0.0)
    }

    /// Get the value an axis had at the end of the previous frame
    pub fn prev_axis_value(&self, axis: GamepadAxis) -> f32 {
        *self.prev_axis_values.get(&axis).unwrap_or(&0.0)
    }

    /// Whether the left stick's Schmitt-trigger menu direction just entered `direction`
    /// this frame, preventing diagonal jitter around 45° or 0.5 from repeating edges.
    pub fn left_stick_menu_just_activated(&self, direction: MenuStickDirection) -> bool {
        let current = step_menu_direction(
            self.prev_left_stick_menu_dir,
            self.axis_value(GamepadAxis::LeftStickX),
            self.axis_value(GamepadAxis::LeftStickY),
            |magnitude| magnitude >= AXIS_ACTIVATION_THRESHOLD,
        );
        current == direction && self.prev_left_stick_menu_dir != direction
    }

    /// Check if an axis is currently past `threshold` in `direction`
    pub fn axis_active(&self, axis: GamepadAxis, direction: AxisDirection, threshold: f32) -> bool {
        axis_past_threshold(self.axis_value(axis), direction, threshold)
    }

    /// Check if an axis was past `threshold` in `direction` at the end of the previous frame
    pub fn axis_was_active(&self, axis: GamepadAxis, direction: AxisDirection, threshold: f32) -> bool {
        axis_past_threshold(self.prev_axis_value(axis), direction, threshold)
    }

    /// Check if an axis crossed `threshold` in `direction` this frame
    /// (active now, was not active at the end of the previous frame)
    pub fn axis_just_activated(
        &self,
        axis: GamepadAxis,
        direction: AxisDirection,
        threshold: f32,
    ) -> bool {
        self.axis_active(axis, direction, threshold)
            && !self.axis_was_active(axis, direction, threshold)
    }

    /// Check if an axis dropped back inside `threshold` in `direction` this
    /// frame (inactive now, was active at the end of the previous frame)
    pub fn axis_just_deactivated(
        &self,
        axis: GamepadAxis,
        direction: AxisDirection,
        threshold: f32,
    ) -> bool {
        !self.axis_active(axis, direction, threshold)
            && self.axis_was_active(axis, direction, threshold)
    }

    /// Clear per-frame state for the next frame: just-pressed/just-released
    /// button sets, and the previous-frame axis snapshot.
    pub fn clear_frame_state(&mut self) {
        let next_dir = step_menu_direction(
            self.prev_left_stick_menu_dir,
            self.axis_value(GamepadAxis::LeftStickX),
            self.axis_value(GamepadAxis::LeftStickY),
            |magnitude| magnitude >= AXIS_ACTIVATION_THRESHOLD,
        );
        self.buttons.clear_frame_state();
        self.combined_triggers.clear_frame_state();
        self.prev_axis_values.clone_from(&self.axis_values);
        self.axis_transitions.clear();
        self.prev_left_stick_menu_dir = next_dir;
    }

    /// Drop every held button and axis value without emitting release edges.
    pub fn clear_held(&mut self) {
        self.buttons.clear_held();
        self.combined_triggers.clear_held();
        self.axis_values.clear();
        self.prev_axis_values.clear();
        self.axis_transitions.clear();
        self.prev_left_stick_menu_dir = MenuStickDirection::Neutral;
    }
}

/// Manages all connected gamepads
#[derive(Debug, Default, Clone)]
pub struct GamepadManager {
    /// States for all connected gamepads
    gamepad_states: HashMap<u32, GamepadState>,
    /// Pads removed this frame, retained solely until `clear_frame_state` so earlier
    /// same-frame holds and axis updates remain visible to chronological queries.
    disconnected_this_frame: HashMap<u32, GamepadState>,
}

impl GamepadManager {
    /// Includes a pad that reconnected before the end of this frame.
    pub fn disconnected(&self, id: u32) -> bool {
        self.disconnected_this_frame.contains_key(&id)
    }

    /// Create a new gamepad manager
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a new gamepad
    pub fn register_gamepad(&mut self, id: u32) {
        self.gamepad_states.insert(id, GamepadState::default());
    }

    /// Unregister a gamepad
    pub fn unregister_gamepad(&mut self, id: u32) {
        let _ = self.unregister_gamepad_at(id, 0);
    }

    pub(crate) fn unregister_gamepad_at(
        &mut self,
        id: u32,
        serial: u32,
    ) -> Vec<crate::input_mapping::InputSource> {
        let Some(mut state) = self.gamepad_states.remove(&id) else {
            return Vec::new();
        };
        let released = state.disconnect_at(id, serial);
        self.disconnected_this_frame.insert(id, state);
        released
    }

    /// Get a reference to a gamepad state
    pub fn get_gamepad(&self, id: u32) -> Option<&GamepadState> {
        self.gamepad_states.get(&id)
    }

    pub(crate) fn get_frame_start_gamepad(&self, id: u32) -> Option<&GamepadState> {
        self.disconnected_this_frame
            .get(&id)
            .or_else(|| self.gamepad_states.get(&id))
    }

    pub(crate) fn axis_value_at_serial(
        &self,
        id: u32,
        axis: GamepadAxis,
        target_serial: u32,
    ) -> f32 {
        let mut value = self
            .get_frame_start_gamepad(id)
            .map_or(0.0, |pad| pad.prev_axis_value(axis));
        for state in [self.disconnected_this_frame.get(&id), self.gamepad_states.get(&id)]
            .into_iter()
            .flatten()
        {
            for &(serial, transition_axis, next_value) in &state.axis_transitions {
                if serial > target_serial {
                    break;
                }
                if transition_axis == axis {
                    value = next_value;
                }
            }
        }
        value
    }

    pub(crate) fn axis_transitions(&self, id: u32) -> Vec<(u32, GamepadAxis)> {
        let mut transitions = Vec::new();
        for state in [self.disconnected_this_frame.get(&id), self.gamepad_states.get(&id)]
            .into_iter()
            .flatten()
        {
            transitions.extend(state.axis_transitions());
        }
        transitions
    }

    /// Get a gamepad state, registering it if not yet known.
    ///
    /// Used by event processing so events for a new gamepad are never
    /// silently dropped.
    pub fn get_or_register(&mut self, id: u32) -> &mut GamepadState {
        self.gamepad_states.entry(id).or_default()
    }

    /// Iterate over all connected gamepads as `(id, state)` pairs
    pub fn iter(&self) -> impl Iterator<Item = (u32, &GamepadState)> {
        self.gamepad_states.iter().map(|(id, state)| (*id, state))
    }

    /// Deterministically sorted IDs of all currently connected gamepads.
    #[must_use]
    pub fn connected_ids(&self) -> Vec<u32> {
        let mut ids: Vec<u32> = self.gamepad_states.keys().copied().collect();
        ids.sort_unstable();
        ids
    }

    /// Clear per-frame state on all gamepads
    pub fn clear_frame_state(&mut self) {
        for state in self.gamepad_states.values_mut() {
            state.clear_frame_state();
        }
        self.disconnected_this_frame.clear();
    }

    /// Drop held buttons and active axes on all connected gamepads without
    /// unregistering them or emitting release edges.
    pub fn clear_held(&mut self) {
        for state in self.gamepad_states.values_mut() {
            state.clear_held();
        }
        self.disconnected_this_frame.clear();
    }
}

#[cfg(test)]
#[path = "gamepad_tests.rs"]
mod tests;
