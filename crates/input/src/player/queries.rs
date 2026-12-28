//! Action and analog input queries evaluated against [`InputHandler`] device state.
//!
//! Child module of `player` so it can read [`InputSettings`]'s private player slots.

use super::{InputSettings, PlayerId};
use crate::gamepad::GamepadAxis;
use crate::input_handler::InputHandler;
use crate::input_mapping::GameAction;

impl InputSettings {
    // ================== Action Queries ==================

    /// Whether a hold was interrupted by losing its device or contact this frame.
    /// A surviving source still owns the action when the combined hold is continuous.
    pub fn hold_interrupted(&self, player: PlayerId, action: GameAction, input: &InputHandler) -> bool {
        let mut lost = input.remote_players().interrupted_actions(player);
        if player == crate::touch::TOUCH_PLAYER {
            lost |= input.touches().interrupted;
        }
        let bits = crate::remote::REMOTE_ACTION_AIM_HOLD | crate::remote::remote_action_bit(action).unwrap_or(0);
        let device_lost = !input.disconnected_sources.is_empty() && self.player(player).is_some_and(|bindings| {
            bindings.resolved_action_sources(action).iter().any(|source| input.disconnected_sources.contains(source))
        });
        (lost & bits != 0 || device_lost)
            && !self.is_combined_hold_continuous(player, action, input)
    }

    /// Check if a player's action is currently active
    pub fn is_active(&self, player: PlayerId, action: GameAction, input: &InputHandler) -> bool {
        let local_active = self
            .player(player)
            .is_some_and(|bindings| bindings.is_active(action, input));
        let remote_active = input.controllers_of(player).any(|state| state.is_action_active(action));
        local_active || remote_active
    }

    /// Check if a player's action was active at the end of the previous frame.
    pub fn was_active(&self, player: PlayerId, action: GameAction, input: &InputHandler) -> bool {
        let local_was_active = self
            .player(player)
            .is_some_and(|bindings| bindings.was_active_at_frame_start(action, input));
        let remote_was_active =
            input.controllers_of(player).any(|state| state.was_action_active(action));
        local_was_active || remote_was_active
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
    /// beside movement: the bound hardware stick once it is past `dead_zone`, else already-filtered
    /// analog aim from touch or remote sticks (without applying `dead_zone` a second time), and
    /// otherwise the keys and buttons. Analog and digital sources never add up.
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
        let remote_stick = input
            .controllers_of(player)
            .fold((0.0_f32, 0.0_f32), |(sum_x, sum_y), state| {
                (sum_x + state.aim_x(), sum_y + state.aim_y())
            });
        if remote_stick.0 != 0.0 || remote_stick.1 != 0.0 {
            return (remote_stick.0.clamp(-1.0, 1.0), remote_stick.1.clamp(-1.0, 1.0));
        }
        direction(&|action| {
            let held = bindings.is_some_and(|own| own.is_active_digital(action, input))
                || input.controllers_of(player).any(|state| state.is_action_active(action));
            if held { 1.0 } else { 0.0 }
        })
    }

    /// Whether `player`'s touch or remote aim stick is currently holding its engagement flag.
    pub fn is_aim_hold_active(&self, player: PlayerId, input: &InputHandler) -> bool {
        input
            .controllers_of(player)
            .any(crate::remote::RemotePlayerState::is_aim_hold_active)
    }

    /// Whether `player`'s touch or remote aim stick was holding its engagement flag last frame.
    pub fn was_aim_hold_active(&self, player: PlayerId, input: &InputHandler) -> bool {
        input
            .controllers_of(player)
            .any(crate::remote::RemotePlayerState::was_aim_hold_active)
    }

    /// Whether `player`'s touch or remote aim stick engaged during this frame.
    pub fn aim_hold_just_activated(&self, player: PlayerId, input: &InputHandler) -> bool {
        input
            .controllers_of(player)
            .any(crate::remote::RemotePlayerState::is_aim_hold_just_activated)
    }

    /// Whether `player`'s touch or remote aim stick released during this frame, even if another
    /// gesture re-engaged before gameplay ran.
    pub fn aim_hold_just_released(&self, player: PlayerId, input: &InputHandler) -> bool {
        input
            .controllers_of(player)
            .any(crate::remote::RemotePlayerState::is_aim_hold_just_released)
    }

    /// Aim newly supplied at release, leaving the last displayed direction intact on a centered lift.
    pub fn fresh_release_aim(
        &self,
        player: PlayerId,
        actions: [GameAction; 4],
        dead_zone: f32,
        input: &InputHandler,
    ) -> Option<(f32, f32)> {
        let (serial, controller) = input.controllers_of(player)
            .filter_map(|state| Some((state.aim_release_serial()?, state)))
            .min_by_key(|(serial, _)| *serial)?;
        let current = self.aim_at_serial(player, serial, actions, dead_zone, input);
        if current != (0.0, 0.0) {
            return Some(current);
        }
        controller.release_deflection()
    }

    /// Final non-zero aim direction captured when `player`'s aim stick released this frame.
    pub fn release_aim(&self, player: PlayerId, input: &InputHandler) -> Option<(f32, f32)> {
        input
            .controllers_of(player)
            .find_map(crate::remote::RemotePlayerState::release_aim)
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
