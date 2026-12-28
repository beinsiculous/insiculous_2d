//! Timeline, release-order, and pre-activation aim queries for [`RemotePlayerState`].
//!
//! DRY twin for merged local + controller seats:
//! `crate::player::release_aim::InputSettings::combined_hold_release_aim`.

use super::{remote_action_bit, RemotePlayerState, REMOTE_ACTION_AIM_HOLD};
use crate::input_mapping::GameAction;

/// Advance a controller's mask and aim-stick gesture tracking for one timeline step.
pub(crate) fn step_controller_aim(
    previous_mask: &mut u32,
    gesture_aim: &mut Option<(f32, f32)>,
    last_active_aim: &mut Option<(f32, f32)>,
    next_mask: u32,
    aim_x: f32,
    aim_y: f32,
) {
    let aim_option = (aim_x != 0.0 || aim_y != 0.0).then_some((aim_x, aim_y));
    let was_aiming = (*previous_mask & REMOTE_ACTION_AIM_HOLD) != 0;
    let is_aiming = (next_mask & REMOTE_ACTION_AIM_HOLD) != 0;
    if is_aiming {
        if !was_aiming {
            *gesture_aim = None;
        }
        if let Some(direction) = aim_option {
            *gesture_aim = Some(direction);
            *last_active_aim = Some(direction);
        }
    } else if was_aiming {
        if let Some(direction) = aim_option.or(*gesture_aim) {
            *last_active_aim = Some(direction);
        }
        *gesture_aim = None;
    } else {
        // Track analog aim samples independently of AIM_HOLD so independent stick + Grip configs
        // still recover the aimed direction when Grip releases.
        *gesture_aim = aim_option;
        if let Some(direction) = aim_option {
            *last_active_aim = Some(direction);
        }
    }
    *previous_mask = next_mask;
}

impl RemotePlayerState {
    /// Event serial stamped on the first unbridged [`REMOTE_ACTION_AIM_HOLD`] release (or the
    /// first release if all remained bridged) this frame, if any.
    pub fn aim_release_serial(&self) -> Option<u32> {
        self.release_captured_this_frame.then_some(self.release_serial)
    }

    /// Whether `action` was held at the exact instant [`REMOTE_ACTION_AIM_HOLD`] first
    /// released this frame and remained held without releasing afterwards.
    pub fn is_action_held_since_aim_release(&self, action: GameAction) -> bool {
        self.release_captured_this_frame
            && remote_action_bit(action).is_some_and(|bit| {
                (self.release_action_mask & bit) != 0
                    && (self.released_since_aim_release_mask & bit) == 0
                    && (self.current_mask & bit) != 0
            })
    }

    /// Whether `action` transitioned on strictly after the first [`REMOTE_ACTION_AIM_HOLD`]
    /// release this frame.
    pub fn was_action_activated_after_aim_release(&self, action: GameAction) -> bool {
        self.release_captured_this_frame
            && remote_action_bit(action)
                .is_some_and(|bit| (self.activated_since_aim_release_mask & bit) != 0)
    }

    pub(crate) fn previous_mask(&self) -> u32 {
        self.previous_mask
    }

    pub(crate) fn previous_active_aim(&self) -> Option<(f32, f32)> {
        self.previous_active_aim
    }

    /// A release that adds aim information to the direction already shown by the game.
    /// An old, centered gesture can predate a newer key or hardware-stick direction.
    pub fn fresh_release_aim(&self, actions: [GameAction; 4]) -> Option<(f32, f32)> {
        let current = self.aim_at_serial(self.aim_release_serial()?, actions);
        if current != (0.0, 0.0) {
            return Some(current);
        }
        self.release_deflection()
    }

    pub(crate) fn release_deflection(&self) -> Option<(f32, f32)> {
        let release = self.aim_release_serial()?;
        let deflected = self.previous_active_aim.is_some()
            || self.mask_transitions.iter().take_while(|step| step.0 <= release)
                .any(|&(_, _, horizontal, vertical)| horizontal != 0.0 || vertical != 0.0);
        self.release_aim.filter(|_| deflected)
    }

    #[cfg(test)]
    pub(crate) fn previous_aim(&self) -> Option<(f32, f32)> {
        self.previous_aim
    }

    pub(crate) fn transitions(&self) -> &[(u32, u32, f32, f32)] {
        &self.mask_transitions
    }

    /// Event serial of the first inactive-to-active transition for `action` this frame.
    pub fn first_action_activation_serial(&self, action: GameAction) -> Option<u32> {
        let bit = remote_action_bit(action)?;
        self.first_bit_activation_serial(bit)
    }

    /// Event serial of the first inactive-to-active transition for `REMOTE_ACTION_AIM_HOLD`.
    pub fn first_aim_hold_activation_serial(&self) -> Option<u32> {
        self.first_bit_activation_serial(REMOTE_ACTION_AIM_HOLD)
    }

    fn first_bit_activation_serial(&self, bit: u32) -> Option<u32> {
        let mut previous = self.previous_mask;
        for &(serial, mask, _, _) in &self.mask_transitions {
            if (previous & bit) == 0 && (mask & bit) != 0 {
                return Some(serial);
            }
            previous = mask;
        }
        None
    }

    /// Most recent active non-zero analog aim observed at or before `target_serial`.
    /// Explicitly centered samples while `REMOTE_ACTION_AIM_HOLD` is active clear the vector
    /// so digital aim takes precedence just like live `aim()`.
    pub(crate) fn aim_at_or_before_serial(&self, target_serial: u32) -> (f32, f32) {
        let mut latched = self.previous_active_aim.unwrap_or((0.0, 0.0));
        for &(serial, mask, aim_x, aim_y) in &self.mask_transitions {
            if serial > target_serial {
                break;
            }
            if aim_x != 0.0 || aim_y != 0.0 {
                latched = (aim_x, aim_y);
            } else if (mask & REMOTE_ACTION_AIM_HOLD) != 0 {
                latched = (0.0, 0.0);
            }
        }
        latched
    }

    /// Controller action bitmask at or before `target_serial`.
    pub(crate) fn mask_at_or_before_serial(&self, target_serial: u32) -> u32 {
        let mut mask = self.previous_mask;
        for &(serial, next_mask, _, _) in &self.mask_transitions {
            if serial > target_serial {
                break;
            }
            mask = next_mask;
        }
        mask
    }

    /// Aim direction active at or before `target_serial`, preferring analog aim over digital `actions`.
    pub fn aim_at_serial(&self, target_serial: u32, actions: [GameAction; 4]) -> (f32, f32) {
        let analog = self.aim_at_or_before_serial(target_serial);
        if analog.0 != 0.0 || analog.1 != 0.0 {
            return analog;
        }
        let mask = self.mask_at_or_before_serial(target_serial);
        let digital = |negative: GameAction, positive: GameAction| {
            let positive_active =
                remote_action_bit(positive).is_some_and(|bit| (mask & bit) != 0) as i8;
            let negative_active =
                remote_action_bit(negative).is_some_and(|bit| (mask & bit) != 0) as i8;
            (positive_active - negative_active) as f32
        };
        (digital(actions[0], actions[1]), digital(actions[2], actions[3]))
    }

    /// Aim direction active when `action` first transitioned on this frame, ignoring later
    /// same-frame stick deflections; falls back to [`Self::aim`] when `action` did not activate.
    pub fn aim_at_first_activation(&self, action: GameAction, actions: [GameAction; 4]) -> (f32, f32) {
        let Some(target_serial) = self.first_action_activation_serial(action) else {
            return self.aim(actions);
        };
        self.aim_at_serial(target_serial, actions)
    }

    /// Aim direction active when `action | REMOTE_ACTION_AIM_HOLD` first became inactive this
    /// frame on this remote controller alone, falling back to digital `actions` when analog aim
    /// is inactive.
    pub fn combined_hold_release_aim(
        &self,
        action: GameAction,
        actions: [GameAction; 4],
    ) -> Option<(f32, f32)> {
        let hold_bits = REMOTE_ACTION_AIM_HOLD | remote_action_bit(action).unwrap_or(0);
        let digital_in = |mask: u32| {
            let axis = |negative: GameAction, positive: GameAction| {
                let positive_active =
                    remote_action_bit(positive).is_some_and(|bit| (mask & bit) != 0) as i8;
                let negative_active =
                    remote_action_bit(negative).is_some_and(|bit| (mask & bit) != 0) as i8;
                (positive_active - negative_active) as f32
            };
            let vector = (axis(actions[0], actions[1]), axis(actions[2], actions[3]));
            (vector.0 != 0.0 || vector.1 != 0.0).then_some(vector)
        };
        let mut previous_mask = self.previous_mask;
        let mut active_analog = self.previous_active_aim;
        let mut gesture_aim = active_analog;
        let mut last_active_aim: Option<(f32, f32)> = None;
        let mut last_from_digital = false;
        let mut was_held = (previous_mask & hold_bits) != 0;
        if was_held {
            if let Some(active) = active_analog {
                last_active_aim = Some(active);
            } else if let Some(digital) = digital_in(previous_mask) {
                last_active_aim = Some(digital);
                last_from_digital = true;
            }
        }
        let all_aim_bits: u32 = actions
            .into_iter()
            .filter_map(remote_action_bit)
            .fold(0, |acc, bit| acc | bit);
        let mut index = 0;
        while index < self.mask_transitions.len() {
            let serial = self.mask_transitions[index].0;
            let before_serial_mask = previous_mask;
            // Latch intra-serial engage+release pairs so coalesced flicks keep their release aim.
            let mut saw_held = was_held;
            while index < self.mask_transitions.len() && self.mask_transitions[index].0 == serial {
                let (_, mask, aim_x, aim_y) = self.mask_transitions[index];
                let digital_activated = ((mask & all_aim_bits) & !(previous_mask & all_aim_bits)) != 0;
                let had_active_analog = active_analog.is_some();
                let fresh_analog = (aim_x != 0.0 || aim_y != 0.0).then_some((aim_x, aim_y));
                let mut step_released_aim: Option<(f32, f32)> = None;
                step_controller_aim(
                    &mut previous_mask,
                    &mut gesture_aim,
                    &mut step_released_aim,
                    mask,
                    aim_x,
                    aim_y,
                );
                if let Some(direction) = fresh_analog {
                    active_analog = Some(direction);
                    last_active_aim = Some(direction);
                    last_from_digital = false;
                } else {
                    active_analog = None;
                    if !last_from_digital {
                        if let Some(released) = step_released_aim {
                            last_active_aim = Some(released);
                        }
                    }
                }
                if (previous_mask & hold_bits) != 0 {
                    saw_held = true;
                    if active_analog.is_none()
                        && (digital_activated
                            || had_active_analog
                            || last_active_aim.is_none())
                    {
                        if let Some(digital) = digital_in(mask) {
                            last_active_aim = Some(digital);
                            last_from_digital = true;
                        }
                    }
                }
                index += 1;
            }
            let now_held = (previous_mask & hold_bits) != 0;
            if saw_held && !now_held {
                if last_from_digital {
                    return digital_in(before_serial_mask & previous_mask).or(last_active_aim);
                }
                return last_active_aim;
            }
            if saw_held || now_held {
                was_held = true;
            }
        }
        if !(was_held && (self.current_mask & hold_bits) == 0) {
            return None;
        }
        if last_from_digital {
            return digital_in(self.previous_mask & self.current_mask).or(last_active_aim);
        }
        last_active_aim
    }

    /// Replay `action` toggles and `REMOTE_ACTION_AIM_HOLD` engagements/lifts chronologically
    /// from the start of the frame, recording the final ownership state and the first closed-to-open
    /// transition (if any).
    pub fn toggle_state_after_release(
        &self,
        action: GameAction,
        initial_state: (bool, bool),
    ) -> crate::player::ToggleReplay {
        let action_bit = remote_action_bit(action).unwrap_or(0);
        let mut previous = self.previous_mask;
        let (mut closed, mut stick_closed) = initial_state;
        let mut first_open_serial: Option<u32> = None;
        let mut first_stick_open = false;
        let mut record_open = |serial: u32, from_stick: bool| {
            if first_open_serial.is_none() {
                first_open_serial = Some(serial);
                first_stick_open = from_stick;
            }
        };
        // An owning aim stick can clear off-frame during pause/focus-loss or timeout.
        if stick_closed && (previous & REMOTE_ACTION_AIM_HOLD) == 0 {
            closed = false;
            stick_closed = false;
            record_open(0, true);
        }
        for &(serial, mask, _, _) in &self.mask_transitions {
            let newly_on = mask & !previous;
            let newly_off = previous & !mask;
            if (newly_off & REMOTE_ACTION_AIM_HOLD) != 0 && stick_closed {
                closed = false;
                stick_closed = false;
                record_open(serial, true);
            }
            if (newly_on & action_bit) != 0 {
                let was_closed = closed;
                closed = !closed;
                stick_closed = false;
                if was_closed && !closed {
                    record_open(serial, false);
                }
            }
            if (newly_on & REMOTE_ACTION_AIM_HOLD) != 0 && !closed {
                closed = true;
                stick_closed = true;
            }
            previous = mask;
        }
        crate::player::ToggleReplay {
            closed,
            stick_closed,
            first_open_serial,
            first_stick_open,
        }
    }

    /// Whether `action | REMOTE_ACTION_AIM_HOLD` remained continuously active from the end of the
    /// previous frame through every chronological update serial in this frame.
    pub fn is_combined_hold_continuous(&self, action: GameAction) -> bool {
        let hold_bits = REMOTE_ACTION_AIM_HOLD | remote_action_bit(action).unwrap_or(0);
        if (self.previous_mask & hold_bits) == 0 || (self.current_mask & hold_bits) == 0 {
            return false;
        }
        let mut index = 0;
        while index < self.mask_transitions.len() {
            let serial = self.mask_transitions[index].0;
            let mut latest_mask = self.mask_transitions[index].1;
            index += 1;
            while index < self.mask_transitions.len() && self.mask_transitions[index].0 == serial {
                latest_mask = self.mask_transitions[index].1;
                index += 1;
            }
            if (latest_mask & hold_bits) == 0 {
                return false;
            }
        }
        true
    }
}
