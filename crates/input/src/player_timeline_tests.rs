//! Cross-device timeline tests for hardware gamepad axes, disconnects, and release ordering.

use super::{InputSettings, PlayerId, PlayerSource};
use crate::gamepad::{AxisDirection, GamepadAxis, GamepadButton};
use crate::input_handler::{InputEvent, InputHandler};
use crate::input_mapping::GameAction;
use crate::remote::REMOTE_ACTION_AIM_HOLD;
use winit::keyboard::KeyCode;

fn frame(input: &mut InputHandler, events: &[InputEvent]) {
    for event in events {
        input.queue_event(event.clone());
    }
    input.process_queued_events();
}

#[test]
fn gamepad_right_stick_aim_at_activation_respects_event_order() {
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

    // Press A while aiming right, then deflect right stick upward within one frame.
    let mut press_first = InputHandler::new();
    frame(&mut press_first, &[InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 1.0)]);
    press_first.end_frame();
    frame(&mut press_first, &[
        InputEvent::GamepadButtonPressed(0, GamepadButton::A),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 0.0),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickY, 1.0),
    ]);
    assert_eq!(
        settings.aim_at_activation(PlayerId::P1, GameAction::Action1, aim_actions, 0.5, &press_first),
        (1.0, 0.0),
    );

    // Deflect right stick upward before pressing A within one frame.
    let mut stick_first = InputHandler::new();
    frame(&mut stick_first, &[InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 1.0)]);
    stick_first.end_frame();
    frame(&mut stick_first, &[
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 0.0),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickY, 1.0),
        InputEvent::GamepadButtonPressed(0, GamepadButton::A),
    ]);
    assert_eq!(
        settings.aim_at_activation(PlayerId::P1, GameAction::Action1, aim_actions, 0.5, &stick_first),
        (0.0, 1.0),
    );
}

#[test]
fn gamepad_disconnect_preserves_continuity_before_or_after_overlapping_handoff() {
    let settings = InputSettings::default_two_player();
    let axes = |action_mask, aim_x, aim_y| InputEvent::RemotePlayerAxesUpdated {
        player: PlayerId::P1,
        action_mask,
        move_x: 0.0,
        move_y: 0.0,
        aim_x,
        aim_y,
    };

    // Disconnect after Space takes over keeps the bridged stick-to-Space handoff continuous.
    let mut after = InputHandler::new();
    frame(&mut after, &[
        InputEvent::GamepadButtonPressed(0, GamepadButton::A),
        axes(REMOTE_ACTION_AIM_HOLD, 1.0, 0.0),
    ]);
    after.end_frame();
    frame(&mut after, &[
        axes(0, 0.0, 0.0),
        InputEvent::KeyPressed(KeyCode::Space),
        InputEvent::GamepadDisconnected(0),
    ]);
    assert!(settings.was_active(PlayerId::P1, GameAction::Action1, &after));
    assert!(settings.is_combined_hold_continuous(PlayerId::P1, GameAction::Action1, &after));

    // Disconnect before Space presses leaves a real gap while keeping frame-start state visible.
    let mut before = InputHandler::new();
    frame(&mut before, &[
        InputEvent::GamepadButtonPressed(0, GamepadButton::A),
        axes(REMOTE_ACTION_AIM_HOLD, 1.0, 0.0),
    ]);
    before.end_frame();
    frame(&mut before, &[
        axes(0, 0.0, 0.0),
        InputEvent::GamepadDisconnected(0),
        InputEvent::KeyPressed(KeyCode::Space),
    ]);
    assert!(settings.was_active(PlayerId::P1, GameAction::Action1, &before));
    assert!(!settings.is_combined_hold_continuous(PlayerId::P1, GameAction::Action1, &before));
}

#[test]
fn was_activated_before_aim_release_orders_action_and_stick_lift() {
    let settings = InputSettings::default_two_player();
    let axes = |action_mask, aim_x, aim_y| InputEvent::RemotePlayerAxesUpdated {
        player: PlayerId::P1,
        action_mask,
        move_x: 0.0,
        move_y: 0.0,
        aim_x,
        aim_y,
    };

    let mut press_before = InputHandler::new();
    frame(&mut press_before, &[axes(REMOTE_ACTION_AIM_HOLD, 1.0, 0.0)]);
    press_before.end_frame();
    frame(&mut press_before, &[
        InputEvent::KeyPressed(KeyCode::Space),
        axes(REMOTE_ACTION_AIM_HOLD, 0.0, 1.0),
        axes(0, 0.0, 0.0),
    ]);
    assert!(settings.was_activated_before_aim_release(PlayerId::P1, GameAction::Action1, &press_before));

    let mut release_before = InputHandler::new();
    frame(&mut release_before, &[axes(REMOTE_ACTION_AIM_HOLD, 1.0, 0.0)]);
    release_before.end_frame();
    frame(&mut release_before, &[
        axes(REMOTE_ACTION_AIM_HOLD, 0.0, 1.0),
        axes(0, 0.0, 0.0),
        InputEvent::KeyPressed(KeyCode::Space),
    ]);
    assert!(!settings.was_activated_before_aim_release(PlayerId::P1, GameAction::Action1, &release_before));
}

#[test]
fn combined_hold_release_aim_tracks_hardware_and_digital_aim_before_release() {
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
    p1.bind(aim_actions[3], PlayerSource::Keyboard(KeyCode::ArrowUp));

    // Hardware stick: [release A, rotate RightStickY +1, press A] keeps +X at release.
    let mut release_first = InputHandler::new();
    frame(&mut release_first, &[
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 1.0),
        InputEvent::GamepadButtonPressed(0, GamepadButton::A),
    ]);
    release_first.end_frame();
    frame(&mut release_first, &[
        InputEvent::GamepadButtonReleased(0, GamepadButton::A),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 0.0),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickY, 1.0),
        InputEvent::GamepadButtonPressed(0, GamepadButton::A),
    ]);
    assert_eq!(
        settings.combined_hold_release_aim(PlayerId::P1, GameAction::Action1, aim_actions, 0.5, &release_first),
        Some((1.0, 0.0)),
    );

    // Hardware stick: [rotate RightStickY +1, release A, press A] uses +Y at release.
    let mut rotate_first = InputHandler::new();
    frame(&mut rotate_first, &[
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 1.0),
        InputEvent::GamepadButtonPressed(0, GamepadButton::A),
    ]);
    rotate_first.end_frame();
    frame(&mut rotate_first, &[
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 0.0),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickY, 1.0),
        InputEvent::GamepadButtonReleased(0, GamepadButton::A),
        InputEvent::GamepadButtonPressed(0, GamepadButton::A),
    ]);
    assert_eq!(
        settings.combined_hold_release_aim(PlayerId::P1, GameAction::Action1, aim_actions, 0.5, &rotate_first),
        Some((0.0, 1.0)),
    );

    // Keyboard digital aim: [release Space, press ArrowUp, press Space] returns None (not post-release +Y).
    let mut key_release_first = InputHandler::new();
    frame(&mut key_release_first, &[InputEvent::KeyPressed(KeyCode::Space)]);
    key_release_first.end_frame();
    frame(&mut key_release_first, &[
        InputEvent::KeyReleased(KeyCode::Space),
        InputEvent::KeyPressed(KeyCode::ArrowUp),
        InputEvent::KeyPressed(KeyCode::Space),
    ]);
    assert_eq!(
        settings.combined_hold_release_aim(PlayerId::P1, GameAction::Action1, aim_actions, 0.5, &key_release_first),
        None,
    );

    // Keyboard digital aim: [press ArrowUp, release Space, press Space] returns +Y.
    let mut key_aim_first = InputHandler::new();
    frame(&mut key_aim_first, &[InputEvent::KeyPressed(KeyCode::Space)]);
    key_aim_first.end_frame();
    frame(&mut key_aim_first, &[
        InputEvent::KeyPressed(KeyCode::ArrowUp),
        InputEvent::KeyReleased(KeyCode::Space),
        InputEvent::KeyPressed(KeyCode::Space),
    ]);
    assert_eq!(
        settings.combined_hold_release_aim(PlayerId::P1, GameAction::Action1, aim_actions, 0.5, &key_aim_first),
        Some((0.0, 1.0)),
    );

    // Releasing one key of a diagonal chord before releasing hold preserves the diagonal.
    p1_rebind_left(&mut settings, aim_actions[0]);
    let mut diagonal_release = InputHandler::new();
    frame(&mut diagonal_release, &[
        InputEvent::KeyPressed(KeyCode::Space),
        InputEvent::KeyPressed(KeyCode::ArrowLeft),
        InputEvent::KeyPressed(KeyCode::ArrowUp),
    ]);
    diagonal_release.end_frame();
    frame(&mut diagonal_release, &[
        InputEvent::KeyReleased(KeyCode::ArrowLeft),
        InputEvent::KeyReleased(KeyCode::ArrowUp),
        InputEvent::KeyReleased(KeyCode::Space),
    ]);
    assert_eq!(
        settings.combined_hold_release_aim(PlayerId::P1, GameAction::Action1, aim_actions, 0.5, &diagonal_release),
        Some((-1.0, 1.0)),
    );

    // Releasing one key of a diagonal chord while keeping the other held throws along the remaining key.
    let mut narrowed_release = InputHandler::new();
    frame(&mut narrowed_release, &[
        InputEvent::KeyPressed(KeyCode::Space),
        InputEvent::KeyPressed(KeyCode::ArrowLeft),
        InputEvent::KeyPressed(KeyCode::ArrowUp),
    ]);
    narrowed_release.end_frame();
    frame(&mut narrowed_release, &[
        InputEvent::KeyReleased(KeyCode::ArrowLeft),
        InputEvent::KeyReleased(KeyCode::Space),
    ]);
    assert_eq!(
        settings.combined_hold_release_aim(PlayerId::P1, GameAction::Action1, aim_actions, 0.5, &narrowed_release),
        Some((0.0, 1.0)),
    );

    // Same narrowing rule on RemotePlayerState D-pad bits.
    let [aim_left, _, _, aim_up] = crate::remote::REMOTE_ACTION_CUSTOM;
    let mut remote_narrowed = InputHandler::new();
    frame(&mut remote_narrowed, &[InputEvent::RemotePlayerUpdated {
        player: PlayerId::P2,
        action_mask: crate::remote::REMOTE_ACTION_1 | aim_left | aim_up,
        move_x: 0.0,
        move_y: 0.0,
    }]);
    remote_narrowed.end_frame();
    frame(&mut remote_narrowed, &[
        InputEvent::RemotePlayerUpdated {
            player: PlayerId::P2,
            action_mask: crate::remote::REMOTE_ACTION_1 | aim_up,
            move_x: 0.0,
            move_y: 0.0,
        },
        InputEvent::RemotePlayerUpdated {
            player: PlayerId::P2,
            action_mask: aim_up,
            move_x: 0.0,
            move_y: 0.0,
        },
    ]);
    assert_eq!(
        remote_narrowed
            .remote_players()
            .player(PlayerId::P2)
            .expect("P2")
            .combined_hold_release_aim(GameAction::Action1, aim_actions),
        Some((0.0, 1.0)),
    );
}

fn p1_rebind_left(settings: &mut InputSettings, left_action: GameAction) {
    settings
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(left_action, PlayerSource::Keyboard(KeyCode::ArrowLeft));
}

#[test]
fn centering_hardware_stick_before_release_falls_back_to_held_digital_aim() {
    let aim_actions = [
        GameAction::Custom(0),
        GameAction::Custom(1),
        GameAction::Custom(2),
        GameAction::Custom(3),
    ];
    let mut settings = InputSettings::default_two_player();
    settings
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(aim_actions[3], PlayerSource::Keyboard(KeyCode::ArrowUp));
    settings
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(aim_actions[1], PlayerSource::PadAxis(GamepadAxis::RightStickX, crate::AxisDirection::Positive));

    let prime = |input: &mut InputHandler| {
        frame(input, &[
            InputEvent::GamepadButtonPressed(0, GamepadButton::A),
            InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 1.0),
            InputEvent::KeyPressed(KeyCode::ArrowUp),
        ]);
        input.end_frame();
    };

    // Batched: stick centers and A releases in the same frame -> falls back to held ArrowUp.
    let mut batched = InputHandler::new();
    prime(&mut batched);
    frame(&mut batched, &[
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 0.0),
        InputEvent::GamepadButtonReleased(0, GamepadButton::A),
    ]);
    assert_eq!(
        settings.combined_hold_release_aim(PlayerId::P1, GameAction::Action1, aim_actions, 0.5, &batched),
        Some((0.0, 1.0)),
    );

    // Split frame: matches batched evaluation.
    let mut split = InputHandler::new();
    prime(&mut split);
    frame(&mut split, &[InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 0.0)]);
    split.end_frame();
    frame(&mut split, &[InputEvent::GamepadButtonReleased(0, GamepadButton::A)]);
    assert_eq!(
        settings.combined_hold_release_aim(PlayerId::P1, GameAction::Action1, aim_actions, 0.5, &split),
        Some((0.0, 1.0)),
    );

    // Without held digital aim, centering the stick preserves its latched rightward aim.
    let mut no_digital = InputHandler::new();
    frame(&mut no_digital, &[
        InputEvent::GamepadButtonPressed(0, GamepadButton::A),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 1.0),
    ]);
    no_digital.end_frame();
    frame(&mut no_digital, &[
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 0.0),
        InputEvent::GamepadButtonReleased(0, GamepadButton::A),
    ]);
    assert_eq!(
        settings.combined_hold_release_aim(PlayerId::P1, GameAction::Action1, aim_actions, 0.5, &no_digital),
        Some((1.0, 0.0)),
    );

    // Remote stick release while ACTION_1 + digital AIM_UP remain held falls back to digital aim.
    let [_, _, _, aim_up] = crate::remote::REMOTE_ACTION_CUSTOM;
    let mut remote = InputHandler::new();
    frame(&mut remote, &[InputEvent::RemotePlayerAxesUpdated {
        player: PlayerId::P2,
        action_mask: crate::remote::REMOTE_ACTION_1 | crate::remote::REMOTE_ACTION_AIM_HOLD | aim_up,
        move_x: 0.0,
        move_y: 0.0,
        aim_x: 1.0,
        aim_y: 0.0,
    }]);
    remote.end_frame();
    frame(&mut remote, &[
        InputEvent::RemotePlayerAxesUpdated {
            player: PlayerId::P2,
            action_mask: crate::remote::REMOTE_ACTION_1 | aim_up,
            move_x: 0.0,
            move_y: 0.0,
            aim_x: 0.0,
            aim_y: 0.0,
        },
        InputEvent::RemotePlayerAxesUpdated {
            player: PlayerId::P2,
            action_mask: aim_up,
            move_x: 0.0,
            move_y: 0.0,
            aim_x: 0.0,
            aim_y: 0.0,
        },
    ]);
    assert_eq!(
        remote
            .remote_players()
            .player(PlayerId::P2)
            .expect("P2")
            .combined_hold_release_aim(GameAction::Action1, aim_actions),
        Some((0.0, 1.0)),
    );
}

#[test]
fn remote_menu_direction_keeps_final_switch_and_preserves_single_frame_flick() {
    use crate::gamepad::MenuStickDirection;

    let mut vertical = crate::remote::RemotePlayerState::default();
    vertical.apply_update(0, 0.0, 0.8);
    vertical.apply_update(0, 0.0, -0.8);
    assert!(!vertical.menu_direction_just_activated(MenuStickDirection::Up));
    assert!(vertical.menu_direction_just_activated(MenuStickDirection::Down));

    let mut horizontal = crate::remote::RemotePlayerState::default();
    horizontal.apply_update(0, -0.8, 0.0);
    horizontal.apply_update(0, 0.8, 0.0);
    assert!(!horizontal.menu_direction_just_activated(MenuStickDirection::Left));
    assert!(horizontal.menu_direction_just_activated(MenuStickDirection::Right));

    let mut diagonal = crate::remote::RemotePlayerState::default();
    diagonal.apply_update(0, 0.0, 0.8);
    diagonal.apply_update(0, 0.8, 0.0);
    assert!(!diagonal.menu_direction_just_activated(MenuStickDirection::Up));
    assert!(diagonal.menu_direction_just_activated(MenuStickDirection::Right));

    let mut flick = crate::remote::RemotePlayerState::default();
    flick.apply_update(0, 0.0, -0.8);
    flick.apply_update(0, 0.0, 0.0);
    assert!(flick.menu_direction_just_activated(MenuStickDirection::Down));

    let mut wobble = crate::remote::RemotePlayerState::default();
    wobble.apply_update(0, 0.0, 0.8);
    wobble.clear_frame_state();
    wobble.apply_update(0, 0.8, 0.0);
    wobble.apply_update(0, 0.0, 0.8);
    assert!(!wobble.menu_direction_just_activated(MenuStickDirection::Right));
    assert!(!wobble.menu_direction_just_activated(MenuStickDirection::Up));
}

#[test]
fn out_of_order_click_at_serial_stays_sorted_and_respects_earlier_mouse_hold() {
    use crate::InputSource;
    use winit::event::MouseButton;

    let mut settings = InputSettings::default_two_player();
    settings
        .player_mut(PlayerId::P1)
        .expect("P1")
        .bind(GameAction::Custom(0), PlayerSource::Mouse(MouseButton::Left));

    let mut input = InputHandler::new();
    // Process serials 1..=3 without emitting transitions, then record KeyPressed at serial 4.
    frame(&mut input, &[
        InputEvent::MouseMoved(1.0, 1.0),
        InputEvent::MouseMoved(2.0, 2.0),
        InputEvent::MouseMoved(3.0, 3.0),
        InputEvent::KeyPressed(KeyCode::Space),
    ]);
    input.click_at_serial(2, glam::Vec2::new(10.0, 10.0));
    let serials: Vec<u32> = input.local_transitions().iter().map(|&(s, _, _)| s).collect();
    assert_eq!(serials, vec![2, 2, 4]);
    assert!(input.local_transitions()[0].2, "synthetic tap press recorded first at serial 2");
    assert!(!input.local_transitions()[1].2, "synthetic tap release recorded second at serial 2");
    assert!(!input.is_source_active_at_serial(&InputSource::Mouse(MouseButton::Left), 2));
    assert!(!input.is_source_active_at_serial(&InputSource::Mouse(MouseButton::Left), 3));
    assert!(settings.was_activated_before_aim_release(PlayerId::P1, GameAction::Action1, &input));
    // Re-running with physical left mouse held across serial 2 and released at serial 4 drops tap.
    let mut held = InputHandler::new();
    frame(&mut held, &[InputEvent::MouseButtonPressed(MouseButton::Left)]);
    held.end_frame();
    frame(&mut held, &[
        InputEvent::MouseMoved(1.0, 1.0),
        InputEvent::MouseMoved(2.0, 2.0),
        InputEvent::MouseMoved(3.0, 3.0),
        InputEvent::MouseButtonReleased(MouseButton::Left),
    ]);
    let before_count = held.local_transitions().len();
    held.click_at_serial(2, glam::Vec2::new(10.0, 10.0));
    assert_eq!(held.local_transitions().len(), before_count);
    assert!(held.is_source_active_at_serial(&InputSource::Mouse(MouseButton::Left), 2));
    assert!(!held.is_source_active_at_serial(&InputSource::Mouse(MouseButton::Left), 4));
}

#[test]
fn centering_diagonal_hardware_stick_retains_diagonal_aim_in_either_axis_order() {
    let aim_actions = [
        GameAction::Custom(0),
        GameAction::Custom(1),
        GameAction::Custom(2),
        GameAction::Custom(3),
    ];
    let mut settings = InputSettings::default_two_player();
    let p1 = settings.player_mut(PlayerId::P1).expect("P1");
    p1.bind(aim_actions[1], PlayerSource::PadAxis(GamepadAxis::RightStickX, crate::AxisDirection::Positive));
    p1.bind(aim_actions[3], PlayerSource::PadAxis(GamepadAxis::RightStickY, crate::AxisDirection::Positive));

    let prime_diagonal = |input: &mut InputHandler| {
        frame(input, &[
            InputEvent::GamepadButtonPressed(0, GamepadButton::A),
            InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 0.7),
            InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickY, 0.7),
        ]);
        input.end_frame();
    };

    // X then Y centering retains (0.7, 0.7).
    let mut x_first = InputHandler::new();
    prime_diagonal(&mut x_first);
    frame(&mut x_first, &[
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 0.0),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickY, 0.0),
        InputEvent::GamepadButtonReleased(0, GamepadButton::A),
    ]);
    assert_eq!(
        settings.combined_hold_release_aim(PlayerId::P1, GameAction::Action1, aim_actions, 0.5, &x_first),
        Some((0.7, 0.7)),
    );

    // Y then X centering also retains (0.7, 0.7).
    let mut y_first = InputHandler::new();
    prime_diagonal(&mut y_first);
    frame(&mut y_first, &[
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickY, 0.0),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 0.0),
        InputEvent::GamepadButtonReleased(0, GamepadButton::A),
    ]);
    assert_eq!(
        settings.combined_hold_release_aim(PlayerId::P1, GameAction::Action1, aim_actions, 0.5, &y_first),
        Some((0.7, 0.7)),
    );

    // Intra-frame diagonal flick + center from neutral retains (0.7, 0.7).
    let mut flick = InputHandler::new();
    frame(&mut flick, &[InputEvent::GamepadButtonPressed(0, GamepadButton::A)]);
    flick.end_frame();
    frame(&mut flick, &[
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 0.7),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickY, 0.7),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 0.0),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickY, 0.0),
        InputEvent::GamepadButtonReleased(0, GamepadButton::A),
    ]);
    assert_eq!(
        settings.combined_hold_release_aim(PlayerId::P1, GameAction::Action1, aim_actions, 0.5, &flick),
        Some((0.7, 0.7)),
    );

    // Grip released strictly between X and Y centering sees (0.0, 0.7).
    let mut between = InputHandler::new();
    prime_diagonal(&mut between);
    frame(&mut between, &[
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 0.0),
        InputEvent::GamepadButtonReleased(0, GamepadButton::A),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickY, 0.0),
    ]);
    assert_eq!(
        settings.combined_hold_release_aim(PlayerId::P1, GameAction::Action1, aim_actions, 0.5, &between),
        Some((0.0, 0.7)),
    );
}

#[test]
fn a_replacement_flick_uses_the_final_vector_on_the_lift() {
    let mut input = InputHandler::new();
    let settings = InputSettings::default_two_player();
    let guest = |action_mask, aim_x, aim_y| InputEvent::RemotePlayerAxesUpdated {
        player: PlayerId::P2, action_mask, move_x: 0., move_y: 0., aim_x, aim_y,
    };
    frame(&mut input, &[
        InputEvent::RemoteGripCancelled(PlayerId::P2),
        guest(REMOTE_ACTION_AIM_HOLD, 1., 0.),
        guest(0, 0., 1.),
        guest(REMOTE_ACTION_AIM_HOLD, 0., 0.),
        guest(0, 0., 0.),
    ]);
    assert_eq!(settings.replacement_presses(PlayerId::P2, GameAction::Action1, &input, false), (false, Some((0., 1.))));
}

#[test]
fn a_guest_beyond_the_local_slots_owns_its_press() {
    let mut input = InputHandler::new();
    let settings = InputSettings::default_two_player();
    frame(&mut input, &[InputEvent::RemotePlayerUpdated {
        player: PlayerId(2), action_mask: crate::remote::REMOTE_ACTION_1, move_x: 0., move_y: 0.,
    }]);
    assert_eq!(settings.last_press_owner(PlayerId(2), GameAction::Action1, &input), Some(super::PressOwner::Guest));
}
