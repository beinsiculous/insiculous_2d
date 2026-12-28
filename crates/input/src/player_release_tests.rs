//! Regression tests for diagonal centering, synthetic click ordering, centered-stick
//! digital aim precedence, and disconnected gamepad keyboard takeover edges.

use super::{InputSettings, PlayerId, PlayerSource};
use crate::gamepad::{AxisDirection, GamepadAxis, GamepadButton};
use crate::input_handler::{InputEvent, InputHandler};
use crate::input_mapping::{GameAction, InputMapping};
use crate::remote::REMOTE_ACTION_AIM_HOLD;
use winit::event::{MouseButton, TouchPhase};
use winit::keyboard::KeyCode;

fn frame(input: &mut InputHandler, events: &[InputEvent]) {
    for event in events {
        input.queue_event(event.clone());
    }
    input.process_queued_events();
}

#[test]
fn diagonal_centering_ignores_unbound_axes_and_repeated_aim_axis_samples() {
    let aim_actions = [
        GameAction::Custom(0),
        GameAction::Custom(1),
        GameAction::Custom(2),
        GameAction::Custom(3),
    ];
    let mut settings = InputSettings::default_two_player();
    let p1 = settings.player_mut(PlayerId::P1).expect("P1");
    p1.bind(aim_actions[1], PlayerSource::PadAxis(GamepadAxis::RightStickX, AxisDirection::Positive));
    p1.bind(aim_actions[3], PlayerSource::PadAxis(GamepadAxis::RightStickY, AxisDirection::Positive));

    let prime = |input: &mut InputHandler| {
        frame(input, &[
            InputEvent::GamepadButtonPressed(0, GamepadButton::A),
            InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 0.7),
            InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickY, 0.7),
        ]);
        input.end_frame();
    };

    // Unbound left-stick movement samples interleaved with right-stick centering.
    let mut interleaved = InputHandler::new();
    prime(&mut interleaved);
    frame(&mut interleaved, &[
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 0.0),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 0.2),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickX, 0.4),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickY, 0.0),
        InputEvent::GamepadButtonReleased(0, GamepadButton::A),
    ]);
    assert_eq!(
        settings.combined_hold_release_aim(PlayerId::P1, GameAction::Action1, aim_actions, 0.5, &interleaved),
        Some((0.7, 0.7)),
    );

    // Multi-sample repeated aim-axis monotonic centering into dead zone.
    let mut repeated = InputHandler::new();
    prime(&mut repeated);
    frame(&mut repeated, &[
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 0.3),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 0.0),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickY, 0.2),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickY, 0.0),
        InputEvent::GamepadButtonReleased(0, GamepadButton::A),
    ]);
    assert_eq!(
        settings.combined_hold_release_aim(PlayerId::P1, GameAction::Action1, aim_actions, 0.5, &repeated),
        Some((0.7, 0.7)),
    );
}

#[test]
fn click_at_serial_does_not_cancel_later_physical_mouse_press() {
    let mut input = InputHandler::new();
    frame(&mut input, &[InputEvent::Touch(crate::TouchEvent {
        id: 1,
        phase: TouchPhase::Started,
        position: glam::Vec2::new(10.0, 10.0),
    })]);
    input.end_frame();
    frame(&mut input, &[
        InputEvent::Touch(crate::TouchEvent {
            id: 1,
            phase: TouchPhase::Ended,
            position: glam::Vec2::new(10.0, 10.0),
        }),
        InputEvent::MouseButtonPressed(MouseButton::Left),
    ]);
    input.click_at_serial(1, glam::Vec2::new(10.0, 10.0));
    assert!(input.mouse().is_button_pressed(MouseButton::Left));
    assert!(!input.mouse().is_button_just_released(MouseButton::Left));
}

#[test]
fn centered_aim_stick_lets_held_digital_aim_win_on_release() {
    let aim_actions = [
        GameAction::Custom(0),
        GameAction::Custom(1),
        GameAction::Custom(2),
        GameAction::Custom(3),
    ];
    let mut settings = InputSettings::default_two_player();
    let p1 = settings.player_mut(PlayerId::P1).expect("P1");
    p1.bind(aim_actions[3], PlayerSource::Keyboard(KeyCode::ArrowUp));

    let mut input = InputHandler::new();
    frame(&mut input, &[InputEvent::RemotePlayerAxesUpdated {
        player: PlayerId::P1,
        action_mask: REMOTE_ACTION_AIM_HOLD,
        move_x: 0.0,
        move_y: 0.0,
        aim_x: 1.0,
        aim_y: 0.0,
    }]);
    input.end_frame();

    // Center stick without lifting and hold ArrowUp across two frames.
    frame(&mut input, &[
        InputEvent::RemotePlayerAxesUpdated {
            player: PlayerId::P1,
            action_mask: REMOTE_ACTION_AIM_HOLD,
            move_x: 0.0,
            move_y: 0.0,
            aim_x: 0.0,
            aim_y: 0.0,
        },
        InputEvent::KeyPressed(KeyCode::ArrowUp),
    ]);
    assert_eq!(settings.aim(PlayerId::P1, aim_actions, 0.5, &input), (0.0, 1.0));
    input.end_frame();
    frame(&mut input, &[]);
    assert_eq!(settings.aim(PlayerId::P1, aim_actions, 0.5, &input), (0.0, 1.0));
    input.end_frame();

    // Lift centered stick while ArrowUp remains pressed.
    frame(&mut input, &[InputEvent::RemotePlayerAxesUpdated {
        player: PlayerId::P1,
        action_mask: 0,
        move_x: 0.0,
        move_y: 0.0,
        aim_x: 0.0,
        aim_y: 0.0,
    }]);
    assert_eq!(
        settings.combined_hold_release_aim(PlayerId::P1, GameAction::Action1, aim_actions, 0.5, &input),
        Some((0.0, 1.0)),
    );
    assert_eq!(
        settings.aim_at_serial(PlayerId::P1, 1, aim_actions, 0.5, &input),
        (0.0, 1.0),
    );
}

#[test]
fn gamepad_disconnect_does_not_suppress_same_frame_keyboard_activation() {
    let settings = InputSettings::default_two_player();
    let mapping = InputMapping::with_default_bindings();

    let mut dpad = InputHandler::new();
    frame(&mut dpad, &[InputEvent::GamepadButtonPressed(0, GamepadButton::DPadUp)]);
    dpad.end_frame();
    frame(&mut dpad, &[
        InputEvent::GamepadDisconnected(0),
        InputEvent::KeyPressed(KeyCode::KeyW),
    ]);
    assert!(settings.was_active(PlayerId::P1, GameAction::MoveUp, &dpad));
    assert!(settings.just_activated(PlayerId::P1, GameAction::MoveUp, &dpad));
    assert!(mapping.just_activated(GameAction::MoveUp, &dpad));

    let mut stick = InputHandler::new();
    frame(&mut stick, &[InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickY, 0.8)]);
    stick.end_frame();
    frame(&mut stick, &[
        InputEvent::GamepadDisconnected(0),
        InputEvent::KeyPressed(KeyCode::KeyW),
    ]);
    assert!(settings.was_active(PlayerId::P1, GameAction::MoveUp, &stick));
    assert!(settings.just_activated(PlayerId::P1, GameAction::MoveUp, &stick));
    assert!(mapping.just_activated(GameAction::MoveUp, &stick));
}

#[test]
fn hardware_stick_reversals_before_release_match_batched_and_split_frames() {
    let aim_actions = [
        GameAction::Custom(0),
        GameAction::Custom(1),
        GameAction::Custom(2),
        GameAction::Custom(3),
    ];
    let mut settings = InputSettings::default_two_player();
    let p1 = settings.player_mut(PlayerId::P1).expect("P1");
    p1.bind(aim_actions[0], PlayerSource::PadAxis(GamepadAxis::RightStickX, AxisDirection::Negative));
    p1.bind(aim_actions[1], PlayerSource::PadAxis(GamepadAxis::RightStickX, AxisDirection::Positive));
    p1.bind(aim_actions[2], PlayerSource::PadAxis(GamepadAxis::RightStickY, AxisDirection::Negative));
    p1.bind(aim_actions[3], PlayerSource::PadAxis(GamepadAxis::RightStickY, AxisDirection::Positive));

    let prime_right = |input: &mut InputHandler| {
        frame(input, &[
            InputEvent::GamepadButtonPressed(0, GamepadButton::A),
            InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 1.0),
        ]);
        input.end_frame();
    };

    // Single-step reversal: (1.0, 0.0) -> -0.9 -> 0.0 -> release.
    let mut batched = InputHandler::new();
    prime_right(&mut batched);
    frame(&mut batched, &[
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, -0.9),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 0.0),
        InputEvent::GamepadButtonReleased(0, GamepadButton::A),
    ]);
    assert_eq!(
        settings.combined_hold_release_aim(PlayerId::P1, GameAction::Action1, aim_actions, 0.5, &batched),
        Some((-0.9, 0.0)),
    );

    let mut split = InputHandler::new();
    prime_right(&mut split);
    frame(&mut split, &[InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, -0.9)]);
    split.end_frame();
    frame(&mut split, &[
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 0.0),
        InputEvent::GamepadButtonReleased(0, GamepadButton::A),
    ]);
    assert_eq!(
        settings.combined_hold_release_aim(PlayerId::P1, GameAction::Action1, aim_actions, 0.5, &split),
        Some((-0.9, 0.0)),
    );

    // Multi-step reversal: (1.0, 0.0) -> 0.6 -> -0.6 -> 0.0 -> release.
    let mut multistep = InputHandler::new();
    prime_right(&mut multistep);
    frame(&mut multistep, &[
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 0.6),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, -0.6),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 0.0),
        InputEvent::GamepadButtonReleased(0, GamepadButton::A),
    ]);
    assert_eq!(
        settings.combined_hold_release_aim(PlayerId::P1, GameAction::Action1, aim_actions, 0.5, &multistep),
        Some((-0.6, 0.0)),
    );

    // Diagonal reversal: (0.7, 0.7) -> (-0.6, 0.6) -> (0.0, 0.0) -> release.
    let mut diagonal = InputHandler::new();
    frame(&mut diagonal, &[
        InputEvent::GamepadButtonPressed(0, GamepadButton::A),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 0.7),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickY, 0.7),
    ]);
    diagonal.end_frame();
    frame(&mut diagonal, &[
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, -0.6),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickY, 0.6),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 0.0),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickY, 0.0),
        InputEvent::GamepadButtonReleased(0, GamepadButton::A),
    ]);
    assert_eq!(
        settings.combined_hold_release_aim(PlayerId::P1, GameAction::Action1, aim_actions, 0.5, &diagonal),
        Some((-0.6, 0.6)),
    );
}

#[test]
fn centered_release_replay_preserves_digital_aim_and_retains_gesture_without_it() {
    let aim_actions = [
        GameAction::Custom(0),
        GameAction::Custom(1),
        GameAction::Custom(2),
        GameAction::Custom(3),
    ];
    let aim_up_bit = crate::remote::REMOTE_ACTION_CUSTOM[3];
    let mut settings = InputSettings::default_two_player();

    // Remote digital AIM_UP wins across centered release replay.
    let mut remote_digital = InputHandler::new();
    frame(&mut remote_digital, &[
        InputEvent::RemotePlayerAxesUpdated {
            player: PlayerId::P2,
            action_mask: aim_up_bit | REMOTE_ACTION_AIM_HOLD,
            move_x: 0.0,
            move_y: 0.0,
            aim_x: 1.0,
            aim_y: 0.0,
        },
        InputEvent::RemotePlayerAxesUpdated {
            player: PlayerId::P2,
            action_mask: aim_up_bit | REMOTE_ACTION_AIM_HOLD,
            move_x: 0.0,
            move_y: 0.0,
            aim_x: 0.0,
            aim_y: 0.0,
        },
        InputEvent::RemotePlayerAxesUpdated {
            player: PlayerId::P2,
            action_mask: aim_up_bit,
            move_x: 0.0,
            move_y: 0.0,
            aim_x: 0.0,
            aim_y: 0.0,
        },
    ]);
    assert_eq!(
        settings.combined_hold_release_aim(PlayerId::P2, GameAction::Action1, aim_actions, 0.5, &remote_digital),
        Some((0.0, 1.0)),
    );
    assert_eq!(
        remote_digital
            .remote_players()
            .player(PlayerId::P2)
            .expect("P2")
            .combined_hold_release_aim(GameAction::Action1, aim_actions),
        Some((0.0, 1.0)),
    );

    // Local ArrowUp wins across centered release replay.
    settings
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(aim_actions[3], PlayerSource::Keyboard(KeyCode::ArrowUp));
    let mut local_digital = InputHandler::new();
    frame(&mut local_digital, &[
        InputEvent::KeyPressed(KeyCode::ArrowUp),
        InputEvent::RemotePlayerAxesUpdated {
            player: PlayerId::P1,
            action_mask: REMOTE_ACTION_AIM_HOLD,
            move_x: 0.0,
            move_y: 0.0,
            aim_x: 1.0,
            aim_y: 0.0,
        },
        InputEvent::RemotePlayerAxesUpdated {
            player: PlayerId::P1,
            action_mask: REMOTE_ACTION_AIM_HOLD,
            move_x: 0.0,
            move_y: 0.0,
            aim_x: 0.0,
            aim_y: 0.0,
        },
        InputEvent::RemotePlayerAxesUpdated {
            player: PlayerId::P1,
            action_mask: 0,
            move_x: 0.0,
            move_y: 0.0,
            aim_x: 0.0,
            aim_y: 0.0,
        },
    ]);
    assert_eq!(
        settings.combined_hold_release_aim(PlayerId::P1, GameAction::Action1, aim_actions, 0.5, &local_digital),
        Some((0.0, 1.0)),
    );

    // Without digital aim held, the retained gesture direction survives the centering step.
    let mut no_digital = InputHandler::new();
    frame(&mut no_digital, &[
        InputEvent::RemotePlayerAxesUpdated {
            player: PlayerId::P2,
            action_mask: REMOTE_ACTION_AIM_HOLD,
            move_x: 0.0,
            move_y: 0.0,
            aim_x: 1.0,
            aim_y: 0.0,
        },
        InputEvent::RemotePlayerAxesUpdated {
            player: PlayerId::P2,
            action_mask: REMOTE_ACTION_AIM_HOLD,
            move_x: 0.0,
            move_y: 0.0,
            aim_x: 0.0,
            aim_y: 0.0,
        },
        InputEvent::RemotePlayerAxesUpdated {
            player: PlayerId::P2,
            action_mask: 0,
            move_x: 0.0,
            move_y: 0.0,
            aim_x: 0.0,
            aim_y: 0.0,
        },
    ]);
    assert_eq!(
        settings.combined_hold_release_aim(PlayerId::P2, GameAction::Action1, aim_actions, 0.5, &no_digital),
        Some((1.0, 0.0)),
    );
    assert_eq!(
        no_digital
            .remote_players()
            .player(PlayerId::P2)
            .expect("P2")
            .combined_hold_release_aim(GameAction::Action1, aim_actions),
        Some((1.0, 0.0)),
    );
}

#[test]
fn losing_focus_interrupts_only_local_controls_that_were_held() {
    let players = InputSettings::default_two_player();
    let mut input = InputHandler::new();
    let remote = |action_mask| InputEvent::RemotePlayerUpdated {
        player: PlayerId::P2, action_mask, move_x: 0.0, move_y: 0.0,
    };
    frame(&mut input, &[InputEvent::KeyPressed(KeyCode::Space), remote(crate::REMOTE_ACTION_1)]);
    input.end_frame();
    frame(&mut input, &[InputEvent::FocusLost, remote(0)]);
    assert!(players.hold_interrupted(PlayerId::P1, GameAction::Action1, &input));
    assert!(!players.hold_interrupted(PlayerId::P1, GameAction::Action2, &input));
    assert!(!players.hold_interrupted(PlayerId::P2, GameAction::Action1, &input));
}

#[test]
fn a_cancelled_grip_preserves_a_held_direction_without_a_second_edge() {
    let players = InputSettings::default_two_player();
    let mut input = InputHandler::new();
    let remote = |grip| InputEvent::RemotePlayerUpdated {
        player: PlayerId::P2, action_mask: crate::REMOTE_ACTION_MOVE_LEFT | grip, move_x: 0.0, move_y: 0.0,
    };
    frame(&mut input, &[remote(REMOTE_ACTION_AIM_HOLD)]);
    input.end_frame();
    frame(&mut input, &[InputEvent::RemoteGripCancelled(PlayerId::P2), remote(0)]);
    assert!(players.hold_interrupted(PlayerId::P2, GameAction::Action1, &input));
    assert!(players.is_active(PlayerId::P2, GameAction::MoveLeft, &input));
    assert!(!players.just_activated(PlayerId::P2, GameAction::MoveLeft, &input));
    input.end_frame();
    assert!(!players.hold_interrupted(PlayerId::P2, GameAction::Action1, &input));
}

#[test]
fn covering_after_update_delivers_one_interruption_next_frame() {
    let players = InputSettings::default_two_player();
    let mut input = InputHandler::new();
    input.hold_touch_controls(REMOTE_ACTION_AIM_HOLD);
    input.retire_touches_after_update();
    input.end_frame();
    assert!(players.hold_interrupted(PlayerId::P1, GameAction::Action1, &input));
    input.end_frame();
    assert!(!players.hold_interrupted(PlayerId::P1, GameAction::Action1, &input));
}

#[test]
fn a_center_and_new_key_before_lift_in_one_batch_override_analog_history() {
    let mut players = InputSettings::default_two_player();
    let actions = [0, 1, 2, 3].map(GameAction::Custom);
    let player = PlayerId::P1;
    players.player_mut(player).unwrap().bind(actions[3], PlayerSource::Keyboard(KeyCode::ArrowUp));
    let mut input = InputHandler::new();
    let stick = |action_mask, aim_x| InputEvent::RemotePlayerAxesUpdated {
        player, action_mask, move_x: 0.0, move_y: 0.0, aim_x, aim_y: 0.0,
    };
    frame(&mut input, &[stick(REMOTE_ACTION_AIM_HOLD, 1.0)]);
    input.end_frame();
    frame(&mut input, &[
        stick(REMOTE_ACTION_AIM_HOLD, 0.0), InputEvent::KeyPressed(KeyCode::ArrowUp), stick(0, 0.0),
    ]);
    assert_eq!(players.release_aim(player, &input), Some((1.0, 0.0)));
    assert_eq!(players.fresh_release_aim(player, actions, 0.2, &input), Some((0.0, 1.0)));
}
