//! Keyboard input handling.

use crate::button_tracker::ButtonTracker;
use winit::keyboard::{KeyCode, NativeKeyCode, PhysicalKey};

/// Android's Back, `AKEYCODE_BACK`, which winit has no key code for.
const ANDROID_BACK: u32 = 4;

/// Represents the state of a keyboard
#[derive(Debug, Default, Clone)]
pub struct KeyboardState {
    keys: ButtonTracker<KeyCode>,
}

impl KeyboardState {
    pub(crate) fn held_sources(&self) -> impl Iterator<Item = crate::input_mapping::InputSource> + '_ {
        self.keys.held().map(crate::input_mapping::InputSource::Keyboard)
    }

    /// Create a new keyboard state
    pub fn new() -> Self {
        Self::default()
    }

    /// Update the keyboard state with a key press event
    pub fn handle_key_press(&mut self, key: KeyCode) {
        self.keys.press(key);
    }

    /// Update the keyboard state with a key release event
    pub fn handle_key_release(&mut self, key: KeyCode) {
        self.keys.release(key);
    }

    /// Check if a key is currently pressed
    pub fn is_key_pressed(&self, key: KeyCode) -> bool {
        self.keys.is_pressed(key)
    }

    /// Check if a key was just pressed this frame
    pub fn is_key_just_pressed(&self, key: KeyCode) -> bool {
        self.keys.is_just_pressed(key)
    }

    /// Check if a key was just released this frame
    pub fn is_key_just_released(&self, key: KeyCode) -> bool {
        self.keys.is_just_released(key)
    }

    /// Check if a key was held at the end of the previous frame
    pub fn was_key_pressed(&self, key: KeyCode) -> bool {
        self.keys.was_pressed(key)
    }

    /// Keys that transitioned to pressed this frame, in chronological order
    pub fn just_pressed_keys(&self) -> &[KeyCode] {
        self.keys.just_pressed_buttons()
    }

    /// Clear the just pressed and just released sets for the next frame
    pub fn clear_frame_state(&mut self) {
        self.keys.clear_frame_state();
    }

    /// Drop every held key without emitting `just_released` edges.
    pub fn clear_held(&mut self) {
        self.keys.clear_held();
    }
}

/// Convert a winit physical key to a key code. Android's Back is Escape, so it cancels
/// and pauses wherever Escape does.
pub fn convert_physical_key(key: PhysicalKey) -> Option<KeyCode> {
    match key {
        PhysicalKey::Code(code) => Some(code),
        PhysicalKey::Unidentified(NativeKeyCode::Android(ANDROID_BACK)) => Some(KeyCode::Escape),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The winit boundary: a winit upgrade that changes `PhysicalKey` breaks
    /// here, not silently in every game's key handling.
    #[test]
    fn test_convert_physical_key_maps_known_codes_and_drops_unidentified_keys() {
        let known = PhysicalKey::Code(KeyCode::KeyA);
        let unknown = PhysicalKey::Unidentified(NativeKeyCode::Unidentified);

        assert_eq!(convert_physical_key(known), Some(KeyCode::KeyA));
        assert_eq!(convert_physical_key(unknown), None);
    }

    #[test]
    fn androids_back_is_escape_and_its_other_unnamed_keys_are_nothing() {
        let android = |code| convert_physical_key(PhysicalKey::Unidentified(NativeKeyCode::Android(code)));
        const HEADSET_HOOK: u32 = 79;
        assert_eq!(android(ANDROID_BACK), Some(KeyCode::Escape));
        assert_eq!(android(HEADSET_HOOK), None);
    }
}
