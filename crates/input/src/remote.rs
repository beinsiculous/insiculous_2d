//! Remote player input overlay for browser-hosted party rooms and controllers.
//!
//! Remote players feed [`GameAction`] bitmasks and normalized movement axes into
//! [`InputHandler`](crate::InputHandler) keyed by [`PlayerId`], keeping remote
//! state isolated from local keyboard/mouse bindings and `gilrs` hardware pad
//! identifiers. Disconnecting or going silent past the timeout drops the seat's
//! state so no action remains stuck held.

mod manager;
mod timeline;
pub use manager::{RemotePlayerManager, MAX_REMOTE_SEATS};
pub(crate) use timeline::step_controller_aim;

use crate::gamepad::{step_menu_direction, AxisDirection, MenuStickDirection};
use crate::input_mapping::{GameAction, AXIS_ACTIVATION_THRESHOLD};

/// Bit position for [`GameAction::MoveUp`] in a remote action bitmask.
///
/// Digital-only (dpad or directional button): senders must not set movement bits
/// by thresholding `move_x`/`move_y`, so analog sticks keep full granularity.
pub const REMOTE_ACTION_MOVE_UP: u32 = 1 << 0;
/// Bit position for [`GameAction::MoveDown`] in a remote action bitmask (digital-only).
pub const REMOTE_ACTION_MOVE_DOWN: u32 = 1 << 1;
/// Bit position for [`GameAction::MoveLeft`] in a remote action bitmask (digital-only).
pub const REMOTE_ACTION_MOVE_LEFT: u32 = 1 << 2;
/// Bit position for [`GameAction::MoveRight`] in a remote action bitmask (digital-only).
pub const REMOTE_ACTION_MOVE_RIGHT: u32 = 1 << 3;
/// Bit position for [`GameAction::Action1`] in a remote action bitmask.
pub const REMOTE_ACTION_1: u32 = 1 << 4;
/// Bit position for [`GameAction::Action2`] in a remote action bitmask.
pub const REMOTE_ACTION_2: u32 = 1 << 5;
/// Bit position for [`GameAction::Action3`] in a remote action bitmask.
pub const REMOTE_ACTION_3: u32 = 1 << 6;
/// Bit position for [`GameAction::Action4`] in a remote action bitmask.
pub const REMOTE_ACTION_4: u32 = 1 << 7;
/// Bit position for [`GameAction::Menu`] in a remote action bitmask.
pub const REMOTE_ACTION_MENU: u32 = 1 << 8;
/// Bit position for [`GameAction::Cancel`] in a remote action bitmask.
pub const REMOTE_ACTION_CANCEL: u32 = 1 << 9;
/// Bit position for [`GameAction::Select`] in a remote action bitmask.
pub const REMOTE_ACTION_SELECT: u32 = 1 << 10;

/// Bit positions for a game's own first four actions, [`GameAction::Custom`] 0 to 3. A phone pad
/// draws them as a second set of directions: left, right, down and up, the order
/// [`InputSettings::aim`](crate::InputSettings::aim) takes.
pub const REMOTE_ACTION_CUSTOM: [u32; 4] = [1 << 11, 1 << 12, 1 << 13, 1 << 14];

/// Held while a touch or remote right aim stick is engaged past its dead zone.
/// Separate from [`REMOTE_ACTION_1`] so stick aiming never confirms menus and
/// always releases to throw even when a game offers Toggle jaws.
pub const REMOTE_ACTION_AIM_HOLD: u32 = 1 << 15;

/// Mask of every defined bit in the remote action wire vocabulary.
pub const REMOTE_ACTION_KNOWN_MASK: u32 = (1 << 16) - 1;

/// Default silence window before a remote player's held inputs are auto-released.
pub const DEFAULT_REMOTE_INPUT_TIMEOUT_SECONDS: f32 = 0.5;

/// Map a built-in [`GameAction`] to its wire bit in a remote action bitmask.
///
/// Only a game's own first four [`GameAction::Custom`] actions have a bit; the rest return `None`.
pub fn remote_action_bit(action: GameAction) -> Option<u32> {
    match action {
        GameAction::MoveUp => Some(REMOTE_ACTION_MOVE_UP),
        GameAction::MoveDown => Some(REMOTE_ACTION_MOVE_DOWN),
        GameAction::MoveLeft => Some(REMOTE_ACTION_MOVE_LEFT),
        GameAction::MoveRight => Some(REMOTE_ACTION_MOVE_RIGHT),
        GameAction::Action1 => Some(REMOTE_ACTION_1),
        GameAction::Action2 => Some(REMOTE_ACTION_2),
        GameAction::Action3 => Some(REMOTE_ACTION_3),
        GameAction::Action4 => Some(REMOTE_ACTION_4),
        GameAction::Menu => Some(REMOTE_ACTION_MENU),
        GameAction::Cancel => Some(REMOTE_ACTION_CANCEL),
        GameAction::Select => Some(REMOTE_ACTION_SELECT),
        GameAction::Custom(index) => REMOTE_ACTION_CUSTOM.get(index as usize).copied(),
    }
}

/// Clamp an untrusted analog axis to `-1.0..=1.0`, mapping non-finite values to `0.0`.
fn sanitize_axis(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

/// Per-seat remote controller state tracked across frames.
#[derive(Debug, Clone, PartialEq)]
pub struct RemotePlayerState {
    current_mask: u32,
    previous_mask: u32,
    just_activated_mask: u32,
    just_released_mask: u32,
    move_x: f32,
    move_y: f32,
    menu_direction: MenuStickDirection,
    previous_menu_direction: MenuStickDirection,
    menu_released_this_frame: bool,
    menu_activated_mask: u8,
    previous_move_x: f32,
    previous_move_y: f32,
    move_transitions: Vec<(f32, f32)>,
    held_aim_x: f32,
    held_aim_y: f32,
    frame_aim_x: f32,
    frame_aim_y: f32,
    previous_active_aim: Option<(f32, f32)>,
    previous_aim: Option<(f32, f32)>,
    gesture_aim: Option<(f32, f32)>,
    release_aim: Option<(f32, f32)>,
    release_serial: u32,
    release_action_mask: u32,
    release_bridge_active: bool,
    released_since_aim_release_mask: u32,
    activated_since_aim_release_mask: u32,
    mask_transitions: Vec<(u32, u32, f32, f32)>,
    next_fallback_serial: u32,
    release_captured_this_frame: bool,
    elapsed_since_update_seconds: f32,
    updated_this_frame: bool,
}

impl Default for RemotePlayerState {
    fn default() -> Self {
        Self {
            current_mask: 0,
            previous_mask: 0,
            just_activated_mask: 0,
            just_released_mask: 0,
            move_x: 0.0,
            move_y: 0.0,
            menu_direction: MenuStickDirection::Neutral,
            previous_menu_direction: MenuStickDirection::Neutral,
            menu_released_this_frame: false,
            menu_activated_mask: 0,
            previous_move_x: 0.0,
            previous_move_y: 0.0,
            move_transitions: Vec::new(),
            held_aim_x: 0.0,
            held_aim_y: 0.0,
            frame_aim_x: 0.0,
            frame_aim_y: 0.0,
            previous_active_aim: None,
            previous_aim: None,
            gesture_aim: None,
            release_aim: None,
            release_serial: 0,
            release_action_mask: 0,
            release_bridge_active: false,
            released_since_aim_release_mask: 0,
            activated_since_aim_release_mask: 0,
            mask_transitions: Vec::new(),
            next_fallback_serial: 0,
            release_captured_this_frame: false,
            elapsed_since_update_seconds: 0.0,
            updated_this_frame: false,
        }
    }
}

impl RemotePlayerState {
    /// Apply a fresh state packet from the remote controller.
    ///
    /// Unknown bits are masked out, non-finite axes become zero, and the
    /// staleness timer resets so heartbeats keep the seat alive.
    pub fn apply_update(&mut self, action_mask: u32, move_x: f32, move_y: f32) {
        self.apply_axes_update(action_mask, move_x, move_y, 0.0, 0.0);
    }

    /// Apply a fresh state packet including continuous analog aim axes (`+1.0` = right / up).
    ///
    /// Non-zero aim observed during a frame is latched in `frame_aim_*` so a release packet
    /// arriving before gameplay runs cannot overwrite a fast flick before it is read.
    pub fn apply_axes_update(
        &mut self,
        action_mask: u32,
        move_x: f32,
        move_y: f32,
        aim_x: f32,
        aim_y: f32,
    ) {
        self.next_fallback_serial = self.next_fallback_serial.saturating_add(1);
        let serial = self.next_fallback_serial;
        self.apply_axes_update_at(serial, action_mask, move_x, move_y, aim_x, aim_y);
    }

    pub(crate) fn apply_axes_update_at(
        &mut self,
        serial: u32,
        action_mask: u32,
        move_x: f32,
        move_y: f32,
        aim_x: f32,
        aim_y: f32,
    ) {
        let masked = action_mask & REMOTE_ACTION_KNOWN_MASK;
        let newly_activated = masked & !self.current_mask;
        let newly_released = self.current_mask & !masked;
        if self.release_captured_this_frame {
            self.released_since_aim_release_mask |= newly_released;
            self.activated_since_aim_release_mask |= newly_activated;
        }
        self.just_activated_mask |= newly_activated;
        self.just_released_mask |= newly_released;
        self.current_mask = masked;

        self.move_x = sanitize_axis(move_x);
        self.move_y = sanitize_axis(move_y);
        self.move_transitions.push((self.move_x, self.move_y));

        let next_menu_dir = step_menu_direction(
            self.menu_direction,
            self.move_x,
            self.move_y,
            |magnitude| magnitude > AXIS_ACTIVATION_THRESHOLD,
        );
        if next_menu_dir != self.menu_direction {
            self.menu_direction = next_menu_dir;
            if next_menu_dir == MenuStickDirection::Neutral {
                self.menu_released_this_frame = true;
            } else if next_menu_dir == self.previous_menu_direction
                && !self.menu_released_this_frame
            {
                self.menu_activated_mask = 0;
            } else {
                self.menu_activated_mask = next_menu_dir.bit();
            }
        }

        let next_aim_x = sanitize_axis(aim_x);
        let next_aim_y = sanitize_axis(aim_y);
        self.mask_transitions
            .push((serial, masked, next_aim_x, next_aim_y));
        if (newly_activated & REMOTE_ACTION_AIM_HOLD) != 0 {
            self.gesture_aim = None;
        }
        if next_aim_x != 0.0 || next_aim_y != 0.0 {
            self.frame_aim_x = next_aim_x;
            self.frame_aim_y = next_aim_y;
            if (masked & REMOTE_ACTION_AIM_HOLD) != 0 {
                self.gesture_aim = Some((next_aim_x, next_aim_y));
            }
        } else if (masked & REMOTE_ACTION_AIM_HOLD) != 0 {
            // Centering while still holding clears live aim so held digital aim matches release aim.
            self.frame_aim_x = 0.0;
            self.frame_aim_y = 0.0;
        }
        if (newly_released & REMOTE_ACTION_AIM_HOLD) != 0 {
            let released_direction = if next_aim_x != 0.0 || next_aim_y != 0.0 {
                Some((next_aim_x, next_aim_y))
            } else {
                self.gesture_aim.or_else(|| {
                    (self.frame_aim_x != 0.0 || self.frame_aim_y != 0.0)
                        .then_some((self.frame_aim_x, self.frame_aim_y))
                })
            };
            let unbridged_override = self.release_captured_this_frame
                && self.release_bridge_active
                && (masked & REMOTE_ACTION_1) == 0;
            if !self.release_captured_this_frame || unbridged_override {
                self.release_aim = released_direction;
                self.release_action_mask = masked;
                self.release_serial = serial;
                self.release_captured_this_frame = true;
                self.release_bridge_active = (masked & REMOTE_ACTION_1) != 0;
                if unbridged_override {
                    self.released_since_aim_release_mask = 0;
                    self.activated_since_aim_release_mask = 0;
                }
            }
            self.gesture_aim = None;
            // Clear persistent aim on hold release so a final release vector lives only for this frame.
            self.held_aim_x = 0.0;
            self.held_aim_y = 0.0;
        } else {
            self.held_aim_x = next_aim_x;
            self.held_aim_y = next_aim_y;
        }
        if self.release_bridge_active && (masked & (REMOTE_ACTION_1 | REMOTE_ACTION_AIM_HOLD)) == 0 {
            self.release_bridge_active = false;
        }
        self.elapsed_since_update_seconds = 0.0;
        self.updated_this_frame = true;
    }

    /// Whether `action` is currently held by this remote player.
    pub fn is_action_active(&self, action: GameAction) -> bool {
        remote_action_bit(action).is_some_and(|bit| (self.current_mask & bit) != 0)
    }

    /// Whether `action` transitioned from inactive to active during this frame.
    pub fn is_action_just_activated(&self, action: GameAction) -> bool {
        remote_action_bit(action).is_some_and(|bit| (self.just_activated_mask & bit) != 0)
    }

    /// Whether `action` was held at the end of the previous frame.
    pub fn was_action_active(&self, action: GameAction) -> bool {
        remote_action_bit(action).is_some_and(|bit| (self.previous_mask & bit) != 0)
    }

    /// Whether any defined button action became active, or the move stick entered a
    /// cardinal menu direction, during this frame. Excludes [`REMOTE_ACTION_AIM_HOLD`]
    /// so touching an aim stick never dismisses splash cards.
    pub fn any_just_activated(&self) -> bool {
        (self.just_activated_mask & !REMOTE_ACTION_AIM_HOLD) != 0 || self.menu_activated_mask != 0
    }

    /// Whether the move stick entered `direction` via the Schmitt-trigger menu filter this frame.
    pub fn menu_direction_just_activated(&self, direction: MenuStickDirection) -> bool {
        (self.menu_activated_mask & direction.bit()) != 0
    }

    /// Whether the right aim stick's hold flag is currently active.
    pub fn is_aim_hold_active(&self) -> bool {
        (self.current_mask & REMOTE_ACTION_AIM_HOLD) != 0
    }

    /// Whether the right aim stick's hold flag was active at the end of the previous frame.
    pub fn was_aim_hold_active(&self) -> bool {
        (self.previous_mask & REMOTE_ACTION_AIM_HOLD) != 0
    }

    /// Whether the right aim stick's hold flag transitioned on during this frame.
    pub fn is_aim_hold_just_activated(&self) -> bool {
        (self.just_activated_mask & REMOTE_ACTION_AIM_HOLD) != 0
    }

    /// Whether the right aim stick's hold flag transitioned off during this frame, even if a
    /// fresh gesture re-engaged before gameplay ran.
    pub fn is_aim_hold_just_released(&self) -> bool {
        (self.just_released_mask & REMOTE_ACTION_AIM_HOLD) != 0
    }

    /// Sanitized horizontal analog axis in `-1.0..=1.0`.
    pub fn move_x(&self) -> f32 {
        self.move_x
    }

    /// Sanitized vertical analog axis in `-1.0..=1.0` (`+1.0` = up).
    pub fn move_y(&self) -> f32 {
        self.move_y
    }

    /// Sanitized horizontal analog aim axis latched for this frame (`-1.0..=1.0`).
    pub fn aim_x(&self) -> f32 {
        self.frame_aim_x
    }

    /// Sanitized vertical analog aim axis latched for this frame (`-1.0..=1.0`, `+1.0` = up).
    pub fn aim_y(&self) -> f32 {
        self.frame_aim_y
    }

    /// Final non-zero aim snapshot captured when [`REMOTE_ACTION_AIM_HOLD`] released this frame.
    pub fn release_aim(&self) -> Option<(f32, f32)> {
        self.release_aim
    }

    /// Analog aim when non-zero, otherwise digital direction from `[left, right, down, up]`.
    pub fn aim(&self, actions: [GameAction; 4]) -> (f32, f32) {
        if self.frame_aim_x != 0.0 || self.frame_aim_y != 0.0 {
            return (self.frame_aim_x, self.frame_aim_y);
        }
        (
            self.digital_direction(actions[0], actions[1]),
            self.digital_direction(actions[2], actions[3]),
        )
    }

    /// `+1.0` while only `positive` is held, `-1.0` while only `negative` is, and otherwise zero.
    pub fn digital_direction(&self, negative: GameAction, positive: GameAction) -> f32 {
        (self.is_action_active(positive) as i8 - self.is_action_active(negative) as i8) as f32
    }

    /// Buttons and stick as one direction, right and up positive.
    pub fn movement(&self) -> (f32, f32) {
        // A sender may set a movement bit and the same-sign axis together. The axis wins then, so
        // a half-deflected stick is not flattened to 1.0.
        let merged = |digital: f32, analog: f32| if analog * digital > 0.0 { analog } else { digital + analog };
        (
            merged(self.digital_direction(GameAction::MoveLeft, GameAction::MoveRight), self.move_x),
            merged(self.digital_direction(GameAction::MoveDown, GameAction::MoveUp), self.move_y),
        )
    }

    /// Whether `move_y` crossed `threshold` in `direction` this frame, including single-frame swipes.
    /// Opposite crossings collapse to the last direction reached from the previous frame's value.
    pub fn move_y_just_activated(&self, direction: AxisDirection, threshold: f32) -> bool {
        move_axis_just_activated(
            self.previous_move_y,
            direction,
            threshold,
            self.move_transitions.iter().map(|&(_, move_y)| move_y),
        )
    }

    /// Whether `move_x` crossed `threshold` in `direction` this frame, including single-frame swipes.
    /// Opposite crossings collapse to the last direction reached from the previous frame's value.
    pub fn move_x_just_activated(&self, direction: AxisDirection, threshold: f32) -> bool {
        move_axis_just_activated(
            self.previous_move_x,
            direction,
            threshold,
            self.move_transitions.iter().map(|&(move_x, _)| move_x),
        )
    }

    /// Current sanitized action bitmask.
    pub fn action_mask(&self) -> u32 {
        self.current_mask
    }

    /// Elapsed seconds since the last update packet arrived for this seat.
    pub fn elapsed_since_update_seconds(&self) -> f32 {
        self.elapsed_since_update_seconds
    }

    /// Advance per-frame edge tracking at the end of the frame.
    pub(crate) fn clear_frame_state(&mut self) {
        self.previous_mask = self.current_mask;
        self.just_activated_mask = 0;
        self.just_released_mask = 0;
        self.previous_menu_direction = self.menu_direction;
        self.menu_released_this_frame = false;
        self.menu_activated_mask = 0;
        self.previous_move_x = self.move_x;
        self.previous_move_y = self.move_y;
        self.move_transitions.clear();
        self.frame_aim_x = self.held_aim_x;
        self.frame_aim_y = self.held_aim_y;
        // Preserve held aim while AIM_HOLD or any action button is active so independent stick + button configs keep direction.
        const AIM_RETENTION_MASK: u32 = REMOTE_ACTION_AIM_HOLD
            | REMOTE_ACTION_1
            | REMOTE_ACTION_2
            | REMOTE_ACTION_3
            | REMOTE_ACTION_4;
        let active_hold = (self.current_mask & AIM_RETENTION_MASK) != 0;
        let current_nonzero_aim = (self.held_aim_x != 0.0 || self.held_aim_y != 0.0)
            .then_some((self.held_aim_x, self.held_aim_y));
        self.previous_active_aim = if active_hold {
            current_nonzero_aim
        } else {
            None
        };
        self.previous_aim = if active_hold {
            current_nonzero_aim.or(self.gesture_aim)
        } else {
            None
        };
        if (self.current_mask & REMOTE_ACTION_AIM_HOLD) == 0 {
            self.gesture_aim = None;
        }
        self.release_aim = None;
        self.release_serial = 0;
        self.release_action_mask = 0;
        self.release_bridge_active = false;
        self.released_since_aim_release_mask = 0;
        self.activated_since_aim_release_mask = 0;
        self.mask_transitions.clear();
        self.next_fallback_serial = 0;
        self.release_captured_this_frame = false;
        self.updated_this_frame = false;
    }
}

fn move_axis_just_activated(
    previous: f32,
    direction: AxisDirection,
    threshold: f32,
    samples: impl Iterator<Item = f32>,
) -> bool {
    let mut prior = previous;
    let mut last_crossing = None;
    for value in samples {
        if value > threshold && prior <= threshold {
            last_crossing = Some(AxisDirection::Positive);
        } else if value < -threshold && prior >= -threshold {
            last_crossing = Some(AxisDirection::Negative);
        }
        prior = value;
    }
    last_crossing == Some(direction)
}

#[cfg(test)]
#[path = "remote_timeline_tests.rs"]
mod timeline_tests;
