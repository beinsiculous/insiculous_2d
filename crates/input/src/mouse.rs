//! Mouse input handling.

use crate::button_tracker::ButtonTracker;
use winit::event::MouseButton;

/// Represents the position of the mouse
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct MousePosition {
    /// X coordinate
    pub x: f32,
    /// Y coordinate
    pub y: f32,
}

/// Represents the state of the mouse
#[derive(Debug, Default, Clone)]
pub struct MouseState {
    /// Current position of the mouse
    position: MousePosition,
    /// Whether a real position has been recorded yet. Until the first
    /// `update_position`, `position` is the default `(0, 0)`; suppressing the
    /// delta on that first update avoids reporting a spurious startup warp.
    has_position: bool,
    /// Whether the cursor is currently inside the window.
    cursor_inside: bool,
    /// Movement accumulated over the current frame (sum of all move events)
    frame_delta: (f32, f32),
    /// Button press state
    buttons: ButtonTracker<MouseButton>,
    /// Mouse wheel delta accumulated over the current frame, in notches: a
    /// mouse notch is 1.0, a trackpad streams fractions of one.
    wheel_delta: f32,
}

impl MouseState {
    pub(crate) fn held_sources(&self) -> impl Iterator<Item = crate::input_mapping::InputSource> + '_ {
        self.buttons.held().map(crate::input_mapping::InputSource::Mouse)
    }

    /// Create a new mouse state
    pub fn new() -> Self {
        Self::default()
    }

    /// Update the mouse position, accumulating the movement delta for this frame.
    ///
    /// Multiple position updates within one frame (common at high polling rates)
    /// are summed, so `movement_delta()` reflects the full frame movement.
    ///
    /// The very first update after construction only records the position: its
    /// delta against the default `(0, 0)` would be a spurious startup warp.
    pub fn update_position(&mut self, x: f32, y: f32) {
        if self.has_position {
            self.frame_delta.0 += x - self.position.x;
            self.frame_delta.1 += y - self.position.y;
        }
        self.position = MousePosition { x, y };
        self.has_position = true;
        self.cursor_inside = true;
    }

    /// Whether an entry or move has followed the cursor's latest exit. Captured
    /// drag moves can still arrive after that exit, with coordinates outside it.
    pub fn is_inside_window(&self) -> bool {
        self.cursor_inside
    }

    /// Restore cursor presence without requiring a coordinate change.
    pub(crate) fn handle_cursor_entered(&mut self) {
        self.cursor_inside = true;
    }

    /// Mark the cursor as outside without forgetting its last position.
    pub(crate) fn handle_cursor_left(&mut self) {
        self.cursor_inside = false;
    }

    /// Forget the recorded position, so the next update records only, as the
    /// first one does. For a position whose pixels changed meaning under it.
    pub fn forget_position(&mut self) {
        self.has_position = false;
    }

    /// Update the mouse state with a button press event
    pub fn handle_button_press(&mut self, button: MouseButton) {
        self.buttons.press(button);
    }

    /// Update the mouse state with a button release event
    pub fn handle_button_release(&mut self, button: MouseButton) {
        self.buttons.release(button);
    }

    /// Accumulate a mouse wheel scroll delta for this frame, in notches.
    pub fn update_wheel_delta(&mut self, delta: f32) {
        self.wheel_delta += delta;
    }

    /// Get the current mouse position
    pub fn position(&self) -> MousePosition {
        self.position
    }

    /// Get the mouse movement accumulated this frame.
    ///
    /// Returns `(0.0, 0.0)` on frames where the mouse did not move.
    pub fn movement_delta(&self) -> (f32, f32) {
        self.frame_delta
    }

    /// Get the mouse wheel delta accumulated this frame, in notches.
    pub fn wheel_delta(&self) -> f32 {
        self.wheel_delta
    }

    /// Check if a button is currently pressed
    pub fn is_button_pressed(&self, button: MouseButton) -> bool {
        self.buttons.is_pressed(button)
    }

    /// Check if a button was just pressed this frame
    pub fn is_button_just_pressed(&self, button: MouseButton) -> bool {
        self.buttons.is_just_pressed(button)
    }

    /// Check if a button was just released this frame
    pub fn is_button_just_released(&self, button: MouseButton) -> bool {
        self.buttons.is_just_released(button)
    }

    /// Check if a button was held at the end of the previous frame
    pub fn was_button_pressed(&self, button: MouseButton) -> bool {
        self.buttons.was_pressed(button)
    }

    /// Buttons that went down this frame, in the order they did.
    pub fn just_pressed_buttons(&self) -> &[MouseButton] {
        self.buttons.just_pressed_buttons()
    }

    /// True while any mouse button is currently held
    pub fn any_button_pressed(&self) -> bool {
        self.buttons.any_pressed()
    }

    /// True if any mouse button transitioned to pressed this frame
    pub fn any_button_just_pressed(&self) -> bool {
        self.buttons.any_just_pressed()
    }

    /// Copy pointer position, presence and motion while clearing button and wheel state.
    pub fn without_buttons(&self) -> Self {
        Self {
            position: self.position,
            has_position: self.has_position,
            cursor_inside: self.cursor_inside,
            frame_delta: self.frame_delta,
            buttons: ButtonTracker::new(),
            wheel_delta: 0.0,
        }
    }

    /// Clear per-frame state (just pressed/released, movement and wheel deltas)
    pub fn clear_frame_state(&mut self) {
        self.buttons.clear_frame_state();
        self.frame_delta = (0.0, 0.0);
        self.wheel_delta = 0.0;
    }

    /// Drop every held mouse button without emitting `just_released` edges.
    pub fn clear_held(&mut self) {
        self.buttons.clear_held();
    }
}
