//! Prelude module for the input crate.
//!
//! This module re-exports the most commonly used items from the crate
//! for ergonomic imports.

pub use crate::{
    button_tracker::ButtonTracker,
    capture::{AxisNeutralMask, CapturedLocalInput, AXIS_REARM_THRESHOLD},
    gamepad::{AxisDirection, GamepadAxis, GamepadButton, GamepadManager, GamepadState, MenuStickDirection},
    input_mapping::{GameAction, InputMapping, InputSource, AXIS_ACTIVATION_THRESHOLD},
    keyboard::KeyboardState,
    mouse::{MousePosition, MouseState},
    player::{InputSettings, PlayerBindings, PlayerId, PlayerSource, PressOwner, SlotOrigin},
    rebind::{
        default_player_template, is_reserved_action, is_reserved_source, PhysicalControl,
        RebindError, RebindOutcome, ResetConflict, ResetOutcome, SourceClass,
    },
    remote::{
        remote_action_bit, RemotePlayerManager, RemotePlayerState,
        DEFAULT_REMOTE_INPUT_TIMEOUT_SECONDS, MAX_REMOTE_SEATS, REMOTE_ACTION_1, REMOTE_ACTION_2, REMOTE_ACTION_3,
        REMOTE_ACTION_4, REMOTE_ACTION_AIM_HOLD, REMOTE_ACTION_CANCEL, REMOTE_ACTION_CUSTOM, REMOTE_ACTION_KNOWN_MASK, REMOTE_ACTION_MENU,
        REMOTE_ACTION_MOVE_DOWN, REMOTE_ACTION_MOVE_LEFT, REMOTE_ACTION_MOVE_RIGHT,
        REMOTE_ACTION_MOVE_UP, REMOTE_ACTION_SELECT,
    },
    touch::{TouchContact, TouchEvent, TouchPhase, TouchState},
    InputEvent, InputHandler,
};
pub use winit::event::MouseButton;
pub use winit::keyboard::KeyCode;
