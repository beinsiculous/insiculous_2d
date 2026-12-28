//! Device accessors and convenience polling queries for [`InputHandler`].
//!
//! Child module of `input_handler` so it can read the handler's private device state.

use super::InputHandler;
use crate::gamepad::GamepadManager;
use crate::input_mapping::{InputSource, AXIS_ACTIVATION_THRESHOLD};
use crate::keyboard::KeyboardState;
use crate::mouse::MouseState;
use crate::remote::RemotePlayerManager;

impl InputHandler {
    // ================== Input Source Checks ==================

    /// Check if an input source is currently pressed
    pub fn is_source_pressed(&self, source: &InputSource) -> bool {
        match source {
            InputSource::Keyboard(key) => self.keyboard.is_key_pressed(*key),
            InputSource::Mouse(button) => self.mouse.is_button_pressed(*button),
            InputSource::Gamepad(id, button) => self
                .gamepads
                .get_gamepad(*id)
                .is_some_and(|gamepad| gamepad.is_source_button_pressed(*button)),
            InputSource::GamepadAxis(id, axis, direction) => self
                .gamepads
                .get_gamepad(*id)
                .is_some_and(|gamepad| {
                    gamepad.axis_active(*axis, *direction, AXIS_ACTIVATION_THRESHOLD)
                }),
        }
    }

    /// Check if an input source was just pressed this frame
    pub fn is_source_just_pressed(&self, source: &InputSource) -> bool {
        match source {
            InputSource::Keyboard(key) => self.keyboard.is_key_just_pressed(*key),
            InputSource::Mouse(button) => self.mouse.is_button_just_pressed(*button),
            InputSource::Gamepad(id, button) => self
                .gamepads
                .get_gamepad(*id)
                .is_some_and(|gamepad| gamepad.is_source_button_just_pressed(*button)),
            InputSource::GamepadAxis(id, axis, direction) => self
                .gamepads
                .get_gamepad(*id)
                .is_some_and(|gamepad| {
                    gamepad.axis_just_activated(*axis, *direction, AXIS_ACTIVATION_THRESHOLD)
                }),
        }
    }

    /// Check if an input source was just released this frame
    pub fn is_source_just_released(&self, source: &InputSource) -> bool {
        match source {
            InputSource::Keyboard(key) => self.keyboard.is_key_just_released(*key),
            InputSource::Mouse(button) => self.mouse.is_button_just_released(*button),
            InputSource::Gamepad(id, button) => self
                .gamepads
                .get_gamepad(*id)
                .is_some_and(|gamepad| gamepad.is_source_button_just_released(*button)),
            InputSource::GamepadAxis(id, axis, direction) => self
                .gamepads
                .get_gamepad(*id)
                .is_some_and(|gamepad| {
                    gamepad.axis_just_deactivated(*axis, *direction, AXIS_ACTIVATION_THRESHOLD)
                }),
        }
    }

    /// Check if an input source was pressed at the end of the previous frame
    pub fn was_source_pressed(&self, source: &InputSource) -> bool {
        match source {
            InputSource::Keyboard(key) => self.keyboard.was_key_pressed(*key),
            InputSource::Mouse(button) => self.mouse.was_button_pressed(*button),
            InputSource::Gamepad(id, button) => self
                .gamepads
                .get_gamepad(*id)
                .is_some_and(|gamepad| gamepad.was_source_button_pressed(*button)),
            InputSource::GamepadAxis(id, axis, direction) => self
                .gamepads
                .get_gamepad(*id)
                .is_some_and(|gamepad| {
                    gamepad.axis_was_active(*axis, *direction, AXIS_ACTIVATION_THRESHOLD)
                }),
        }
    }

    /// Frame-start pressed state for chronological timeline queries, preferring any
    /// pad disconnected earlier in the same frame over a freshly reconnected one.
    pub(crate) fn was_source_pressed_at_frame_start(&self, source: &InputSource) -> bool {
        match source {
            InputSource::Keyboard(key) => self.keyboard.was_key_pressed(*key),
            InputSource::Mouse(button) => self.mouse.was_button_pressed(*button),
            InputSource::Gamepad(id, button) => self
                .gamepads
                .get_frame_start_gamepad(*id)
                .is_some_and(|gamepad| gamepad.was_source_button_pressed(*button)),
            InputSource::GamepadAxis(id, axis, direction) => self
                .gamepads
                .get_frame_start_gamepad(*id)
                .is_some_and(|gamepad| {
                    gamepad.axis_was_active(*axis, *direction, AXIS_ACTIVATION_THRESHOLD)
                }),
        }
    }

    // ================== Device Accessors ==================

    /// Get a reference to the keyboard state
    pub fn keyboard(&self) -> &KeyboardState {
        &self.keyboard
    }

    /// Get a mutable reference to the keyboard state
    pub fn keyboard_mut(&mut self) -> &mut KeyboardState {
        &mut self.keyboard
    }

    /// Get a reference to the mouse state
    pub fn mouse(&self) -> &MouseState {
        &self.mouse
    }

    /// Get a mutable reference to the mouse state
    pub fn mouse_mut(&mut self) -> &mut MouseState {
        &mut self.mouse
    }

    /// Get a reference to the gamepad manager
    pub fn gamepads(&self) -> &GamepadManager {
        &self.gamepads
    }

    /// Get a reference to the remote player controller manager.
    pub fn remote_players(&self) -> &RemotePlayerManager {
        &self.remote_players
    }

    /// Get a mutable reference to the remote player controller manager.
    pub fn remote_players_mut(&mut self) -> &mut RemotePlayerManager {
        &mut self.remote_players
    }

    // ================== Convenience Queries ==================

    /// Check if a specific key is currently pressed
    pub fn is_key_pressed(&self, key: winit::keyboard::KeyCode) -> bool {
        self.keyboard.is_key_pressed(key)
    }

    /// Check if a specific key was just pressed this frame
    pub fn is_key_just_pressed(&self, key: winit::keyboard::KeyCode) -> bool {
        self.keyboard.is_key_just_pressed(key)
    }

    /// Check if a specific key was just released this frame
    pub fn is_key_just_released(&self, key: winit::keyboard::KeyCode) -> bool {
        self.keyboard.is_key_just_released(key)
    }

    /// Check if a mouse button is currently pressed
    pub fn is_mouse_button_pressed(&self, button: winit::event::MouseButton) -> bool {
        self.mouse.is_button_pressed(button)
    }

    /// Check if a mouse button was just pressed this frame
    pub fn is_mouse_button_just_pressed(&self, button: winit::event::MouseButton) -> bool {
        self.mouse.is_button_just_pressed(button)
    }

    /// Get current mouse position
    pub fn mouse_position(&self) -> crate::mouse::MousePosition {
        self.mouse.position()
    }

    /// Get mouse movement delta accumulated this frame
    pub fn mouse_movement_delta(&self) -> (f32, f32) {
        self.mouse.movement_delta()
    }

    /// Get mouse wheel scroll delta accumulated this frame, in notches: a
    /// mouse notch is 1.0; pixel deltas arrive as fractions of one at
    /// `SCROLL_PIXELS_PER_NOTCH` px to the notch.
    pub fn mouse_wheel_delta(&self) -> f32 {
        self.mouse.wheel_delta()
    }
}
