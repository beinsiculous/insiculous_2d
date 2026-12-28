use super::*;
use crate::input_handler::{InputEvent, InputHandler};

/// Queue `events` and process them, as the engine does at the top of a frame.
/// (`tests/common/mod.rs` carries the same helper for the integration tests.)
fn frame(input: &mut InputHandler, events: &[InputEvent]) {
    for event in events {
        input.queue_event(event.clone());
    }
    input.process_queued_events();
}

#[test]
fn test_dirty_tracks_real_binding_changes_only_and_take_dirty_clears_it() {
    // Construction and loading are baselines, not changes worth re-saving
    let mut settings = InputSettings::default_two_player();
    assert!(!settings.take_dirty(), "construction must not trigger a save");
    let mut loaded = InputSettings::from_players(vec![PlayerBindings::new()]);
    assert!(!loaded.take_dirty(), "loading a settings file must not trigger a save");

    // Real changes: a pad reassignment, a new binding, an effective unbind
    settings.assign_pad(PlayerId::P2, Some(3));
    assert!(settings.take_dirty(), "a pad reassignment is a change");
    assert!(!settings.take_dirty(), "take_dirty must clear the flag");
    let p1 = settings.player_mut(PlayerId::P1).expect("P1 slot exists");
    p1.bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ));
    assert!(settings.take_dirty(), "a new binding via player_mut is a change");
    let p1 = settings.player_mut(PlayerId::P1).expect("P1 slot exists");
    p1.unbind(GameAction::Action3, &PlayerSource::Keyboard(KeyCode::KeyQ));
    assert!(settings.take_dirty(), "removing a binding is a change");

    // Redundant mutations are not changes
    settings.assign_pad(PlayerId::P2, Some(3));
    assert!(!settings.take_dirty(), "assigning the same pad is not a change");
    let p1 = settings.player_mut(PlayerId::P1).expect("P1 slot exists");
    p1.bind(GameAction::MoveUp, PlayerSource::Keyboard(KeyCode::KeyW));
    assert!(!settings.take_dirty(), "a duplicate bind is not a change");
    let p1 = settings.player_mut(PlayerId::P1).expect("P1 slot exists");
    p1.unbind(GameAction::Action4, &PlayerSource::Keyboard(KeyCode::KeyZ));
    assert!(!settings.take_dirty(), "unbinding an absent source is not a change");

    // A failed save re-queues itself
    settings.mark_dirty();
    assert!(settings.take_dirty(), "mark_dirty must make the next poll save again");
}

#[test]
fn test_default_pairing_routes_each_device_to_its_player_and_shares_menu() {
    let settings = InputSettings::default_two_player();
    let mut input = InputHandler::new();

    // P1: WASD, Space, left click
    frame(&mut input, &[
        InputEvent::KeyPressed(KeyCode::KeyW),
        InputEvent::MouseButtonPressed(MouseButton::Left),
    ]);
    assert!(settings.is_active(PlayerId::P1, GameAction::MoveUp, &input));
    assert!(settings.is_active(PlayerId::P1, GameAction::Action1, &input));
    assert!(!settings.is_active(PlayerId::P2, GameAction::MoveUp, &input));
    assert!(!settings.is_active(PlayerId::P2, GameAction::Action1, &input));
    input.end_frame();

    // P2: arrows, Enter
    frame(&mut input, &[
        InputEvent::KeyReleased(KeyCode::KeyW),
        InputEvent::MouseButtonReleased(MouseButton::Left),
        InputEvent::KeyPressed(KeyCode::ArrowUp),
        InputEvent::KeyPressed(KeyCode::Enter),
    ]);
    assert!(settings.is_active(PlayerId::P2, GameAction::MoveUp, &input));
    assert!(settings.is_active(PlayerId::P2, GameAction::Action1, &input));
    assert!(!settings.is_active(PlayerId::P1, GameAction::MoveUp, &input));
    assert!(!settings.is_active(PlayerId::P1, GameAction::Action1, &input));
    input.end_frame();

    // Pad 0 is P1's, pad 1 is P2's
    frame(&mut input, &[
        InputEvent::KeyReleased(KeyCode::ArrowUp),
        InputEvent::KeyReleased(KeyCode::Enter),
        InputEvent::GamepadButtonPressed(0, GamepadButton::A),
        InputEvent::GamepadButtonPressed(1, GamepadButton::DPadUp),
    ]);
    assert!(settings.is_active(PlayerId::P1, GameAction::Action1, &input));
    assert!(!settings.is_active(PlayerId::P2, GameAction::Action1, &input));
    assert!(settings.is_active(PlayerId::P2, GameAction::MoveUp, &input));
    assert!(!settings.is_active(PlayerId::P1, GameAction::MoveUp, &input));
    input.end_frame();

    // Menu is shared: Escape pauses once per press for either player ...
    frame(&mut input, &[InputEvent::KeyPressed(KeyCode::Escape)]);
    assert!(settings.just_activated_any(GameAction::Menu, &input));
    input.end_frame();
    frame(&mut input, &[]);
    assert!(settings.is_active(PlayerId::P1, GameAction::Menu, &input));
    assert!(
        !settings.just_activated_any(GameAction::Menu, &input),
        "a held Menu key must not re-toggle the pause every frame"
    );
    input.end_frame();

    // ... and so does P2's Start, which P1 never sees
    frame(&mut input, &[InputEvent::KeyReleased(KeyCode::Escape)]);
    input.end_frame();
    frame(&mut input, &[InputEvent::GamepadButtonPressed(1, GamepadButton::Start)]);
    assert!(settings.just_activated_any(GameAction::Menu, &input));
    assert!(!settings.is_active(PlayerId::P1, GameAction::Menu, &input));
}

#[test]
fn test_assign_pad_repoints_pad_sources_only_and_an_unassigned_pad_is_inert() {
    let mut settings = InputSettings::default_two_player();
    let mut input = InputHandler::new();

    // Re-point P1 at pad 3: pad 0 stops driving P1, pad 3 starts, and the
    // stick edge fires once through the pad-relative axis source
    settings.assign_pad(PlayerId::P1, Some(3));
    frame(&mut input, &[InputEvent::GamepadButtonPressed(0, GamepadButton::A)]);
    assert!(!settings.is_active(PlayerId::P1, GameAction::Action1, &input));
    input.end_frame();

    let pad3_a = InputEvent::GamepadButtonPressed(3, GamepadButton::A);
    let pad3_stick_right = InputEvent::GamepadAxisUpdated(3, GamepadAxis::LeftStickX, 0.8);
    frame(&mut input, &[pad3_a, pad3_stick_right]);
    assert!(settings.is_active(PlayerId::P1, GameAction::Action1, &input));
    assert!(settings.just_activated(PlayerId::P1, GameAction::MoveRight, &input));
    input.end_frame();

    frame(&mut input, &[InputEvent::GamepadAxisUpdated(3, GamepadAxis::LeftStickX, 0.9)]);
    assert!(settings.is_active(PlayerId::P1, GameAction::MoveRight, &input));
    assert!(!settings.just_activated(PlayerId::P1, GameAction::MoveRight, &input));
    input.end_frame();

    // The keyboard cluster is untouched by the re-point
    frame(&mut input, &[InputEvent::KeyPressed(KeyCode::KeyW)]);
    assert!(settings.is_active(PlayerId::P1, GameAction::MoveUp, &input));
    input.end_frame();

    // No pad at all: every pad source is inert, the stick contributes no movement
    settings.assign_pad(PlayerId::P1, None);
    let w_up = InputEvent::KeyReleased(KeyCode::KeyW);
    let pad3_stick_full = InputEvent::GamepadAxisUpdated(3, GamepadAxis::LeftStickX, 1.0);
    frame(&mut input, &[w_up, pad3_stick_full]);
    assert!(!settings.is_active(PlayerId::P1, GameAction::Action1, &input));
    assert!(!settings.is_active(PlayerId::P1, GameAction::MoveRight, &input));
    assert_eq!(settings.move_x(PlayerId::P1, &input), 0.0);
}

#[test]
fn test_move_y_merges_digital_and_stick_and_clamps() {
    let settings = InputSettings::default_two_player();
    let mut input = InputHandler::new();

    // Stick alone: analog granularity preserved (not flattened to 1.0 by
    // the stick's own threshold binding)
    frame(&mut input, &[InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickY, 0.6)]);
    assert_eq!(settings.move_y(PlayerId::P1, &input), 0.6);
    input.end_frame();

    // Key + stick together: clamped to 1.0
    frame(&mut input, &[InputEvent::KeyPressed(KeyCode::KeyW)]);
    assert_eq!(settings.move_y(PlayerId::P1, &input), 1.0);
    input.end_frame();

    // Digital down only: -1.0
    frame(&mut input, &[
        InputEvent::KeyReleased(KeyCode::KeyW),
        InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickY, 0.0),
        InputEvent::KeyPressed(KeyCode::KeyS),
    ]);
    assert_eq!(settings.move_y(PlayerId::P1, &input), -1.0);
}

#[test]
fn test_aim_release_preserves_first_intra_frame_direction_and_tracks_previous_hold() {
    let settings = InputSettings::default_two_player();
    let mut input = InputHandler::new();
    let aim_actions = [
        GameAction::Custom(0),
        GameAction::Custom(1),
        GameAction::Custom(2),
        GameAction::Custom(3),
    ];

    frame(&mut input, &[InputEvent::RemotePlayerAxesUpdated {
        player: PlayerId::P1,
        action_mask: crate::remote::REMOTE_ACTION_AIM_HOLD,
        move_x: 0.0,
        move_y: 0.0,
        aim_x: 0.0,
        aim_y: 1.0,
    }]);
    assert!(!settings.was_aim_hold_active(PlayerId::P1, &input));
    assert!(settings.is_aim_hold_active(PlayerId::P1, &input));
    input.end_frame();

    // Two complete gestures in one frame: release_aim keeps the first (upward) release,
    // while aim reflects the latest (rightward) gesture.
    frame(&mut input, &[
        InputEvent::RemotePlayerAxesUpdated {
            player: PlayerId::P1,
            action_mask: 0,
            move_x: 0.0,
            move_y: 0.0,
            aim_x: 0.0,
            aim_y: 0.0,
        },
        InputEvent::RemotePlayerAxesUpdated {
            player: PlayerId::P1,
            action_mask: crate::remote::REMOTE_ACTION_AIM_HOLD,
            move_x: 0.0,
            move_y: 0.0,
            aim_x: 1.0,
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
    assert!(settings.was_aim_hold_active(PlayerId::P1, &input));
    assert!(!settings.is_aim_hold_active(PlayerId::P1, &input));
    assert!(settings.aim_hold_just_released(PlayerId::P1, &input));
    assert_eq!(settings.release_aim(PlayerId::P1, &input), Some((0.0, 1.0)));
    assert_eq!(settings.aim(PlayerId::P1, aim_actions, 0.2, &input), (1.0, 0.0));
    input.end_frame();

    frame(&mut input, &[]);
    assert!(!settings.was_aim_hold_active(PlayerId::P1, &input));
    assert_eq!(settings.release_aim(PlayerId::P1, &input), None);
}

#[test]
fn test_neutral_frame_during_hold_preserves_gesture_aim_for_batched_releases() {
    let settings = InputSettings::default_two_player();
    let mut input = InputHandler::new();

    frame(&mut input, &[InputEvent::RemotePlayerAxesUpdated {
        player: PlayerId::P1,
        action_mask: crate::remote::REMOTE_ACTION_AIM_HOLD,
        move_x: 0.0,
        move_y: 0.0,
        aim_x: 0.0,
        aim_y: 1.0,
    }]);
    input.end_frame();

    // Return to neutral while maintaining AIM_HOLD across a full frame.
    frame(&mut input, &[InputEvent::RemotePlayerAxesUpdated {
        player: PlayerId::P1,
        action_mask: crate::remote::REMOTE_ACTION_AIM_HOLD,
        move_x: 0.0,
        move_y: 0.0,
        aim_x: 0.0,
        aim_y: 0.0,
    }]);
    input.end_frame();

    // Release and complete a rightward flick in the next frame; first release keeps upward.
    frame(&mut input, &[
        InputEvent::RemotePlayerAxesUpdated {
            player: PlayerId::P1,
            action_mask: 0,
            move_x: 0.0,
            move_y: 0.0,
            aim_x: 0.0,
            aim_y: 0.0,
        },
        InputEvent::RemotePlayerAxesUpdated {
            player: PlayerId::P1,
            action_mask: crate::remote::REMOTE_ACTION_AIM_HOLD,
            move_x: 0.0,
            move_y: 0.0,
            aim_x: 1.0,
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
    assert_eq!(settings.release_aim(PlayerId::P1, &input), Some((0.0, 1.0)));
}

#[test]
fn test_aim_release_timeline_distinguishes_hold_and_post_release_press() {
    let settings = InputSettings::default_two_player();
    let mut input = InputHandler::new();

    // Grip pressed before aim stick lifts: held across release, not pressed after.
    frame(&mut input, &[InputEvent::RemotePlayerAxesUpdated {
        player: PlayerId::P1,
        action_mask: crate::remote::REMOTE_ACTION_AIM_HOLD,
        move_x: 0.0,
        move_y: 0.0,
        aim_x: 0.0,
        aim_y: 1.0,
    }]);
    input.end_frame();
    frame(&mut input, &[
        InputEvent::RemotePlayerAxesUpdated {
            player: PlayerId::P1,
            action_mask: crate::remote::REMOTE_ACTION_AIM_HOLD | crate::remote::REMOTE_ACTION_1,
            move_x: 0.0,
            move_y: 0.0,
            aim_x: 0.0,
            aim_y: 1.0,
        },
        InputEvent::RemotePlayerAxesUpdated {
            player: PlayerId::P1,
            action_mask: crate::remote::REMOTE_ACTION_1,
            move_x: 0.0,
            move_y: 0.0,
            aim_x: 0.0,
            aim_y: 0.0,
        },
    ]);
    assert!(settings.is_held_across_aim_release(PlayerId::P1, GameAction::Action1, &input));
    assert!(!settings.just_activated_after_aim_release(PlayerId::P1, GameAction::Action1, &input));
    input.end_frame();

    // Aim stick lifts before Grip is pressed: not held across release, pressed after.
    frame(&mut input, &[InputEvent::RemotePlayerAxesUpdated {
        player: PlayerId::P1,
        action_mask: crate::remote::REMOTE_ACTION_AIM_HOLD,
        move_x: 0.0,
        move_y: 0.0,
        aim_x: 0.0,
        aim_y: 1.0,
    }]);
    input.end_frame();
    frame(&mut input, &[
        InputEvent::RemotePlayerAxesUpdated {
            player: PlayerId::P1,
            action_mask: 0,
            move_x: 0.0,
            move_y: 0.0,
            aim_x: 0.0,
            aim_y: 0.0,
        },
        InputEvent::RemotePlayerAxesUpdated {
            player: PlayerId::P1,
            action_mask: crate::remote::REMOTE_ACTION_1,
            move_x: 0.0,
            move_y: 0.0,
            aim_x: 0.0,
            aim_y: 0.0,
        },
    ]);
    assert!(!settings.is_held_across_aim_release(PlayerId::P1, GameAction::Action1, &input));
    assert!(settings.just_activated_after_aim_release(PlayerId::P1, GameAction::Action1, &input));
}

#[test]
fn test_remote_move_axis_just_activated_honors_caller_threshold() {
    let mut state = crate::remote::RemotePlayerState::default();
    state.apply_update(0, 0.4, 0.0);
    assert!(
        state.move_x_just_activated(crate::gamepad::AxisDirection::Positive, 0.3),
        "caller-supplied threshold below 0.5 must still fire on raw axis peak"
    );
    assert!(
        !state.menu_direction_just_activated(crate::gamepad::MenuStickDirection::Right),
        "menu Schmitt trigger remains gated at 0.5"
    );
}

#[test]
fn test_move_stick_crossing_counts_as_any_just_pressed_while_aim_hold_does_not() {
    let mut input = InputHandler::new();
    frame(&mut input, &[InputEvent::RemotePlayerAxesUpdated {
        player: PlayerId::P1,
        action_mask: crate::remote::REMOTE_ACTION_AIM_HOLD,
        move_x: 0.0,
        move_y: 0.0,
        aim_x: 1.0,
        aim_y: 0.0,
    }]);
    assert!(!input.any_just_pressed());
    input.end_frame();

    frame(&mut input, &[InputEvent::RemotePlayerAxesUpdated {
        player: PlayerId::P1,
        action_mask: 0,
        move_x: 0.8,
        move_y: 0.0,
        aim_x: 0.0,
        aim_y: 0.0,
    }]);
    assert!(input.any_just_pressed());
    input.end_frame();

    frame(&mut input, &[InputEvent::RemotePlayerAxesUpdated {
        player: PlayerId::P1,
        action_mask: 0,
        move_x: 0.9,
        move_y: 0.0,
        aim_x: 0.0,
        aim_y: 0.0,
    }]);
    assert!(!input.any_just_pressed());
}

#[test]
fn test_combined_hold_continuous_tracks_overlapping_handoffs_and_gaps() {
    let mut settings = InputSettings::default_two_player();
    settings.player_mut(PlayerId::P1).expect("P1").bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Space));
    let axes = |action_mask, aim_x, aim_y| InputEvent::RemotePlayerAxesUpdated {
        player: PlayerId::P1,
        action_mask,
        move_x: 0.0,
        move_y: 0.0,
        aim_x,
        aim_y,
    };

    // Overlapping: [stick up, stick down (+X), Grip up] while both started held.
    let mut input = InputHandler::new();
    frame(&mut input, &[axes(crate::remote::REMOTE_ACTION_AIM_HOLD | crate::remote::REMOTE_ACTION_1, 0.0, 1.0)]);
    input.end_frame();
    frame(&mut input, &[
        axes(crate::remote::REMOTE_ACTION_1, 0.0, 0.0),
        axes(crate::remote::REMOTE_ACTION_AIM_HOLD | crate::remote::REMOTE_ACTION_1, 1.0, 0.0),
        axes(crate::remote::REMOTE_ACTION_AIM_HOLD, 1.0, 0.0),
    ]);
    assert!(settings.is_combined_hold_continuous(PlayerId::P1, GameAction::Action1, &input));
    input.end_frame();

    // Overlapping from stick-only: [Grip down, stick up, stick down (+X), Grip up].
    frame(&mut input, &[axes(crate::remote::REMOTE_ACTION_AIM_HOLD, 0.0, 1.0)]);
    input.end_frame();
    frame(&mut input, &[
        axes(crate::remote::REMOTE_ACTION_AIM_HOLD | crate::remote::REMOTE_ACTION_1, 0.0, 1.0),
        axes(crate::remote::REMOTE_ACTION_1, 0.0, 0.0),
        axes(crate::remote::REMOTE_ACTION_AIM_HOLD | crate::remote::REMOTE_ACTION_1, 1.0, 0.0),
        axes(crate::remote::REMOTE_ACTION_AIM_HOLD, 1.0, 0.0),
    ]);
    assert!(settings.is_combined_hold_continuous(PlayerId::P1, GameAction::Action1, &input));
    input.end_frame();

    // Gapped: [Grip up, stick up, stick down] drops to zero in the middle.
    frame(&mut input, &[axes(crate::remote::REMOTE_ACTION_AIM_HOLD | crate::remote::REMOTE_ACTION_1, 0.0, 1.0)]);
    input.end_frame();
    frame(&mut input, &[
        axes(crate::remote::REMOTE_ACTION_AIM_HOLD, 0.0, 1.0),
        axes(0, 0.0, 0.0),
        axes(crate::remote::REMOTE_ACTION_AIM_HOLD, 1.0, 0.0),
    ]);
    assert!(!settings.is_combined_hold_continuous(PlayerId::P1, GameAction::Action1, &input));
}

#[test]
fn test_later_flick_does_not_overwrite_first_release_after_grip_already_dropped() {
    let settings = InputSettings::default_two_player();
    let axes = |action_mask, aim_x, aim_y| InputEvent::RemotePlayerAxesUpdated {
        player: PlayerId::P1,
        action_mask,
        move_x: 0.0,
        move_y: 0.0,
        aim_x,
        aim_y,
    };

    let mut input = InputHandler::new();
    frame(&mut input, &[axes(crate::remote::REMOTE_ACTION_AIM_HOLD, 0.0, 1.0)]);
    input.end_frame();
    frame(&mut input, &[
        axes(crate::remote::REMOTE_ACTION_AIM_HOLD | crate::remote::REMOTE_ACTION_1, 0.0, 1.0),
        axes(crate::remote::REMOTE_ACTION_1, 0.0, 0.0),
        axes(0, 0.0, 0.0),
        axes(crate::remote::REMOTE_ACTION_AIM_HOLD, 1.0, 0.0),
        axes(0, 0.0, 0.0),
    ]);
    assert_eq!(settings.release_aim(PlayerId::P1, &input), Some((0.0, 1.0)));
    assert_eq!(
        input.controllers_of(PlayerId::P1).next().and_then(|state| state.aim_release_serial()),
        Some(2),
    );
    assert!(!settings.is_held_across_aim_release(PlayerId::P1, GameAction::Action1, &input));
    assert!(!settings.is_combined_hold_continuous(PlayerId::P1, GameAction::Action1, &input));
}

#[test]
fn test_continuously_bridged_handoff_updates_release_aim_on_first_actual_drop() {
    let settings = InputSettings::default_two_player();
    let axes = |action_mask, aim_x, aim_y| InputEvent::RemotePlayerAxesUpdated {
        player: PlayerId::P1,
        action_mask,
        move_x: 0.0,
        move_y: 0.0,
        aim_x,
        aim_y,
    };

    let mut input = InputHandler::new();
    frame(&mut input, &[axes(crate::remote::REMOTE_ACTION_AIM_HOLD, 0.0, 1.0)]);
    input.end_frame();
    frame(&mut input, &[
        axes(crate::remote::REMOTE_ACTION_AIM_HOLD | crate::remote::REMOTE_ACTION_1, 0.0, 1.0),
        axes(crate::remote::REMOTE_ACTION_1, 0.0, 0.0),
        axes(crate::remote::REMOTE_ACTION_AIM_HOLD | crate::remote::REMOTE_ACTION_1, 1.0, 0.0),
        axes(crate::remote::REMOTE_ACTION_AIM_HOLD, 1.0, 0.0),
        axes(0, 0.0, 0.0),
        axes(crate::remote::REMOTE_ACTION_AIM_HOLD, 0.0, -1.0),
        axes(0, 0.0, 0.0),
    ]);
    assert_eq!(settings.release_aim(PlayerId::P1, &input), Some((1.0, 0.0)));
    assert_eq!(
        input.controllers_of(PlayerId::P1).next().and_then(|state| state.aim_release_serial()),
        Some(5),
    );
}

#[test]
fn test_combined_hold_release_aim_tracks_grip_and_local_bridges() {
    let mut settings = InputSettings::default_two_player();
    settings.player_mut(PlayerId::P1).expect("P1").bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Space));
    let axes = |action_mask, aim_x, aim_y| InputEvent::RemotePlayerAxesUpdated {
        player: PlayerId::P1, action_mask, move_x: 0.0, move_y: 0.0, aim_x, aim_y,
    };

    // Grip-to-stick handoff: Grip carry -> [stick +Y, Grip up, stick lift] returns +Y.
    let mut input = InputHandler::new();
    frame(&mut input, &[axes(crate::remote::REMOTE_ACTION_1, 0.0, 0.0)]);
    input.end_frame();
    frame(&mut input, &[
        axes(crate::remote::REMOTE_ACTION_1 | crate::remote::REMOTE_ACTION_AIM_HOLD, 0.0, 1.0),
        axes(crate::remote::REMOTE_ACTION_AIM_HOLD, 0.0, 1.0),
        axes(0, 0.0, 0.0),
    ]);
    assert_eq!(settings.combined_hold_release_aim(PlayerId::P1, GameAction::Action1, [GameAction::Custom(0), GameAction::Custom(1), GameAction::Custom(2), GameAction::Custom(3)], 0.5, &input), Some((0.0, 1.0)));
    input.end_frame();

    // Space-bridged handoff: stick +Y -> [Space down, stick lift, stick +X, Space up, stick lift] returns +X.
    frame(&mut input, &[axes(crate::remote::REMOTE_ACTION_AIM_HOLD, 0.0, 1.0)]);
    input.end_frame();
    frame(&mut input, &[
        InputEvent::KeyPressed(KeyCode::Space),
        axes(0, 0.0, 0.0),
        axes(crate::remote::REMOTE_ACTION_AIM_HOLD, 1.0, 0.0),
        InputEvent::KeyReleased(KeyCode::Space),
        axes(0, 0.0, 0.0),
    ]);
    assert_eq!(settings.combined_hold_release_aim(PlayerId::P1, GameAction::Action1, [GameAction::Custom(0), GameAction::Custom(1), GameAction::Custom(2), GameAction::Custom(3)], 0.5, &input), Some((1.0, 0.0)));
}

#[test]
fn test_same_serial_flick_and_aim_at_activation_preserve_event_order() {
    let mut settings = InputSettings::default_two_player();
    settings.player_mut(PlayerId::P1).expect("P1").bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::Space));
    let aim_actions = [GameAction::Custom(0), GameAction::Custom(1), GameAction::Custom(2), GameAction::Custom(3)];

    // Same-serial engage+release on a touch stick still exposes the release aim.
    let mut same_serial = InputHandler::new();
    same_serial.hold_touch_axes_at(7, crate::remote::REMOTE_ACTION_AIM_HOLD, 0.0, 0.0, 0.0, 1.0);
    same_serial.hold_touch_axes_at(7, 0, 0.0, 0.0, 0.0, 0.0);
    assert_eq!(
        same_serial.on_screen_controls().combined_hold_release_aim(GameAction::Action1, aim_actions),
        Some((0.0, 1.0)),
    );
    assert_eq!(
        settings.combined_hold_release_aim(PlayerId::P1, GameAction::Action1, aim_actions, 0.5, &same_serial),
        Some((0.0, 1.0)),
    );

    // Pre-press aim stays fixed even when a stick deflects at a higher serial in the same frame.
    let mut press_then_stick = InputHandler::new();
    frame(&mut press_then_stick, &[InputEvent::RemotePlayerAxesUpdated {
        player: PlayerId::P1,
        action_mask: 0,
        move_x: 0.0,
        move_y: 0.0,
        aim_x: 1.0,
        aim_y: 0.0,
    }]);
    press_then_stick.end_frame();
    frame(&mut press_then_stick, &[
        InputEvent::KeyPressed(KeyCode::Space),
        InputEvent::RemotePlayerAxesUpdated {
            player: PlayerId::P1,
            action_mask: crate::remote::REMOTE_ACTION_AIM_HOLD,
            move_x: 0.0,
            move_y: 0.0,
            aim_x: 0.0,
            aim_y: 1.0,
        },
    ]);
    assert_eq!(settings.aim_at_activation(PlayerId::P1, GameAction::Action1, aim_actions, 0.5, &press_then_stick), (0.0, 0.0));
}
