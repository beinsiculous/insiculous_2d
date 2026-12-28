use super::*;

#[test]
fn test_axis_edges_fire_once_per_crossing_rearm_below_threshold_and_track_each_direction() {
    let mut pad = GamepadState::new();
    let axis = GamepadAxis::LeftStickX;
    let (right, left) = (AxisDirection::Positive, AxisDirection::Negative);

    // Frame 1: pushed right past the threshold — fires; the other direction stays quiet
    pad.update_axis(axis, 0.8);
    assert!(pad.axis_just_activated(axis, right, 0.5));
    assert!(!pad.axis_active(axis, left, 0.5), "a positive deflection must not read as negative");
    pad.clear_frame_state();

    // Frame 2: still held — active, no re-trigger; a move on another axis
    // does not disturb this one's value
    pad.update_axis(axis, 0.9);
    pad.update_axis(GamepadAxis::LeftStickY, -0.4);
    assert_eq!(pad.axis_value(axis), 0.9, "axes are stored independently");
    assert_eq!(pad.axis_value(GamepadAxis::LeftStickY), -0.4);
    assert!(pad.axis_active(axis, right, 0.5));
    assert!(!pad.axis_just_activated(axis, right, 0.5));
    pad.clear_frame_state();

    // Frame 3: released back inside the threshold — deactivation edge
    pad.update_axis(axis, 0.1);
    assert!(pad.axis_just_deactivated(axis, right, 0.5));
    pad.clear_frame_state();

    // Frame 4: pushed again — re-armed, fires again
    pad.update_axis(axis, 0.7);
    assert!(pad.axis_just_activated(axis, right, 0.5));
    pad.clear_frame_state();

    // Frame 5: swung hard right → hard left in one frame — each direction
    // reports its own edge, and only the negative side is active
    pad.update_axis(axis, -0.9);
    assert!(pad.axis_active(axis, left, 0.5));
    assert!(!pad.axis_active(axis, right, 0.5));
    assert!(pad.axis_just_activated(axis, left, 0.5));
    assert!(pad.axis_just_deactivated(axis, right, 0.5));
}

#[test]
fn test_manager_reflects_registration_and_clears_frame_state_on_every_pad() {
    let mut manager = GamepadManager::new();
    manager.register_gamepad(0);
    manager.register_gamepad(1);

    // `MenuInput` scans every connected pad through `iter`
    let mut ids: Vec<u32> = manager.iter().map(|(id, _)| id).collect();
    ids.sort_unstable();
    assert_eq!(ids, vec![0, 1]);
    assert_eq!(manager.iter().count(), 2);

    // One end-of-frame call on the manager reaches every pad
    for id in [0, 1] {
        let pad = manager.get_or_register(id);
        pad.handle_button_press(GamepadButton::A);
    }
    manager.clear_frame_state();
    for (id, pad) in manager.iter() {
        assert!(pad.is_button_pressed(GamepadButton::A), "pad {id} must stay held across the frame");
        assert!(!pad.is_button_just_pressed(GamepadButton::A), "pad {id} must have its edge cleared");
    }

    manager.unregister_gamepad(0);
    assert_eq!(manager.iter().map(|(id, _)| id).collect::<Vec<_>>(), vec![1]);
    assert!(manager.get_gamepad(0).is_none());
}

#[test]
fn same_frame_disconnect_and_reconnect_fires_fresh_edges_and_keeps_release_timeline() {
    use crate::{GameAction, InputEvent, InputHandler, InputMapping, InputSettings, PlayerId, PlayerSource};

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
        .bind(aim_actions[1], PlayerSource::PadAxis(GamepadAxis::RightStickX, AxisDirection::Positive));
    let mapping = InputMapping::with_default_bindings();

    let mut input = InputHandler::new();
    input.queue_event(InputEvent::GamepadButtonPressed(0, GamepadButton::A));
    input.queue_event(InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickY, 0.8));
    input.queue_event(InputEvent::GamepadAxisUpdated(0, GamepadAxis::RightStickX, 1.0));
    input.process_queued_events();
    input.end_frame();

    input.queue_event(InputEvent::GamepadDisconnected(0));
    input.queue_event(InputEvent::GamepadConnected(0));
    input.queue_event(InputEvent::GamepadButtonPressed(0, GamepadButton::A));
    input.queue_event(InputEvent::GamepadAxisUpdated(0, GamepadAxis::LeftStickY, 0.8));
    input.process_queued_events();

    assert!(settings.just_activated(PlayerId::P1, GameAction::Action1, &input));
    assert!(mapping.just_activated(GameAction::Action1, &input));
    let pad = input.gamepads().get_gamepad(0).expect("reconnected pad");
    assert!(pad.axis_just_activated(GamepadAxis::LeftStickY, AxisDirection::Positive, 0.5));
    assert!(pad.left_stick_menu_just_activated(MenuStickDirection::Up));
    assert_eq!(
        settings.combined_hold_release_aim(PlayerId::P1, GameAction::Action1, aim_actions, 0.5, &input),
        Some((1.0, 0.0)),
    );
}
