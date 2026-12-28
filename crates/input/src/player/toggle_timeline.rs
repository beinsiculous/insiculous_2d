//! Chronological Toggle ownership replay for [`InputSettings`].
//!
//! Child module of `player` so it can read [`InputSettings`]'s private player slots.

use super::{InputSettings, PlayerId};
use crate::input_handler::InputHandler;
use crate::input_mapping::GameAction;

/// Outcome of replaying Toggle grip presses and `REMOTE_ACTION_AIM_HOLD` transitions
/// chronologically from the start of a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToggleReplay {
    /// Whether the jaws end the frame closed.
    pub closed: bool,
    /// Whether the ending closure is owned by the aim stick rather than the Grip button.
    pub stick_closed: bool,
    /// Event serial of the first closed-to-open transition observed during replay, if any.
    pub first_open_serial: Option<u32>,
    /// Whether the first closed-to-open transition came from lifting the owning aim stick.
    pub first_stick_open: bool,
}

impl InputSettings {
    /// Replay `action` toggles and `REMOTE_ACTION_AIM_HOLD` engagements/lifts chronologically
    /// from the start of the frame, recording the final ownership state and the first
    /// closed-to-open transition (if any).
    pub fn toggle_state_after_release(
        &self,
        player: PlayerId,
        action: GameAction,
        initial_state: (bool, bool),
        input: &InputHandler,
    ) -> ToggleReplay {
        let action_bit = crate::remote::remote_action_bit(action).unwrap_or(0);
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
        let action_active = |locals: &[(crate::input_mapping::InputSource, bool)], masks: &[u32]| {
            locals.iter().any(|(_, active)| *active)
                || masks.iter().any(|&mask| (mask & action_bit) != 0)
        };
        let aim_active = |masks: &[u32]| {
            masks
                .iter()
                .any(|&mask| (mask & crate::remote::REMOTE_ACTION_AIM_HOLD) != 0)
        };
        enum ToggleStep {
            Local(usize, bool),
            Controller(usize, u32),
        }
        let mut steps: Vec<(u32, ToggleStep)> = Vec::new();
        for &(serial, ref transition_source, next_active) in input.local_transitions() {
            for (index, (bound_source, _)) in local_state.iter().enumerate() {
                if bound_source == transition_source {
                    steps.push((serial, ToggleStep::Local(index, next_active)));
                }
            }
        }
        for (index, state) in controller_refs.iter().enumerate() {
            for &(serial, mask, _, _) in state.transitions() {
                steps.push((serial, ToggleStep::Controller(index, mask)));
            }
        }
        steps.sort_by_key(|(serial, _)| *serial);
        let mut cursor = 0;
        let mut was_action_active = action_active(&local_state, &controller_masks);
        let mut was_aim_hold_active = aim_active(&controller_masks);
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
        if stick_closed && !was_aim_hold_active {
            closed = false;
            stick_closed = false;
            record_open(0, true);
        }
        while cursor < steps.len() {
            let serial = steps[cursor].0;
            let mut saw_aim_hold = was_aim_hold_active;
            let mut action_activated_this_serial = false;
            while cursor < steps.len() && steps[cursor].0 == serial {
                match steps[cursor].1 {
                    ToggleStep::Local(index, next_active) => {
                        let before_local = local_state[index].1;
                        local_state[index].1 = next_active;
                        if !before_local && next_active && !was_action_active {
                            action_activated_this_serial = true;
                        }
                    }
                    ToggleStep::Controller(index, mask) => {
                        let before_mask = controller_masks[index];
                        controller_masks[index] = mask;
                        if (mask & crate::remote::REMOTE_ACTION_AIM_HOLD) != 0 {
                            saw_aim_hold = true;
                        }
                        if (before_mask & action_bit) == 0
                            && (mask & action_bit) != 0
                            && !was_action_active
                        {
                            action_activated_this_serial = true;
                        }
                    }
                }
                cursor += 1;
            }
            let now_aim_hold = aim_active(&controller_masks);
            let now_action = action_active(&local_state, &controller_masks);
            if was_aim_hold_active && !now_aim_hold && stick_closed {
                closed = false;
                stick_closed = false;
                record_open(serial, true);
            }
            if (!was_action_active && now_action) || action_activated_this_serial {
                let was_closed = closed;
                closed = !closed;
                stick_closed = false;
                if was_closed && !closed {
                    record_open(serial, false);
                }
            }
            if !was_aim_hold_active && (now_aim_hold || saw_aim_hold) && !closed {
                closed = true;
                stick_closed = true;
                if !now_aim_hold {
                    closed = false;
                    stick_closed = false;
                    record_open(serial, true);
                }
            }
            was_aim_hold_active = now_aim_hold;
            was_action_active = now_action;
        }
        ToggleReplay {
            closed,
            stick_closed,
            first_open_serial,
            first_stick_open,
        }
    }
}
