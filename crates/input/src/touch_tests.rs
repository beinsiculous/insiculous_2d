use super::*;
use crate::{
    GameAction, InputEvent, InputHandler, InputSettings, REMOTE_ACTION_1, REMOTE_ACTION_CUSTOM,
    REMOTE_ACTION_MOVE_LEFT,
};
use winit::dpi::PhysicalPosition;
use winit::event::{DeviceId, MouseButton, Touch, WindowEvent};

fn window_touch(id: u64, phase: TouchPhase, x: f64, y: f64) -> WindowEvent {
    WindowEvent::Touch(Touch {
        device_id: DeviceId::dummy(),
        phase,
        location: PhysicalPosition::new(x, y),
        force: None,
        id,
    })
}

fn deliver(input: &mut InputHandler, events: &[WindowEvent]) {
    input.end_frame();
    for event in events {
        input.handle_window_event(event);
    }
    input.process_queued_events();
}

fn ids(input: &InputHandler) -> Vec<u64> {
    input.touches().contacts().iter().map(|contact| contact.id).collect()
}

#[test]
fn two_fingers_keep_their_ids_and_land_in_the_cursors_coordinates() {
    let mut input = InputHandler::new();
    input.set_pointer_mapping((0.5, 0.25), (10.0, 20.0));

    deliver(&mut input, &[
        window_touch(7, TouchPhase::Started, 100.0, 200.0),
        window_touch(9, TouchPhase::Started, 300.0, 400.0),
    ]);
    deliver(&mut input, &[window_touch(7, TouchPhase::Moved, 120.0, 200.0)]);
    assert_eq!(ids(&input), [7, 9]);
    assert_eq!(input.touches().contacts()[0].position, Vec2::new(50.0, 30.0));

    input.handle_window_event(&WindowEvent::CursorMoved {
        device_id: DeviceId::dummy(),
        position: PhysicalPosition::new(120.0, 200.0),
    });
    input.process_queued_events();
    let cursor = input.mouse_position();
    assert_eq!(Vec2::new(cursor.x, cursor.y), Vec2::new(50.0, 30.0), "a touch and the cursor agree");

    deliver(&mut input, &[window_touch(7, TouchPhase::Ended, 120.0, 200.0)]);
    assert_eq!(ids(&input), [9], "lifting one finger leaves the other");
}

#[test]
fn a_touch_presses_no_mouse_button_by_itself() {
    let mut input = InputHandler::new();
    deliver(&mut input, &[
        window_touch(1, TouchPhase::Started, 5.0, 5.0),
        window_touch(1, TouchPhase::Ended, 5.0, 5.0),
    ]);
    assert!(!input.is_mouse_button_just_pressed(MouseButton::Left));
    assert_eq!(input.touches().events().len(), 2, "both halves of a quick tap are kept");
}

#[test]
fn a_cancelled_finger_is_gone() {
    let mut input = InputHandler::new();
    deliver(&mut input, &[window_touch(1, TouchPhase::Started, 5.0, 5.0)]);
    deliver(&mut input, &[window_touch(1, TouchPhase::Cancelled, 5.0, 5.0)]);
    assert!(input.touches().contacts().is_empty());
}

#[test]
fn focus_loss_lifts_every_finger_and_a_resting_one_stays_lifted() {
    let mut input = InputHandler::new();
    let settings = InputSettings::default_two_player();
    deliver(&mut input, &[window_touch(1, TouchPhase::Started, 5.0, 5.0)]);
    input.hold_touch_controls(REMOTE_ACTION_1);
    assert!(settings.is_active(PlayerId::P1, GameAction::Action1, &input));

    deliver(&mut input, &[WindowEvent::Focused(false)]);
    assert!(input.touches().contacts().is_empty());
    assert!(!settings.is_active(PlayerId::P1, GameAction::Action1, &input));

    deliver(&mut input, &[window_touch(1, TouchPhase::Moved, 9.0, 9.0)]);
    assert!(input.touches().contacts().is_empty(), "only a new start brings a finger back");
}

#[test]
fn on_screen_controls_are_player_ones_and_leave_the_others_alone() {
    let mut input = InputHandler::new();
    let settings = InputSettings::default_two_player();
    let aim = [0, 1, 2, 3].map(GameAction::Custom);

    input.hold_touch_controls(REMOTE_ACTION_1 | REMOTE_ACTION_MOVE_LEFT | REMOTE_ACTION_CUSTOM[3]);
    assert!(settings.just_activated(PlayerId::P1, GameAction::Action1, &input));
    assert!(settings.just_activated_any(GameAction::Action1, &input));
    assert_eq!(settings.move_x(PlayerId::P1, &input), -1.0);
    assert_eq!(settings.aim(PlayerId::P1, aim, 0.2, &input), (0.0, 1.0));
    assert!(input.any_just_pressed());
    assert!(!settings.is_active(PlayerId::P2, GameAction::Action1, &input));
    assert_eq!(settings.move_x(PlayerId::P2, &input), 0.0);

    input.end_frame();
    input.hold_touch_controls(REMOTE_ACTION_1);
    assert!(settings.is_active(PlayerId::P1, GameAction::Action1, &input));
    assert!(!settings.just_activated(PlayerId::P1, GameAction::Action1, &input), "a held button is one edge");
}

#[test]
fn a_press_on_the_screen_is_local_and_the_same_press_on_a_phone_is_not() {
    let settings = InputSettings::default_two_player();
    let mut input = InputHandler::new();
    input.hold_touch_controls(REMOTE_ACTION_1);
    input.process_queued_events();
    assert!(settings.just_activated_locally(GameAction::Action1, &input));
    input.end_frame();
    input.process_queued_events();
    assert!(!settings.just_activated_locally(GameAction::Action1, &input), "one press, once");

    let mut phone = InputHandler::new();
    phone.queue_event(InputEvent::RemotePlayerUpdated {
        player: PlayerId::P1,
        action_mask: REMOTE_ACTION_1,
        move_x: 0.0,
        move_y: 0.0,
    });
    phone.process_queued_events();
    assert!(!settings.just_activated_locally(GameAction::Action1, &phone));
}

#[test]
fn a_phone_controller_and_the_screen_drive_one_player_together() {
    let mut input = InputHandler::new();
    let settings = InputSettings::default_two_player();
    input.queue_event(InputEvent::RemotePlayerUpdated {
        player: PlayerId::P1,
        action_mask: REMOTE_ACTION_1,
        move_x: 0.0,
        move_y: 0.0,
    });
    input.process_queued_events();
    input.end_frame();
    input.hold_touch_controls(REMOTE_ACTION_1 | REMOTE_ACTION_MOVE_LEFT);
    assert_eq!(settings.move_x(PlayerId::P1, &input), -1.0);
    assert!(
        !settings.just_activated(PlayerId::P1, GameAction::Action1, &input),
        "already held on the phone, so the screen adds no second press"
    );
}

#[test]
fn a_tap_is_one_click_where_it_landed_and_drags_no_distance() {
    let mut input = InputHandler::new();
    deliver(&mut input, &[]);
    input.click_at(Vec2::new(40.0, 50.0));
    assert!(input.is_mouse_button_just_pressed(MouseButton::Left));
    assert!(!input.is_mouse_button_pressed(MouseButton::Left), "it is up again in the same frame");
    assert_eq!(input.mouse_movement_delta(), (0.0, 0.0));
    input.end_frame();
    assert!(!input.is_mouse_button_just_pressed(MouseButton::Left));
}

#[test]
fn a_touch_queued_before_the_picture_moved_never_lands_on_the_new_one() {
    let mut input = InputHandler::new();
    let landing = TouchEvent { id: 7, phase: TouchPhase::Started, position: Vec2::new(5.0, 5.0) };
    input.queue_event(InputEvent::Touch(landing));
    input.release_touches();
    input.queue_event(InputEvent::Touch(TouchEvent { phase: TouchPhase::Moved, ..landing }));
    input.process_queued_events();
    assert!(input.touches().contacts().is_empty());
}

#[test]
fn a_tap_leaves_a_held_mouse_button_alone() {
    let mut input = InputHandler::new();
    input.queue_event(InputEvent::MouseButtonPressed(MouseButton::Left));
    input.process_queued_events();
    input.end_frame();
    input.click_at(Vec2::new(40.0, 50.0));
    assert!(input.is_mouse_button_pressed(MouseButton::Left));
    assert!(!input.mouse().is_button_just_released(MouseButton::Left));
}
