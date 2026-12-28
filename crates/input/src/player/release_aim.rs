//! Chronological combined-hold release aim resolution for [`InputSettings`].
//!
//! Child module of `player` so it can read [`InputSettings`]'s private player slots.
//! DRY twin for remote-only seats: `crate::remote::timeline::RemotePlayerState::combined_hold_release_aim`.

use super::{InputSettings, PlayerId};
use crate::input_handler::InputHandler;
use crate::input_mapping::GameAction;

impl InputSettings {
    /// Aim direction active at the exact serial when the union of `action` (across bound local
    /// and remote sources) and `REMOTE_ACTION_AIM_HOLD` first became inactive this frame,
    /// evaluating hardware axes, active controller analog aim, digital `actions`, and the current
    /// frame’s final deflection in the same precedence order as [`Self::aim`].
    /// After a full frame at centre this can be None even on release. Keep the last
    /// displayed direction in that case, including any digital turn since centring.
    pub fn combined_hold_release_aim(
        &self,
        player: PlayerId,
        action: GameAction,
        actions: [GameAction; 4],
        dead_zone: f32,
        input: &InputHandler,
    ) -> Option<(f32, f32)> {
        let hold_bits = crate::remote::REMOTE_ACTION_AIM_HOLD
            | crate::remote::remote_action_bit(action).unwrap_or(0);
        let bindings = self.player(player);
        let mut local_state: Vec<(crate::input_mapping::InputSource, bool)> =
            bindings.map_or_else(Vec::new, |own| {
                own.resolved_action_sources(action)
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
        let mut controller_active_aims: Vec<Option<(f32, f32)>> = controller_refs
            .iter()
            .map(|state| state.previous_active_aim())
            .collect();
        // Older centered gestures have already been displayed and may have been superseded
        // by a key or another stick. Only replay samples from the release frame.
        let mut controller_gesture_aims = controller_active_aims.clone();
        let any_held = |locals: &[(crate::input_mapping::InputSource, bool)], masks: &[u32]| {
            locals.iter().any(|(_, active)| *active)
                || masks.iter().any(|&mask| (mask & hold_bits) != 0)
        };
        let direction = |amount: &dyn Fn(GameAction) -> f32| {
            let [left, right, down, up] = actions.map(amount);
            (right - left, up - down)
        };
        let read_hardware_stick = |target_serial: u32| {
            direction(&|direction_action| {
                bindings.map_or(0.0, |own| {
                    own.bound_axis_magnitude_at_serial(direction_action, target_serial, input)
                })
            })
        };
        let read_digital_aim = |target_serial: u32, masks: &[u32]| {
            let vector = direction(&|direction_action| {
                let local_held = bindings.is_some_and(|own| {
                    own.is_active_digital_at_serial(direction_action, target_serial, input)
                });
                let remote_held = crate::remote::remote_action_bit(direction_action)
                    .is_some_and(|bit| masks.iter().any(|&mask| (mask & bit) != 0));
                if local_held || remote_held { 1.0 } else { 0.0 }
            });
            (vector.0 != 0.0 || vector.1 != 0.0).then_some(vector)
        };
        let controller_analog_aim = |aims: &[Option<(f32, f32)>]| -> Option<(f32, f32)> {
            let sum = aims.iter().copied().flatten().fold((0.0_f32, 0.0_f32), |(sum_x, sum_y), (aim_x, aim_y)| {
                (sum_x + aim_x, sum_y + aim_y)
            });
            (sum.0 != 0.0 || sum.1 != 0.0)
                .then_some((sum.0.clamp(-1.0, 1.0), sum.1.clamp(-1.0, 1.0)))
        };
        let mut latched_aim: Option<(f32, f32)> = None;
        let mut latched_from_digital = false;
        let mut analog_active = false;
        let mut was_held = any_held(&local_state, &controller_masks);
        if was_held {
            let stick = read_hardware_stick(0);
            if stick.0.hypot(stick.1) > dead_zone {
                latched_aim = Some(stick);
                analog_active = true;
            } else if let Some(analog) = controller_analog_aim(&controller_active_aims) {
                latched_aim = Some(analog);
                analog_active = true;
            } else if let Some(digital) = read_digital_aim(0, &controller_masks) {
                latched_aim = Some(digital);
                latched_from_digital = true;
            }
        }
        enum ReleaseStep {
            Local(usize, bool),
            Controller(usize, u32, f32, f32),
            DigitalAimCheck(bool),
            AxisAimCheck(crate::gamepad::GamepadAxis),
        }
        let mut steps: Vec<(u32, ReleaseStep)> = Vec::new();
        let aim_sources: Vec<crate::input_mapping::InputSource> =
            bindings.map_or_else(Vec::new, |own| {
                actions
                    .into_iter()
                    .flat_map(|direction_action| own.resolved_action_sources(direction_action))
                    .filter(|source| {
                        !matches!(source, crate::input_mapping::InputSource::GamepadAxis(..))
                    })
                    .collect()
            });
        let aim_axes: Vec<crate::gamepad::GamepadAxis> = bindings.map_or_else(Vec::new, |own| {
            let mut axes = Vec::new();
            for direction_action in actions {
                for source in own.resolved_action_sources(direction_action) {
                    if let crate::input_mapping::InputSource::GamepadAxis(_, axis, _) = source {
                        if !axes.contains(&axis) {
                            axes.push(axis);
                        }
                    }
                }
            }
            axes
        });
        for &(serial, ref transition_source, next_active) in input.local_transitions() {
            let mut matched = false;
            for (index, (bound_source, _)) in local_state.iter().enumerate() {
                if bound_source == transition_source {
                    steps.push((serial, ReleaseStep::Local(index, next_active)));
                    matched = true;
                }
            }
            if !matched && aim_sources.iter().any(|source| source == transition_source) {
                steps.push((serial, ReleaseStep::DigitalAimCheck(next_active)));
            }
        }
        if let Some(pad_id) = bindings.and_then(|own| own.pad()) {
            for (serial, axis) in input.gamepads().axis_transitions(pad_id) {
                if aim_axes.contains(&axis) {
                    steps.push((serial, ReleaseStep::AxisAimCheck(axis)));
                }
            }
        }
        for (index, state) in controller_refs.iter().enumerate() {
            for &(serial, mask, aim_x, aim_y) in state.transitions() {
                steps.push((serial, ReleaseStep::Controller(index, mask, aim_x, aim_y)));
            }
        }
        steps.sort_by_key(|(serial, _)| *serial);
        let all_aim_bits: u32 = actions
            .into_iter()
            .filter_map(crate::remote::remote_action_bit)
            .fold(0, |acc, bit| acc | bit);
        let mut cursor = 0;
        while cursor < steps.len() {
            let serial = steps[cursor].0;
            let mut eval_serial = serial;
            let mut only_axis_checks = true;
            let mut seen_axes: Vec<crate::gamepad::GamepadAxis> = Vec::new();
            let controller_before_serial_masks = controller_masks.clone();
            // Latch intra-serial engage+release pairs so coalesced flicks keep their release aim.
            let mut saw_held = was_held;
            let mut controller_fresh_analog: Option<(f32, f32)> = None;
            let mut controller_fallback_gesture: Option<(f32, f32)> = None;
            let mut digital_aim_activated = false;
            while cursor < steps.len() && steps[cursor].0 == eval_serial {
                match steps[cursor].1 {
                    ReleaseStep::Local(index, next_active) => {
                        only_axis_checks = false;
                        local_state[index].1 = next_active;
                    }
                    ReleaseStep::Controller(index, mask, aim_x, aim_y) => {
                        only_axis_checks = false;
                        let before_gesture_aim = controller_gesture_aims[index];
                        let before_mask = controller_masks[index];
                        let was_ctrl_aim =
                            (before_mask & crate::remote::REMOTE_ACTION_AIM_HOLD) != 0;
                        if ((mask & all_aim_bits) & !(before_mask & all_aim_bits)) != 0 {
                            digital_aim_activated = true;
                        }
                        if aim_x != 0.0 || aim_y != 0.0 {
                            controller_fresh_analog = Some((aim_x, aim_y));
                            controller_active_aims[index] = Some((aim_x, aim_y));
                        } else {
                            controller_active_aims[index] = None;
                        }
                        crate::remote::step_controller_aim(
                            &mut controller_masks[index],
                            &mut controller_gesture_aims[index],
                            &mut controller_fallback_gesture,
                            mask,
                            aim_x,
                            aim_y,
                        );
                        let is_ctrl_aim = (mask & crate::remote::REMOTE_ACTION_AIM_HOLD) != 0;
                        if !is_ctrl_aim {
                            controller_active_aims[index] = None;
                        }
                        if was_ctrl_aim && !is_ctrl_aim && controller_fallback_gesture.is_none() {
                            controller_fallback_gesture = before_gesture_aim;
                        }
                    }
                    ReleaseStep::DigitalAimCheck(next_active) => {
                        only_axis_checks = false;
                        if next_active {
                            digital_aim_activated = true;
                        }
                    }
                    ReleaseStep::AxisAimCheck(axis) => {
                        if !seen_axes.contains(&axis) {
                            seen_axes.push(axis);
                        }
                    }
                }
                if any_held(&local_state, &controller_masks) {
                    saw_held = true;
                }
                cursor += 1;
            }
            if only_axis_checks {
                let before_group_stick = if serial > 0 {
                    read_hardware_stick(serial - 1)
                } else {
                    read_hardware_stick(0)
                };
                let sign_reversed = |first: f32, second: f32| {
                    (first > 0.0 && second < 0.0) || (first < 0.0 && second > 0.0)
                };
                let steps_toward_center =
                    |origin: (f32, f32), previous: (f32, f32), current: (f32, f32)| -> bool {
                        if current.0.abs() > previous.0.abs() + 1e-5
                            || current.1.abs() > previous.1.abs() + 1e-5
                        {
                            return false;
                        }
                        if current.0.hypot(current.1) > dead_zone
                            && (sign_reversed(origin.0, current.0)
                                || sign_reversed(origin.1, current.1)
                                || sign_reversed(previous.0, current.0)
                                || sign_reversed(previous.1, current.1))
                        {
                            return false;
                        }
                        true
                    };
                let advance_orthogonal_axis_sample = |start_cursor: usize| -> Option<(usize, u32)> {
                    if start_cursor >= steps.len() {
                        return None;
                    }
                    let first_serial = steps[start_cursor].0;
                    let mut group_axes: Vec<crate::gamepad::GamepadAxis> = Vec::new();
                    let mut scan = start_cursor;
                    while scan < steps.len() && steps[scan].0 == first_serial {
                        if let ReleaseStep::AxisAimCheck(axis) = steps[scan].1 {
                            if !group_axes.contains(&axis) {
                                group_axes.push(axis);
                            }
                        } else {
                            return None;
                        }
                        scan += 1;
                    }
                    let mut final_serial = first_serial;
                    let mut final_cursor = scan;
                    while final_cursor < steps.len() {
                        let next_serial = steps[final_cursor].0;
                        let mut end = final_cursor;
                        let mut next_only_axes = true;
                        let mut next_axes: Vec<crate::gamepad::GamepadAxis> = Vec::new();
                        while end < steps.len() && steps[end].0 == next_serial {
                            if let ReleaseStep::AxisAimCheck(axis) = steps[end].1 {
                                if group_axes.contains(&axis) || next_axes.contains(&axis) {
                                    next_only_axes = false;
                                    break;
                                }
                                next_axes.push(axis);
                            } else {
                                next_only_axes = false;
                                break;
                            }
                            end += 1;
                        }
                        if !next_only_axes {
                            break;
                        }
                        if before_group_stick.0.hypot(before_group_stick.1) > dead_zone {
                            let candidate_stick = read_hardware_stick(next_serial);
                            if candidate_stick.0.hypot(candidate_stick.1) > dead_zone
                                && (sign_reversed(before_group_stick.0, candidate_stick.0)
                                    || sign_reversed(before_group_stick.1, candidate_stick.1))
                            {
                                break;
                            }
                        }
                        group_axes.extend(next_axes);
                        final_serial = next_serial;
                        final_cursor = end;
                    }
                    Some((final_cursor, final_serial))
                };
                // Coalesce orthogonal axis events from one stick sample so diagonal centering
                // never latches a single-axis intermediate value.
                while cursor < steps.len() {
                    let next_serial = steps[cursor].0;
                    let mut end = cursor;
                    let mut next_only_axes = true;
                    let mut next_axes: Vec<crate::gamepad::GamepadAxis> = Vec::new();
                    while end < steps.len() && steps[end].0 == next_serial {
                        if let ReleaseStep::AxisAimCheck(axis) = steps[end].1 {
                            if seen_axes.contains(&axis) || next_axes.contains(&axis) {
                                next_only_axes = false;
                                break;
                            }
                            next_axes.push(axis);
                        } else {
                            next_only_axes = false;
                            break;
                        }
                        end += 1;
                    }
                    if !next_only_axes {
                        break;
                    }
                    seen_axes.extend(next_axes);
                    eval_serial = next_serial;
                    cursor = end;
                    if any_held(&local_state, &controller_masks) {
                        saw_held = true;
                    }
                }
                // Absorb multi-sample monotonic centering across repeated aim axes into dead zone,
                // stopping if an axis reverses sign outside the dead zone.
                if before_group_stick.0.hypot(before_group_stick.1) > dead_zone {
                    let mut scan_cursor = cursor;
                    let mut prev_stick = read_hardware_stick(eval_serial);
                    let mut last_centered_end: Option<(usize, u32)> = None;
                    let still_monotonic =
                        steps_toward_center(before_group_stick, before_group_stick, prev_stick);
                    if still_monotonic {
                        while let Some((end, next_serial)) =
                            advance_orthogonal_axis_sample(scan_cursor)
                        {
                            let next_stick = read_hardware_stick(next_serial);
                            if !steps_toward_center(before_group_stick, prev_stick, next_stick) {
                                break;
                            }
                            prev_stick = next_stick;
                            scan_cursor = end;
                            if next_stick.0.hypot(next_stick.1) <= dead_zone {
                                last_centered_end = Some((scan_cursor, next_serial));
                            }
                        }
                    }
                    if let Some((centered_cursor, centered_serial)) = last_centered_end {
                        cursor = centered_cursor;
                        eval_serial = centered_serial;
                    }
                }
            }
            let now_held = any_held(&local_state, &controller_masks);
            if saw_held && !now_held {
                let previous_stick = if eval_serial > 0 {
                    read_hardware_stick(eval_serial - 1)
                } else {
                    (0.0, 0.0)
                };
                if previous_stick.0.hypot(previous_stick.1) <= dead_zone {
                    if let Some(analog) = controller_fresh_analog {
                        return Some(analog);
                    }
                    if !latched_from_digital {
                        if let Some(fallback) = controller_fallback_gesture {
                            return Some(fallback);
                        }
                    }
                }
                if latched_from_digital {
                    let before_serial = serial.saturating_sub(1);
                    let remaining = direction(&|direction_action| {
                        let local_held = bindings.is_some_and(|own| {
                            own.is_active_digital_at_serial(direction_action, before_serial, input)
                                && own.is_active_digital_at_serial(direction_action, eval_serial, input)
                        });
                        let remote_held = crate::remote::remote_action_bit(direction_action)
                            .is_some_and(|bit| {
                                controller_before_serial_masks
                                    .iter()
                                    .zip(controller_masks.iter())
                                    .any(|(&before, &after)| (before & bit) != 0 && (after & bit) != 0)
                            });
                        if local_held || remote_held { 1.0 } else { 0.0 }
                    });
                    if remaining.0 != 0.0 || remaining.1 != 0.0 {
                        return Some(remaining);
                    }
                }
                return latched_aim;
            }
            if now_held {
                let stick = read_hardware_stick(eval_serial);
                if stick.0.hypot(stick.1) > dead_zone {
                    latched_aim = Some(stick);
                    latched_from_digital = false;
                    analog_active = true;
                } else if let Some(analog) = controller_analog_aim(&controller_active_aims) {
                    latched_aim = Some(analog);
                    latched_from_digital = false;
                    analog_active = true;
                } else {
                    if let Some(fresh) = controller_fresh_analog {
                        latched_aim = Some(fresh);
                        latched_from_digital = false;
                    }
                    let analog_just_ended = analog_active || controller_fresh_analog.is_some();
                    analog_active = false;
                    if digital_aim_activated || analog_just_ended || latched_aim.is_none() {
                        if let Some(digital) = read_digital_aim(eval_serial, &controller_masks) {
                            latched_aim = Some(digital);
                            latched_from_digital = true;
                        } else if !latched_from_digital {
                            if let Some(fallback) = controller_fallback_gesture {
                                latched_aim = Some(fallback);
                            }
                        }
                    }
                }
            }
            if saw_held || now_held {
                was_held = true;
            }
        }
        if !(was_held
            && !(self.is_active(player, action, input) || self.is_aim_hold_active(player, input)))
        {
            return None;
        }
        if latched_from_digital {
            let remaining = direction(&|direction_action| {
                let local_held = bindings.is_some_and(|own| {
                    own.is_active_digital_at_serial(direction_action, 0, input)
                        && own.is_active_digital(direction_action, input)
                });
                let remote_held = crate::remote::remote_action_bit(direction_action)
                    .is_some_and(|bit| {
                        controller_refs
                            .iter()
                            .any(|state| (state.previous_mask() & state.action_mask() & bit) != 0)
                    });
                if local_held || remote_held { 1.0 } else { 0.0 }
            });
            if remaining.0 != 0.0 || remaining.1 != 0.0 {
                return Some(remaining);
            }
        }
        latched_aim
    }
}
