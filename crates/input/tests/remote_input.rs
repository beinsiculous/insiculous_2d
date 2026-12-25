//! Integration tests for remote player input overlay, edge semantics,
//! multi-player slot expansion, focus-loss isolation, and timeout auto-release.

use input::prelude::*;

fn step_frame(input: &mut InputHandler, events: &[InputEvent], delta_seconds: f32) {
    for event in events {
        input.queue_event(event.clone());
    }
    input.process_queued_events();
    input.advance_remote_timeouts(delta_seconds);
}

#[test]
fn test_remote_player_actions_and_edges_fire_once_per_press() {
    let settings = InputSettings::default_two_player();
    let mut input = InputHandler::new();

    step_frame(
        &mut input,
        &[InputEvent::RemotePlayerUpdated {
            player: PlayerId::P2,
            action_mask: REMOTE_ACTION_MOVE_UP | REMOTE_ACTION_1,
            move_x: 0.0,
            move_y: 0.0,
        }],
        0.016,
    );
    assert!(settings.is_active(PlayerId::P2, GameAction::MoveUp, &input));
    assert!(settings.just_activated(PlayerId::P2, GameAction::MoveUp, &input));
    assert!(settings.just_activated(PlayerId::P2, GameAction::Action1, &input));
    assert!(!settings.is_active(PlayerId::P1, GameAction::MoveUp, &input));
    assert!(input.any_just_pressed());
    input.end_frame();

    // Holding the same action on the next frame stays active without re-firing the edge.
    step_frame(
        &mut input,
        &[InputEvent::RemotePlayerUpdated {
            player: PlayerId::P2,
            action_mask: REMOTE_ACTION_MOVE_UP | REMOTE_ACTION_1,
            move_x: 0.0,
            move_y: 0.0,
        }],
        0.016,
    );
    assert!(settings.is_active(PlayerId::P2, GameAction::MoveUp, &input));
    assert!(!settings.just_activated(PlayerId::P2, GameAction::MoveUp, &input));
    assert!(!settings.just_activated(PlayerId::P2, GameAction::Action1, &input));
    assert!(!input.any_just_pressed());
    input.end_frame();

    // Releasing clears active state; pressing again fires a fresh edge.
    step_frame(
        &mut input,
        &[InputEvent::RemotePlayerUpdated {
            player: PlayerId::P2,
            action_mask: 0,
            move_x: 0.0,
            move_y: 0.0,
        }],
        0.016,
    );
    assert!(!settings.is_active(PlayerId::P2, GameAction::Action1, &input));
    input.end_frame();

    step_frame(
        &mut input,
        &[InputEvent::RemotePlayerUpdated {
            player: PlayerId::P2,
            action_mask: REMOTE_ACTION_1,
            move_x: 0.0,
            move_y: 0.0,
        }],
        0.016,
    );
    assert!(settings.just_activated(PlayerId::P2, GameAction::Action1, &input));
}

#[test]
fn test_strict_edge_suppresses_retrigger_across_local_and_remote_sources() {
    let settings = InputSettings::default_two_player();
    let mut input = InputHandler::new();

    // Local P1 holds W first.
    step_frame(&mut input, &[InputEvent::KeyPressed(KeyCode::KeyW)], 0.016);
    assert!(settings.just_activated(PlayerId::P1, GameAction::MoveUp, &input));
    input.end_frame();

    // Remote P1 activates MoveUp while local W is still held: must not re-fire edge.
    step_frame(
        &mut input,
        &[InputEvent::RemotePlayerUpdated {
            player: PlayerId::P1,
            action_mask: REMOTE_ACTION_MOVE_UP,
            move_x: 0.0,
            move_y: 0.0,
        }],
        0.016,
    );
    assert!(settings.is_active(PlayerId::P1, GameAction::MoveUp, &input));
    assert!(!settings.just_activated(PlayerId::P1, GameAction::MoveUp, &input));
    input.end_frame();

    // Local W releases while remote MoveUp stays held: action stays active seamlessly.
    step_frame(&mut input, &[InputEvent::KeyReleased(KeyCode::KeyW)], 0.016);
    assert!(settings.is_active(PlayerId::P1, GameAction::MoveUp, &input));
    assert!(!settings.just_activated(PlayerId::P1, GameAction::MoveUp, &input));
}

#[test]
fn test_remote_movement_merges_digital_analog_and_sanitizes_untrusted_floats() {
    let settings = InputSettings::default_two_player();
    let mut input = InputHandler::new();

    // Pure analog stick from remote controller preserves fractional magnitude.
    step_frame(
        &mut input,
        &[InputEvent::RemotePlayerUpdated {
            player: PlayerId::P2,
            action_mask: 0,
            move_x: -0.4,
            move_y: 0.75,
        }],
        0.016,
    );
    assert!((settings.move_x(PlayerId::P2, &input) - (-0.4)).abs() < 1e-6);
    assert!((settings.move_y(PlayerId::P2, &input) - 0.75).abs() < 1e-6);
    input.end_frame();

    // Non-finite values become 0.0 and out-of-range values clamp to -1.0..=1.0.
    step_frame(
        &mut input,
        &[InputEvent::RemotePlayerUpdated {
            player: PlayerId::P2,
            action_mask: REMOTE_ACTION_MOVE_UP | 0xFFFF_0000,
            move_x: f32::NAN,
            move_y: f32::INFINITY,
        }],
        0.016,
    );
    assert_eq!(settings.move_x(PlayerId::P2, &input), 0.0);
    assert_eq!(settings.move_y(PlayerId::P2, &input), 1.0);
    assert_eq!(
        input
            .remote_players()
            .player(PlayerId::P2)
            .expect("P2 remote seat exists")
            .action_mask(),
        REMOTE_ACTION_MOVE_UP
    );
    input.end_frame();

    // Out-of-bounds finite values clamp cleanly.
    step_frame(
        &mut input,
        &[InputEvent::RemotePlayerUpdated {
            player: PlayerId::P2,
            action_mask: 0,
            move_x: 9.0,
            move_y: -4.0,
        }],
        0.016,
    );
    assert_eq!(settings.move_x(PlayerId::P2, &input), 1.0);
    assert_eq!(settings.move_y(PlayerId::P2, &input), -1.0);
}

#[test]
fn test_remote_same_sign_digital_and_analog_preserves_analog_granularity() {
    let settings = InputSettings::default_two_player();
    let mut input = InputHandler::new();

    step_frame(
        &mut input,
        &[InputEvent::RemotePlayerUpdated {
            player: PlayerId::P2,
            action_mask: REMOTE_ACTION_MOVE_UP | REMOTE_ACTION_MOVE_LEFT,
            move_x: -0.6,
            move_y: 0.6,
        }],
        0.016,
    );
    assert!((settings.move_x(PlayerId::P2, &input) - (-0.6)).abs() < 1e-6);
    assert!((settings.move_y(PlayerId::P2, &input) - 0.6).abs() < 1e-6);
}

#[test]
fn test_remote_analog_stick_crossing_threshold_fires_edge_once_until_rearmed() {
    let mut input = InputHandler::new();

    step_frame(
        &mut input,
        &[InputEvent::RemotePlayerUpdated {
            player: PlayerId::P2,
            action_mask: 0,
            move_x: 0.0,
            move_y: 0.8,
        }],
        0.016,
    );
    let remote_state = input
        .remote_players()
        .player(PlayerId::P2)
        .expect("P2 remote seat exists");
    assert!(remote_state.move_y_just_activated(AxisDirection::Positive, AXIS_ACTIVATION_THRESHOLD));
    assert!(!remote_state.move_y_just_activated(AxisDirection::Negative, AXIS_ACTIVATION_THRESHOLD));
    input.end_frame();

    // Holding stick past threshold does not re-fire the edge.
    step_frame(
        &mut input,
        &[InputEvent::RemotePlayerUpdated {
            player: PlayerId::P2,
            action_mask: 0,
            move_x: 0.0,
            move_y: 0.9,
        }],
        0.016,
    );
    let remote_state = input
        .remote_players()
        .player(PlayerId::P2)
        .expect("P2 remote seat exists");
    assert!(!remote_state.move_y_just_activated(AxisDirection::Positive, AXIS_ACTIVATION_THRESHOLD));
    input.end_frame();

    // Returning below threshold re-arms the next crossing.
    step_frame(
        &mut input,
        &[InputEvent::RemotePlayerUpdated {
            player: PlayerId::P2,
            action_mask: 0,
            move_x: 0.0,
            move_y: 0.1,
        }],
        0.016,
    );
    input.end_frame();

    step_frame(
        &mut input,
        &[InputEvent::RemotePlayerUpdated {
            player: PlayerId::P2,
            action_mask: 0,
            move_x: 0.0,
            move_y: 0.75,
        }],
        0.016,
    );
    let remote_state = input
        .remote_players()
        .player(PlayerId::P2)
        .expect("P2 remote seat exists");
    assert!(remote_state.move_y_just_activated(AxisDirection::Positive, AXIS_ACTIVATION_THRESHOLD));
}

#[test]
fn test_ensure_players_expands_slots_without_dirtying_persisted_bindings() {
    let mut settings = InputSettings::default_two_player();
    assert!(!settings.take_dirty());

    settings.ensure_players(8);
    assert_eq!(settings.player_count(), 8);
    assert!(
        !settings.take_dirty(),
        "expanding slots for remote players must not rewrite persisted local bindings"
    );

    let mut input = InputHandler::new();
    let player_eight = PlayerId(7);
    step_frame(
        &mut input,
        &[InputEvent::RemotePlayerUpdated {
            player: player_eight,
            action_mask: REMOTE_ACTION_MENU,
            move_x: 0.0,
            move_y: 0.0,
        }],
        0.016,
    );
    assert!(settings.is_active(player_eight, GameAction::Menu, &input));
    assert!(settings.just_activated_any(GameAction::Menu, &input));
}

#[test]
fn test_remote_player_beyond_configured_local_slots_still_triggers_queries() {
    let settings = InputSettings::default_two_player();
    let mut input = InputHandler::new();
    let player_five = PlayerId(4);

    step_frame(
        &mut input,
        &[InputEvent::RemotePlayerUpdated {
            player: player_five,
            action_mask: REMOTE_ACTION_MENU | REMOTE_ACTION_MOVE_RIGHT,
            move_x: 0.0,
            move_y: 0.0,
        }],
        0.016,
    );
    assert!(settings.is_active(player_five, GameAction::MoveRight, &input));
    assert_eq!(settings.move_x(player_five, &input), 1.0);
    assert!(settings.just_activated_any(GameAction::Menu, &input));
}

#[test]
fn test_remote_disconnect_and_silence_timeout_auto_release_held_inputs() {
    let settings = InputSettings::default_two_player();
    let mut input = InputHandler::new();

    // Connect P2 holding MoveUp.
    step_frame(
        &mut input,
        &[InputEvent::RemotePlayerUpdated {
            player: PlayerId::P2,
            action_mask: REMOTE_ACTION_MOVE_UP,
            move_x: 0.0,
            move_y: 1.0,
        }],
        0.016,
    );
    assert!(settings.is_active(PlayerId::P2, GameAction::MoveUp, &input));
    input.end_frame();

    // Heartbeat right before timeout keeps the seat alive without re-firing edges.
    step_frame(&mut input, &[], 0.45);
    assert!(settings.is_active(PlayerId::P2, GameAction::MoveUp, &input));
    input.end_frame();

    step_frame(
        &mut input,
        &[InputEvent::RemotePlayerUpdated {
            player: PlayerId::P2,
            action_mask: REMOTE_ACTION_MOVE_UP,
            move_x: 0.0,
            move_y: 1.0,
        }],
        0.2,
    );
    assert!(settings.is_active(PlayerId::P2, GameAction::MoveUp, &input));
    assert!(!settings.just_activated(PlayerId::P2, GameAction::MoveUp, &input));
    input.end_frame();

    // Silence past DEFAULT_REMOTE_INPUT_TIMEOUT_SECONDS (0.5s) drops the seat cleanly.
    step_frame(&mut input, &[], 0.3);
    assert!(settings.is_active(PlayerId::P2, GameAction::MoveUp, &input));
    input.end_frame();

    step_frame(&mut input, &[], 0.25);
    assert!(!settings.is_active(PlayerId::P2, GameAction::MoveUp, &input));
    assert_eq!(settings.move_y(PlayerId::P2, &input), 0.0);
    assert_eq!(input.remote_players().active_player_count(), 0);
    input.end_frame();

    // Explicit clear drops state immediately on the same frame.
    step_frame(
        &mut input,
        &[InputEvent::RemotePlayerUpdated {
            player: PlayerId::P2,
            action_mask: REMOTE_ACTION_1,
            move_x: 0.0,
            move_y: 0.0,
        }],
        0.016,
    );
    assert!(settings.is_active(PlayerId::P2, GameAction::Action1, &input));
    input.end_frame();

    step_frame(&mut input, &[InputEvent::RemotePlayerCleared(PlayerId::P2)], 0.016);
    assert!(!settings.is_active(PlayerId::P2, GameAction::Action1, &input));
    assert!(!settings.just_activated(PlayerId::P2, GameAction::Action1, &input));
}

#[test]
fn test_host_focus_loss_clears_local_devices_but_preserves_remote_controllers() {
    let settings = InputSettings::default_two_player();
    let mut input = InputHandler::new();

    step_frame(
        &mut input,
        &[
            InputEvent::KeyPressed(KeyCode::KeyW),
            InputEvent::RemotePlayerUpdated {
                player: PlayerId::P2,
                action_mask: REMOTE_ACTION_MOVE_DOWN,
                move_x: 0.0,
                move_y: -1.0,
            },
        ],
        0.016,
    );
    assert!(settings.is_active(PlayerId::P1, GameAction::MoveUp, &input));
    assert!(settings.is_active(PlayerId::P2, GameAction::MoveDown, &input));
    input.end_frame();

    step_frame(&mut input, &[InputEvent::FocusLost], 0.016);
    assert!(input.focus_lost());
    assert!(!settings.is_active(PlayerId::P1, GameAction::MoveUp, &input));
    assert!(
        settings.is_active(PlayerId::P2, GameAction::MoveDown, &input),
        "remote players must stay active when the host window loses focus"
    );
    assert_eq!(settings.move_y(PlayerId::P2, &input), -1.0);
}

#[test]
fn a_phone_aims_with_a_games_own_actions_apart_from_its_movement() {
    let aim = [0, 1, 2, 3].map(GameAction::Custom);
    let settings = InputSettings::default_two_player();
    let mut input = InputHandler::new();
    let mut hold = |action_mask| {
        let player = PlayerId::P2;
        step_frame(&mut input, &[InputEvent::RemotePlayerUpdated { player, action_mask, move_x: 0.0, move_y: 0.0 }], 0.016);
        (settings.aim(player, aim, 0.4, &input), settings.move_x(player, &input))
    };
    let [left, right, down, up] = REMOTE_ACTION_CUSTOM;

    assert_eq!(hold(REMOTE_ACTION_MOVE_LEFT | right | up), ((1.0, 1.0), -1.0));
    assert_eq!(hold(left | down), ((-1.0, -1.0), 0.0));
    assert_eq!(hold(REMOTE_ACTION_MOVE_LEFT), ((0.0, 0.0), -1.0));
    assert_eq!(settings.aim(PlayerId::P1, aim, 0.4, &input), (0.0, 0.0));
}

#[test]
fn a_silent_guest_keeps_its_seat_and_a_departed_one_is_timed() {
    let mut input = InputHandler::new();
    let guest = PlayerId(2);
    assert_eq!(input.remote_players().seconds_since_seat_left(guest), None, "no guest ever sat here");

    step_frame(&mut input, &[InputEvent::RemoteSeatsChanged { seat_mask: 0b100 }], 0.016);
    assert!(input.remote_players().seat_just_connected(guest));
    assert!(!input.remote_players().seat_connected(PlayerId::P2), "one seat's bit is that seat's alone");
    input.end_frame();

    // Far past the input timeout, with nothing pressed.
    step_frame(&mut input, &[], 30.0);
    assert!(input.remote_players().seat_connected(guest));
    assert!(!input.remote_players().seat_just_connected(guest), "the edge lasts one frame");
    input.end_frame();

    step_frame(&mut input, &[InputEvent::RemoteSeatsChanged { seat_mask: 0 }], 0.5);
    input.end_frame();
    step_frame(&mut input, &[], 1.5);
    assert!(!input.remote_players().seat_connected(guest));
    assert_eq!(input.remote_players().seconds_since_seat_left(guest), Some(2.0));
}

#[test]
fn a_guest_who_replaces_another_within_one_frame_is_seen_to_arrive() {
    let mut input = InputHandler::new();
    step_frame(&mut input, &[InputEvent::RemoteSeatsChanged { seat_mask: 0b10 }], 0.016);
    input.end_frame();

    let changes = [InputEvent::RemoteSeatsChanged { seat_mask: 0 }, InputEvent::RemoteSeatsChanged { seat_mask: 0b10 }];
    step_frame(&mut input, &changes, 0.016);
    assert!(input.remote_players().seat_just_connected(PlayerId::P2));
    assert_eq!(input.remote_players().seconds_since_seat_left(PlayerId::P2), None);
}

#[test]
fn only_a_press_at_this_machine_counts_as_local() {
    let mut input = InputHandler::new();
    let settings = InputSettings::default_two_player();
    let action_mask = REMOTE_ACTION_1;
    step_frame(
        &mut input,
        &[InputEvent::RemotePlayerUpdated { player: PlayerId::P2, action_mask, move_x: 0.0, move_y: 0.0 }],
        0.016,
    );
    assert!(settings.just_activated_any(GameAction::Action1, &input));
    assert!(!settings.just_activated_locally(GameAction::Action1, &input));
    input.end_frame();

    step_frame(&mut input, &[InputEvent::KeyPressed(KeyCode::Space)], 0.016);
    assert!(settings.just_activated_locally(GameAction::Action1, &input));
}

#[test]
fn guest_membership_belongs_to_one_game_and_keeps_shared_controls() {
    let mut host = InputHandler::new();
    let other = InputHandler::new();
    step_frame(
        &mut host,
        &[
            InputEvent::RemoteSeatsChanged { seat_mask: 0b10 },
            InputEvent::FocusLost,
        ],
        1.0,
    );
    assert!(host.remote_players().seat_connected(PlayerId::P2));
    assert!(host.without_mouse_buttons().remote_players().seat_connected(PlayerId::P2));
    assert!(!host.remote_players().seat_connected(PlayerId::P1));
    assert!(!host.remote_players().seat_connected(PlayerId(2)));
    assert!(!other.remote_players().seat_connected(PlayerId::P2));
    host.end_frame();
    step_frame(
        &mut host,
        &[InputEvent::KeyPressed(KeyCode::ArrowLeft)],
        0.016,
    );
    assert!(InputSettings::default_two_player().is_active(
        PlayerId::P2,
        GameAction::MoveLeft,
        &host
    ));
    step_frame(
        &mut host,
        &[InputEvent::RemoteSeatsChanged { seat_mask: 0 }],
        0.016,
    );
    assert!(!host.remote_players().seat_connected(PlayerId::P2));
}
