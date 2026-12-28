//! Chronological cross-device hold, release-order, and aim-snapshot queries for [`InputSettings`].
//!
//! Child module of `player` so it can read [`InputSettings`]'s private player slots.

use super::{InputSettings, PlayerId};
use crate::input_handler::InputHandler;
use crate::input_mapping::GameAction;

impl InputSettings {
    /// Whether any bound source (touch, remote, keyboard, mouse, or gamepad) for `action`
    /// was already active at the exact instant `player`'s aim stick first released this frame
    /// and stayed held through the end of the event batch.
    pub fn is_held_across_aim_release(
        &self,
        player: PlayerId,
        action: GameAction,
        input: &InputHandler,
    ) -> bool {
        let Some(release_serial) = input
            .controllers_of(player)
            .find_map(crate::remote::RemotePlayerState::aim_release_serial)
        else {
            return false;
        };
        let remote_held = input
            .controllers_of(player)
            .any(|state| state.is_action_held_since_aim_release(action));
        let local_held = self
            .player(player)
            .is_some_and(|bindings| bindings.is_held_across_serial(action, release_serial, input));
        remote_held || local_held
    }

    /// Whether any bound source (touch, remote, keyboard, mouse, or gamepad) for `action`
    /// transitioned on strictly after `player`'s aim stick first released this frame.
    pub fn just_activated_after_aim_release(
        &self,
        player: PlayerId,
        action: GameAction,
        input: &InputHandler,
    ) -> bool {
        let Some(release_serial) = input
            .controllers_of(player)
            .find_map(crate::remote::RemotePlayerState::aim_release_serial)
        else {
            return false;
        };
        let remote_pressed = input
            .controllers_of(player)
            .any(|state| state.was_action_activated_after_aim_release(action));
        let local_pressed = self
            .player(player)
            .is_some_and(|bindings| bindings.was_activated_after_serial(action, release_serial, input));
        remote_pressed || local_pressed
    }

    /// Whether the union of `action` (across bound local and remote sources) and
    /// `REMOTE_ACTION_AIM_HOLD` remained active continuously from the previous frame
    /// through every chronological event serial in this frame.
    pub fn is_combined_hold_continuous(
        &self,
        player: PlayerId,
        action: GameAction,
        input: &InputHandler,
    ) -> bool {
        let hold_bits = crate::remote::REMOTE_ACTION_AIM_HOLD
            | crate::remote::remote_action_bit(action).unwrap_or(0);
        let mut local_state: Vec<(crate::input_mapping::InputSource, bool)> = self
            .player(player)
            .map_or_else(Vec::new, |bindings| {
                bindings
                    .resolved_action_sources(action)
                    .into_iter()
                    .map(|source| {
                        let initial = input.was_source_pressed_at_frame_start(&source);
                        (source, initial)
                    })
                    .collect()
            });
        let controller_refs: Vec<&crate::remote::RemotePlayerState> =
            input.controllers_of(player).collect();
        let mut controller_masks: Vec<u32> = controller_refs
            .iter()
            .map(|state| state.previous_mask())
            .collect();
        let any_held = |locals: &[(crate::input_mapping::InputSource, bool)], masks: &[u32]| {
            locals.iter().any(|(_, active)| *active)
                || masks.iter().any(|&mask| (mask & hold_bits) != 0)
        };
        if !any_held(&local_state, &controller_masks) {
            return false;
        }
        enum HoldStep {
            Local(usize, bool),
            Controller(usize, u32),
        }
        let mut steps: Vec<(u32, HoldStep)> = Vec::new();
        for &(serial, ref transition_source, next_active) in input.local_transitions() {
            for (index, (bound_source, _)) in local_state.iter().enumerate() {
                if bound_source == transition_source {
                    steps.push((serial, HoldStep::Local(index, next_active)));
                }
            }
        }
        for (index, state) in controller_refs.iter().enumerate() {
            for &(serial, mask, _, _) in state.transitions() {
                steps.push((serial, HoldStep::Controller(index, mask)));
            }
        }
        steps.sort_by_key(|(serial, _)| *serial);
        let mut cursor = 0;
        while cursor < steps.len() {
            let serial = steps[cursor].0;
            while cursor < steps.len() && steps[cursor].0 == serial {
                match steps[cursor].1 {
                    HoldStep::Local(index, next_active) => local_state[index].1 = next_active,
                    HoldStep::Controller(index, mask) => controller_masks[index] = mask,
                }
                cursor += 1;
            }
            if !any_held(&local_state, &controller_masks) {
                return false;
            }
        }
        self.is_active(player, action, input) || self.is_aim_hold_active(player, input)
    }

    fn first_activation_serial(
        &self,
        player: PlayerId,
        action: GameAction,
        input: &InputHandler,
    ) -> Option<u32> {
        let mut action_serial: Option<u32> = None;
        if let Some(bindings) = self.player(player) {
            let mut local_state: Vec<(crate::input_mapping::InputSource, bool)> = bindings
                .resolved_action_sources(action)
                .into_iter()
                .map(|source| {
                    let initial = input.was_source_pressed_at_frame_start(&source);
                    (source, initial)
                })
                .collect();
            for &(serial, ref source, next_active) in input.local_transitions() {
                let mut matched = false;
                for (bound_source, active) in &mut local_state {
                    if bound_source == source {
                        if !*active && next_active {
                            matched = true;
                        }
                        *active = next_active;
                    }
                }
                if matched {
                    action_serial = Some(action_serial.map_or(serial, |first| first.min(serial)));
                }
            }
        }
        for state in input.controllers_of(player) {
            if let Some(serial) = state.first_action_activation_serial(action) {
                action_serial = Some(action_serial.map_or(serial, |first| first.min(serial)));
            }
        }
        action_serial
    }

    /// Aim direction active at or before `target_serial`, evaluating hardware axes, remote
    /// analog aim, and digital `actions` in precedence order.
    pub fn aim_at_serial(
        &self,
        player: PlayerId,
        target_serial: u32,
        actions: [GameAction; 4],
        dead_zone: f32,
        input: &InputHandler,
    ) -> (f32, f32) {
        let direction = |amount: &dyn Fn(GameAction) -> f32| {
            let [left, right, down, up] = actions.map(amount);
            (right - left, up - down)
        };
        let bindings = self.player(player);
        let stick = direction(&|direction_action| {
            bindings.map_or(0.0, |own| {
                own.bound_axis_magnitude_at_serial(direction_action, target_serial, input)
            })
        });
        if stick.0.hypot(stick.1) > dead_zone {
            return stick;
        }
        let remote_stick = input
            .controllers_of(player)
            .fold((0.0_f32, 0.0_f32), |(sum_x, sum_y), state| {
                let (aim_x, aim_y) = state.aim_at_or_before_serial(target_serial);
                (sum_x + aim_x, sum_y + aim_y)
            });
        if remote_stick.0 != 0.0 || remote_stick.1 != 0.0 {
            return (remote_stick.0.clamp(-1.0, 1.0), remote_stick.1.clamp(-1.0, 1.0));
        }
        direction(&|direction_action| {
            let local_held = bindings.is_some_and(|own| {
                own.is_active_digital_at_serial(direction_action, target_serial, input)
            });
            let remote_held = input.controllers_of(player).any(|state| {
                crate::remote::remote_action_bit(direction_action)
                    .is_some_and(|bit| (state.mask_at_or_before_serial(target_serial) & bit) != 0)
            });
            if local_held || remote_held { 1.0 } else { 0.0 }
        })
    }

    /// Aim direction active when `action` first activated this frame, ignoring later same-frame
    /// stick deflections; falls back to [`Self::aim`] when `action` did not activate.
    pub fn aim_at_activation(
        &self,
        player: PlayerId,
        action: GameAction,
        actions: [GameAction; 4],
        dead_zone: f32,
        input: &InputHandler,
    ) -> (f32, f32) {
        let Some(target_serial) = self.first_activation_serial(player, action, input) else {
            return self.aim(player, actions, dead_zone, input);
        };
        self.aim_at_serial(player, target_serial, actions, dead_zone, input)
    }

    /// Whether `action` transitioned on at or before the first `REMOTE_ACTION_AIM_HOLD`
    /// activation this frame (or activated with no aim-stick activation this frame).
    pub fn was_activated_before_or_with_aim_hold(
        &self,
        player: PlayerId,
        action: GameAction,
        input: &InputHandler,
    ) -> bool {
        let action_serial = self.first_activation_serial(player, action, input);
        let mut aim_serial: Option<u32> = None;
        for state in input.controllers_of(player) {
            if let Some(serial) = state.first_aim_hold_activation_serial() {
                aim_serial = Some(aim_serial.map_or(serial, |first| first.min(serial)));
            }
        }
        action_serial
            .is_some_and(|first_action| aim_serial.is_none_or(|first_aim| first_action <= first_aim))
    }

    /// Whether `action` transitioned on strictly before the first `REMOTE_ACTION_AIM_HOLD`
    /// release this frame (or activated with no aim-stick release this frame).
    pub fn was_activated_before_aim_release(
        &self,
        player: PlayerId,
        action: GameAction,
        input: &InputHandler,
    ) -> bool {
        let Some(action_serial) = self.first_activation_serial(player, action, input) else {
            return false;
        };
        let release_serial = input
            .controllers_of(player)
            .find_map(crate::remote::RemotePlayerState::aim_release_serial);
        release_serial.is_none_or(|first_release| action_serial < first_release)
    }
}
