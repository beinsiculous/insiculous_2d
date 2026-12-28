//! Local-only input capture for interactive control rebinding.
//!
//! Capture strictly ignores remote party-room controllers, `KeyCode::Escape`,
//! `GamepadButton::Start`, and `MouseButton::Left`, and tracks an
//! [`AxisNeutralMask`] so sticks or triggers already held when capture begins
//! must return to neutral before they can trigger a rebind.

use std::collections::HashSet;

use winit::event::MouseButton;
use winit::keyboard::KeyCode;

use crate::gamepad::{AxisDirection, GamepadAxis, GamepadButton, GamepadState};
use crate::input_handler::InputHandler;
use crate::input_mapping::AXIS_ACTIVATION_THRESHOLD;
use crate::player::PlayerSource;

/// Magnitude below which an axis held at capture start is considered returned
/// to neutral and re-armed for capture.
pub const AXIS_REARM_THRESHOLD: f32 = 0.25;

/// A captured local device input ready to bind (plus the gamepad ID when
/// captured from a controller so the caller can assign/swap that pad atomically).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapturedLocalInput {
    pub source: PlayerSource,
    pub pad_id: Option<u32>,
}

/// Set of `(pad_id, axis, direction)` triples that were active when capture
/// started and must drop below [`AXIS_REARM_THRESHOLD`] before firing.
#[derive(Debug, Clone, Default)]
pub struct AxisNeutralMask {
    blocked: HashSet<(u32, GamepadAxis, AxisDirection)>,
}

const STICK_AXIS_DIRECTIONS: &[(GamepadAxis, AxisDirection)] = &[
    (GamepadAxis::LeftStickX, AxisDirection::Positive),
    (GamepadAxis::LeftStickX, AxisDirection::Negative),
    (GamepadAxis::LeftStickY, AxisDirection::Positive),
    (GamepadAxis::LeftStickY, AxisDirection::Negative),
    (GamepadAxis::RightStickX, AxisDirection::Positive),
    (GamepadAxis::RightStickX, AxisDirection::Negative),
    (GamepadAxis::RightStickY, AxisDirection::Positive),
    (GamepadAxis::RightStickY, AxisDirection::Negative),
];

const TRIGGER_AXIS_DIRECTIONS: &[(GamepadAxis, AxisDirection)] = &[
    (GamepadAxis::LeftTrigger, AxisDirection::Positive),
    (GamepadAxis::RightTrigger, AxisDirection::Positive),
];

impl AxisNeutralMask {
    /// Snapshot every currently deflected local gamepad axis so held sticks or
    /// triggers cannot fire immediately when capture arms.
    #[must_use]
    pub fn from_input(input: &InputHandler) -> Self {
        let mut mask = Self::default();
        mask.block_currently_active(input);
        mask
    }

    /// Add every currently deflected local gamepad axis to the mask.
    pub fn block_currently_active(&mut self, input: &InputHandler) {
        for (pad_id, pad) in input.gamepads().iter() {
            for &(axis, direction) in STICK_AXIS_DIRECTIONS.iter().chain(TRIGGER_AXIS_DIRECTIONS) {
                if pad.axis_active(axis, direction, AXIS_REARM_THRESHOLD) {
                    self.blocked.insert((pad_id, axis, direction));
                }
            }
        }
    }

    /// Re-arm any blocked axis that has returned inside [`AXIS_REARM_THRESHOLD`]
    /// (or whose gamepad disconnected).
    pub fn update_rearm(&mut self, input: &InputHandler) {
        self.blocked.retain(|&(pad_id, axis, direction)| {
            input
                .gamepads()
                .get_gamepad(pad_id)
                .is_some_and(|pad| pad.axis_active(axis, direction, AXIS_REARM_THRESHOLD))
        });
    }

    #[must_use]
    pub fn is_blocked(&self, pad_id: u32, axis: GamepadAxis, direction: AxisDirection) -> bool {
        self.blocked.contains(&(pad_id, axis, direction))
    }
}

impl InputHandler {
    /// Scan local keyboard, non-left mouse buttons, and connected local gamepads
    /// for the first bindable input pressed this frame.
    ///
    /// - Never inspects [`Self::remote_players`].
    /// - Excludes reserved cancel/pause keys (`KeyCode::Escape`, `GamepadButton::Start`)
    ///   and `MouseButton::Left` (reserved for clicking UI controls).
    /// - Honors `axis_neutral_mask` so held axes must return to neutral first.
    /// - When `prefer_analog_triggers` is `true` (movement actions), scans analog
    ///   axes before digital trigger buttons (`LeftTrigger`/`RightTrigger`);
    ///   when `false` (digital actions), scans trigger buttons before trigger axes.
    pub fn capture_local_source(
        &self,
        axis_neutral_mask: &mut AxisNeutralMask,
        prefer_analog_triggers: bool,
    ) -> Option<CapturedLocalInput> {
        axis_neutral_mask.update_rearm(self);

        for &key in self.keyboard().just_pressed_keys() {
            if key != KeyCode::Escape {
                return Some(CapturedLocalInput {
                    source: PlayerSource::Keyboard(key),
                    pad_id: None,
                });
            }
        }

        for &button in self.mouse().just_pressed_buttons() {
            if button != MouseButton::Left {
                return Some(CapturedLocalInput {
                    source: PlayerSource::Mouse(button),
                    pad_id: None,
                });
            }
        }

        for pad_id in self.gamepads().connected_ids() {
            let Some(pad) = self.gamepads().get_gamepad(pad_id) else {
                continue;
            };
            if let Some(source) = capture_pad_source(pad_id, pad, axis_neutral_mask, prefer_analog_triggers) {
                return Some(CapturedLocalInput {
                    source,
                    pad_id: Some(pad_id),
                });
            }
        }

        None
    }
}

fn capture_pad_source(
    pad_id: u32,
    pad: &GamepadState,
    mask: &AxisNeutralMask,
    prefer_analog_triggers: bool,
) -> Option<PlayerSource> {
    // Non-trigger buttons (excluding reserved Start) always capture first.
    for &button in pad.just_pressed_buttons() {
        if !matches!(
            button,
            GamepadButton::Start | GamepadButton::LeftTrigger | GamepadButton::RightTrigger
        ) {
            return Some(PlayerSource::PadButton(button));
        }
    }

    if prefer_analog_triggers {
        if let Some(axis_source) = scan_axes(pad_id, pad, mask, STICK_AXIS_DIRECTIONS)
            .or_else(|| scan_axes(pad_id, pad, mask, TRIGGER_AXIS_DIRECTIONS))
        {
            return Some(axis_source);
        }
        scan_trigger_buttons(pad_id, pad, mask)
    } else {
        if let Some(trigger_button) = scan_trigger_buttons(pad_id, pad, mask) {
            return Some(trigger_button);
        }
        if let Some(stick_source) = scan_axes(pad_id, pad, mask, STICK_AXIS_DIRECTIONS) {
            return Some(stick_source);
        }
        // On a gradual trigger squeeze, the normalized analog axis crosses 0.5
        // before gilrs synthesizes the digital trigger button press (0.75).
        // Canonicalize to the digital `PadButton` so squeeze speed never changes
        // the binding class for digital actions.
        scan_trigger_axes_as_buttons(pad_id, pad, mask)
    }
}

fn scan_trigger_axes_as_buttons(
    pad_id: u32,
    pad: &GamepadState,
    mask: &AxisNeutralMask,
) -> Option<PlayerSource> {
    for &(axis, direction) in TRIGGER_AXIS_DIRECTIONS {
        if !mask.is_blocked(pad_id, axis, direction)
            && pad.axis_active(axis, direction, AXIS_ACTIVATION_THRESHOLD)
        {
            let button = match axis {
                GamepadAxis::LeftTrigger => GamepadButton::LeftTrigger,
                GamepadAxis::RightTrigger => GamepadButton::RightTrigger,
                _ => continue,
            };
            return Some(PlayerSource::PadButton(button));
        }
    }
    None
}

fn scan_trigger_buttons(pad_id: u32, pad: &GamepadState, mask: &AxisNeutralMask) -> Option<PlayerSource> {
    for &button in pad.just_pressed_buttons() {
        let axis = match button {
            GamepadButton::LeftTrigger => GamepadAxis::LeftTrigger,
            GamepadButton::RightTrigger => GamepadAxis::RightTrigger,
            _ => continue,
        };
        if !mask.is_blocked(pad_id, axis, AxisDirection::Positive) {
            return Some(PlayerSource::PadButton(button));
        }
    }
    None
}

fn scan_axes(
    pad_id: u32,
    pad: &GamepadState,
    mask: &AxisNeutralMask,
    candidates: &[(GamepadAxis, AxisDirection)],
) -> Option<PlayerSource> {
    for &(axis, direction) in candidates {
        if !mask.is_blocked(pad_id, axis, direction)
            && pad.axis_active(axis, direction, AXIS_ACTIVATION_THRESHOLD)
        {
            return Some(PlayerSource::PadAxis(axis, direction));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input_handler::InputEvent;
    use crate::player::PlayerId;
    use crate::remote::{REMOTE_ACTION_1, REMOTE_ACTION_AIM_HOLD};

    fn step(input: &mut InputHandler, events: &[InputEvent]) {
        input.end_frame();
        for event in events {
            input.queue_event(event.clone());
        }
        input.process_queued_events();
    }

    #[test]
    fn capture_ignores_escape_start_lmb_and_remote_players_but_accepts_b_and_rmb() {
        let mut input = InputHandler::new();
        let mut mask = AxisNeutralMask::default();

        step(
            &mut input,
            &[
                InputEvent::KeyPressed(KeyCode::Escape),
                InputEvent::MouseButtonPressed(MouseButton::Left),
                InputEvent::GamepadButtonPressed(0, GamepadButton::Start),
                InputEvent::RemotePlayerUpdated {
                    player: PlayerId::P2,
                    action_mask: REMOTE_ACTION_1,
                    move_x: 1.0,
                    move_y: 0.0,
                },
                InputEvent::RemotePlayerAxesUpdated {
                    player: PlayerId::P2,
                    action_mask: REMOTE_ACTION_AIM_HOLD,
                    move_x: 0.5,
                    move_y: -0.5,
                    aim_x: 0.8,
                    aim_y: 0.2,
                },
            ],
        );
        assert_eq!(input.capture_local_source(&mut mask, false), None);

        step(&mut input, &[InputEvent::GamepadButtonPressed(2, GamepadButton::B)]);
        assert_eq!(
            input.capture_local_source(&mut mask, false),
            Some(CapturedLocalInput {
                source: PlayerSource::PadButton(GamepadButton::B),
                pad_id: Some(2),
            })
        );

        step(&mut input, &[InputEvent::MouseButtonPressed(MouseButton::Right)]);
        assert_eq!(
            input.capture_local_source(&mut mask, false),
            Some(CapturedLocalInput {
                source: PlayerSource::Mouse(MouseButton::Right),
                pad_id: None,
            })
        );
    }

    #[test]
    fn held_axis_must_return_to_neutral_before_capturing() {
        let mut input = InputHandler::new();
        step(&mut input, &[InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 0.9)]);
        let mut mask = AxisNeutralMask::from_input(&input);

        // Still held past threshold -> ignored.
        step(&mut input, &[InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 0.9)]);
        assert_eq!(input.capture_local_source(&mut mask, true), None);

        // Drops into neutral deadzone -> re-armed, not yet past activation threshold.
        step(&mut input, &[InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 0.1)]);
        assert_eq!(input.capture_local_source(&mut mask, true), None);

        // Pushed again -> captures cleanly.
        step(&mut input, &[InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 0.8)]);
        assert_eq!(
            input.capture_local_source(&mut mask, true),
            Some(CapturedLocalInput {
                source: PlayerSource::PadAxis(GamepadAxis::LeftStickX, AxisDirection::Positive),
                pad_id: Some(0),
            })
        );
    }

    #[test]
    fn trigger_preference_selects_analog_axis_for_movement_and_button_for_digital_actions() {
        let mut input = InputHandler::new();
        let mut mask = AxisNeutralMask::default();
        step(
            &mut input,
            &[
                InputEvent::GamepadButtonPressed(1, GamepadButton::RightTrigger),
                InputEvent::GamepadAxisUpdated(1, GamepadAxis::RightTrigger, 0.9),
            ],
        );
        assert_eq!(
            input.capture_local_source(&mut mask, true),
            Some(CapturedLocalInput {
                source: PlayerSource::PadAxis(GamepadAxis::RightTrigger, AxisDirection::Positive),
                pad_id: Some(1),
            })
        );
        assert_eq!(
            input.capture_local_source(&mut mask, false),
            Some(CapturedLocalInput {
                source: PlayerSource::PadButton(GamepadButton::RightTrigger),
                pad_id: Some(1),
            })
        );
    }

    #[test]
    fn partially_held_trigger_blocks_both_analog_and_digital_trigger_aliases_until_neutral() {
        let mut input = InputHandler::new();
        step(&mut input, &[InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightTrigger, 0.4)]);
        let mut mask = AxisNeutralMask::from_input(&input);

        // Squeezing further produces both digital RT button press and high axis value -> must stay blocked.
        step(
            &mut input,
            &[
                InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightTrigger, 0.9),
                InputEvent::GamepadButtonPressed(0, GamepadButton::RightTrigger),
            ],
        );
        assert_eq!(input.capture_local_source(&mut mask, true), None);
        assert_eq!(input.capture_local_source(&mut mask, false), None);

        // Release to neutral -> re-arms cleanly.
        step(
            &mut input,
            &[
                InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightTrigger, 0.0),
                InputEvent::GamepadButtonReleased(0, GamepadButton::RightTrigger),
            ],
        );
        assert_eq!(input.capture_local_source(&mut mask, true), None);

        // Fresh squeeze captures analog trigger when prefer_analog_triggers = true.
        step(
            &mut input,
            &[
                InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightTrigger, 0.85),
                InputEvent::GamepadButtonPressed(0, GamepadButton::RightTrigger),
            ],
        );
        assert_eq!(
            input.capture_local_source(&mut mask, true),
            Some(CapturedLocalInput {
                source: PlayerSource::PadAxis(GamepadAxis::RightTrigger, AxisDirection::Positive),
                pad_id: Some(0),
            })
        );
    }

    #[test]
    fn gradual_trigger_squeeze_still_captures_digital_button_when_digital_preferred() {
        let mut input = InputHandler::new();
        let mut mask = AxisNeutralMask::default();
        // Frame 1: raw squeeze crosses axis threshold (0.6) BEFORE digital press arrives at 0.75.
        step(&mut input, &[InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightTrigger, 0.6)]);
        assert_eq!(
            input.capture_local_source(&mut mask, false),
            Some(CapturedLocalInput {
                source: PlayerSource::PadButton(GamepadButton::RightTrigger),
                pad_id: Some(0),
            }),
            "slow trigger squeeze must still capture digital PadButton for digital actions"
        );
        // Same axis value captures analog PadAxis when analog is preferred (movement actions).
        assert_eq!(
            input.capture_local_source(&mut mask, true),
            Some(CapturedLocalInput {
                source: PlayerSource::PadAxis(GamepadAxis::RightTrigger, AxisDirection::Positive),
                pad_id: Some(0),
            })
        );

        // Verify the captured PadButton(RightTrigger) activates gameplay actions even when
        // the controller emits ONLY GamepadAxisUpdated events (no digital button event).
        let mut settings = crate::player::InputSettings::default_two_player();
        settings
            .rebind_with_swap(
                PlayerId::P1,
                crate::input_mapping::GameAction::Action1,
                PlayerSource::PadButton(GamepadButton::RightTrigger),
            )
            .expect("bind captured RT button");
        step(&mut input, &[InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightTrigger, 0.0)]);
        assert!(!settings.is_active(PlayerId::P1, crate::input_mapping::GameAction::Action1, &input));

        step(&mut input, &[InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightTrigger, 0.6)]);
        assert!(
            settings.is_active(PlayerId::P1, crate::input_mapping::GameAction::Action1, &input),
            "axis-only trigger squeeze must activate captured PadButton(RightTrigger)"
        );
        assert!(
            settings.just_activated(PlayerId::P1, crate::input_mapping::GameAction::Action1, &input),
            "axis-only trigger squeeze must fire just_activated once"
        );
        // Subsequent synthesized digital button press on the next frame must NOT double-fire.
        step(
            &mut input,
            &[
                InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightTrigger, 0.9),
                InputEvent::GamepadButtonPressed(0, GamepadButton::RightTrigger),
            ],
        );
        assert!(settings.is_active(PlayerId::P1, crate::input_mapping::GameAction::Action1, &input));
        assert!(
            !settings.just_activated(PlayerId::P1, crate::input_mapping::GameAction::Action1, &input),
            "subsequent digital button event must not emit a duplicate activation edge"
        );

        // Ordinary non-trigger buttons preserve full ButtonTracker release+repress
        // edge semantics within one frame (never suppressed by trigger alias dedup).
        let a_source = crate::input_mapping::InputSource::Gamepad(0, GamepadButton::A);
        step(&mut input, &[InputEvent::GamepadButtonPressed(0, GamepadButton::A)]);
        assert!(input.is_source_just_pressed(&a_source));
        step(
            &mut input,
            &[
                InputEvent::GamepadButtonReleased(0, GamepadButton::A),
                InputEvent::GamepadButtonPressed(0, GamepadButton::A),
            ],
        );
        assert!(
            input.is_source_just_released(&a_source),
            "ordinary button release within one frame stays visible"
        );
        assert!(
            input.is_source_just_pressed(&a_source),
            "ordinary button repress within one frame stays visible"
        );

        // Digital-only triggers also preserve within-frame release+repress edges.
        let rt_source = crate::input_mapping::InputSource::Gamepad(1, GamepadButton::RightTrigger);
        step(&mut input, &[InputEvent::GamepadButtonPressed(1, GamepadButton::RightTrigger)]);
        assert!(input.is_source_just_pressed(&rt_source));
        step(
            &mut input,
            &[
                InputEvent::GamepadButtonReleased(1, GamepadButton::RightTrigger),
                InputEvent::GamepadButtonPressed(1, GamepadButton::RightTrigger),
            ],
        );
        assert!(
            input.is_source_just_released(&rt_source),
            "digital trigger release within one frame stays visible"
        );
        assert!(
            input.is_source_just_pressed(&rt_source),
            "digital trigger repress within one frame stays visible"
        );

        // Dual-event triggers (both digital button and analog axis) also preserve
        // within-frame full release+repress cycles without losing either edge.
        let dual_rt = crate::input_mapping::InputSource::Gamepad(2, GamepadButton::RightTrigger);
        step(
            &mut input,
            &[
                InputEvent::GamepadAxisUpdated(2, GamepadAxis::RightTrigger, 0.9),
                InputEvent::GamepadButtonPressed(2, GamepadButton::RightTrigger),
            ],
        );
        assert!(input.is_source_just_pressed(&dual_rt));
        step(
            &mut input,
            &[
                InputEvent::GamepadButtonReleased(2, GamepadButton::RightTrigger),
                InputEvent::GamepadAxisUpdated(2, GamepadAxis::RightTrigger, 0.0),
                InputEvent::GamepadAxisUpdated(2, GamepadAxis::RightTrigger, 0.9),
                InputEvent::GamepadButtonPressed(2, GamepadButton::RightTrigger),
            ],
        );
        assert!(
            input.is_source_just_released(&dual_rt),
            "dual-event trigger full release within one frame stays visible"
        );
        assert!(
            input.is_source_just_pressed(&dual_rt),
            "dual-event trigger repress within one frame stays visible"
        );
    }

    #[test]
    fn capture_local_source_accepts_extra_mouse_buttons_while_ignoring_left() {
        let mut input = InputHandler::new();
        let mut mask = AxisNeutralMask::default();
        step(
            &mut input,
            &[
                InputEvent::MouseButtonPressed(MouseButton::Left),
                InputEvent::MouseButtonPressed(MouseButton::Other(6)),
            ],
        );
        assert_eq!(
            input.capture_local_source(&mut mask, false),
            Some(CapturedLocalInput {
                source: PlayerSource::Mouse(MouseButton::Other(6)),
                pad_id: None,
            })
        );
    }
}
