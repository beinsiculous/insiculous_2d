//! Prelude module for the input crate.
//!
//! This module re-exports the most commonly used items from the crate
//! for ergonomic imports.

pub use crate::{
    button_tracker::ButtonTracker,
    gamepad::{AxisDirection, GamepadAxis, GamepadButton, GamepadManager, GamepadState},
    input_mapping::{GameAction, InputMapping, InputSource, AXIS_ACTIVATION_THRESHOLD},
    keyboard::KeyboardState,
    mouse::{MousePosition, MouseState},
    player::{InputSettings, PlayerBindings, PlayerId, PlayerSource},
    remote::{
        remote_action_bit, RemotePlayerManager, RemotePlayerState,
        DEFAULT_REMOTE_INPUT_TIMEOUT_SECONDS, REMOTE_ACTION_1, REMOTE_ACTION_2, REMOTE_ACTION_3,
        REMOTE_ACTION_4, REMOTE_ACTION_CANCEL, REMOTE_ACTION_KNOWN_MASK, REMOTE_ACTION_MENU,
        REMOTE_ACTION_MOVE_DOWN, REMOTE_ACTION_MOVE_LEFT, REMOTE_ACTION_MOVE_RIGHT,
        REMOTE_ACTION_MOVE_UP, REMOTE_ACTION_SELECT,
    },
    InputEvent, InputHandler,
};
pub use winit::event::MouseButton;
pub use winit::keyboard::KeyCode;
