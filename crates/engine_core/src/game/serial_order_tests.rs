//! Cross-device arrival-order tests for `app_handler::forward_window_event`.

use super::{drain_browser_remote_input, forward_window_event, remote_input_bridge};
use crate::test_support::PhoneScreen;
use crate::touch::{TouchControls, TouchLayout, TouchScreen, TouchStyle};
use glam::Vec2;
use input::{
    GameAction, GamepadButton, InputEvent, InputHandler, InputSettings, PlayerId, PlayerSource,
    REMOTE_ACTION_AIM_HOLD,
};
use winit::dpi::PhysicalPosition;
use winit::event::{DeviceId, ElementState, MouseButton, Touch, TouchPhase, WindowEvent};

fn aim_stick_release_setup() -> (TouchScreen, InputHandler, InputSettings, Vec2, Vec2) {
    let design = Vec2::new(800.0, 600.0);
    let surface = PhoneScreen::Landscape.surface();
    let controls = TouchControls::new(TouchLayout::MoveAimAction)
        .with_style(TouchStyle::Sticks)
        .with_aim_stick_hold(true);
    let mut screen = TouchScreen::new(Some(controls), true, true);
    let presentation = screen.arrange(&surface, design);
    let aim_surface = screen.stick_bounds(true).expect("aim stick bounds");
    let aim_surface_center = aim_surface.center();
    let pull_surface = aim_surface_center
        + Vec2::X * (aim_surface.width.min(aim_surface.height) * (0.35 - 0.145) * 0.7);
    let (scale, offset) = presentation.pointer_mapping(surface.size);
    let aim_design_center = aim_surface_center * Vec2::from(scale) - Vec2::from(offset);
    let pull_design = pull_surface * Vec2::from(scale) - Vec2::from(offset);
    let mut input = InputHandler::new();
    input.set_pointer_mapping(scale, offset);
    let settings = InputSettings::default_two_player();
    input.queue_event(InputEvent::Touch(input::TouchEvent {
        id: 1,
        phase: TouchPhase::Started,
        position: aim_design_center,
    }));
    input.queue_event(InputEvent::Touch(input::TouchEvent {
        id: 1,
        phase: TouchPhase::Moved,
        position: pull_design,
    }));
    input.process_queued_events();
    screen.update(&mut input, &settings, design);
    input.end_frame();
    assert!(settings.is_aim_hold_active(PlayerId::P1, &input));
    (screen, input, settings, design, pull_surface)
}

fn touch_end_event(surface_position: Vec2) -> WindowEvent {
    WindowEvent::Touch(Touch {
        device_id: DeviceId::dummy(),
        phase: TouchPhase::Ended,
        location: PhysicalPosition::new(surface_position.x as f64, surface_position.y as f64),
        force: None,
        id: 1,
    })
}

fn remote_p2_hold_setup() -> (InputHandler, InputSettings) {
    let mut input = InputHandler::new();
    drain_browser_remote_input(&mut input);
    input.process_queued_events();
    input.end_frame();
    let mut settings = InputSettings::default_two_player();
    settings
        .player_mut(PlayerId::P2)
        .expect("P2 slot")
        .bind(GameAction::Action1, PlayerSource::Mouse(MouseButton::Left));
    remote_input_bridge::set_remote_player_axes(1, REMOTE_ACTION_AIM_HOLD, 0.0, 0.0, 0.0, 1.0);
    drain_browser_remote_input(&mut input);
    input.process_queued_events();
    input.end_frame();
    assert!(settings.is_aim_hold_active(PlayerId::P2, &input));
    (input, settings)
}

#[test]
fn gamepad_press_arriving_before_touch_lift_keeps_hold_across_release() {
    let (mut screen, mut input, settings, design, pull) = aim_stick_release_setup();
    let event = touch_end_event(pull);
    forward_window_event(&mut input, &event, |handler| {
        handler.queue_event(InputEvent::GamepadButtonPressed(0, GamepadButton::A));
    });
    input.process_queued_events();
    screen.update(&mut input, &settings, design);
    assert!(settings.aim_hold_just_released(PlayerId::P1, &input));
    assert!(settings.is_held_across_aim_release(PlayerId::P1, GameAction::Action1, &input));
    assert!(!settings.just_activated_after_aim_release(
        PlayerId::P1,
        GameAction::Action1,
        &input
    ));
}

#[test]
fn gamepad_press_arriving_after_touch_lift_orders_after_release() {
    let (mut screen, mut input, settings, design, pull) = aim_stick_release_setup();
    let event = touch_end_event(pull);
    forward_window_event(&mut input, &event, |_| {});
    input.queue_event(InputEvent::GamepadButtonPressed(0, GamepadButton::A));
    input.process_queued_events();
    screen.update(&mut input, &settings, design);
    assert!(settings.aim_hold_just_released(PlayerId::P1, &input));
    assert!(!settings.is_held_across_aim_release(PlayerId::P1, GameAction::Action1, &input));
    assert!(settings.just_activated_after_aim_release(
        PlayerId::P1,
        GameAction::Action1,
        &input
    ));
}

#[test]
fn remote_release_before_local_press_orders_after_stick_lift() {
    let (mut input, settings) = remote_p2_hold_setup();
    remote_input_bridge::set_remote_player_axes(1, 0, 0.0, 0.0, 0.0, 0.0);
    let event = WindowEvent::MouseInput {
        device_id: DeviceId::dummy(),
        state: ElementState::Pressed,
        button: MouseButton::Left,
    };
    forward_window_event(&mut input, &event, drain_browser_remote_input);
    drain_browser_remote_input(&mut input);
    input.process_queued_events();
    assert!(settings.aim_hold_just_released(PlayerId::P2, &input));
    assert!(!settings.is_held_across_aim_release(PlayerId::P2, GameAction::Action1, &input));
    assert!(!settings.is_combined_hold_continuous(PlayerId::P2, GameAction::Action1, &input));
    assert!(settings.just_activated_after_aim_release(PlayerId::P2, GameAction::Action1, &input));
}

#[test]
fn local_press_before_remote_release_keeps_continuous_hold() {
    let (mut input, settings) = remote_p2_hold_setup();
    let event = WindowEvent::MouseInput {
        device_id: DeviceId::dummy(),
        state: ElementState::Pressed,
        button: MouseButton::Left,
    };
    forward_window_event(&mut input, &event, drain_browser_remote_input);
    remote_input_bridge::set_remote_player_axes(1, 0, 0.0, 0.0, 0.0, 0.0);
    drain_browser_remote_input(&mut input);
    input.process_queued_events();
    assert!(settings.aim_hold_just_released(PlayerId::P2, &input));
    assert!(settings.is_held_across_aim_release(PlayerId::P2, GameAction::Action1, &input));
    assert!(settings.is_combined_hold_continuous(PlayerId::P2, GameAction::Action1, &input));
    assert!(!settings.just_activated_after_aim_release(PlayerId::P2, GameAction::Action1, &input));
}

#[test]
fn touch_stick_reversal_endpoint_survives_same_frame_and_split_frame_grip_lift() {
    let aim_actions = [
        GameAction::Custom(0),
        GameAction::Custom(1),
        GameAction::Custom(2),
        GameAction::Custom(3),
    ];
    let run_case = |split_frames: bool| {
        let design = Vec2::new(800.0, 600.0);
        let surface = PhoneScreen::Landscape.surface();
        let controls = TouchControls::new(TouchLayout::MoveAimAction)
            .with_style(TouchStyle::Sticks)
            .with_aim_stick_hold(true)
            .with_button(GameAction::Action1, "Grip");
        let mut screen = TouchScreen::new(Some(controls), true, true);
        let presentation = screen.arrange(&surface, design);
        let aim_surface = screen.stick_bounds(true).expect("aim stick bounds");
        let (grip_surface, _) = screen.control_gesture(GameAction::Action1).expect("Grip button");
        let (scale, offset) = presentation.pointer_mapping(surface.size);
        let to_design = |point: Vec2| point * Vec2::from(scale) - Vec2::from(offset);
        let radius = aim_surface.width.min(aim_surface.height) * (0.35 - 0.145) * 0.7;
        let aim_center = aim_surface.center();
        let aim_right = aim_center + Vec2::X * radius;
        let aim_up = aim_center - Vec2::Y * radius;

        let mut input = InputHandler::new();
        input.set_pointer_mapping(scale, offset);
        let settings = InputSettings::default_two_player();
        for event in [
            InputEvent::Touch(input::TouchEvent { id: 1, phase: TouchPhase::Started, position: to_design(grip_surface) }),
            InputEvent::Touch(input::TouchEvent { id: 2, phase: TouchPhase::Started, position: to_design(aim_center) }),
            InputEvent::Touch(input::TouchEvent { id: 2, phase: TouchPhase::Moved, position: to_design(aim_right) }),
        ] {
            input.queue_event(event);
        }
        input.process_queued_events();
        screen.update(&mut input, &settings, design);
        input.end_frame();
        assert!(settings.is_active(PlayerId::P1, GameAction::Action1, &input));
        assert!(settings.is_aim_hold_active(PlayerId::P1, &input));

        input.queue_event(InputEvent::Touch(input::TouchEvent {
            id: 2,
            phase: TouchPhase::Ended,
            position: to_design(aim_up),
        }));
        if split_frames {
            input.process_queued_events();
            screen.update(&mut input, &settings, design);
            // Gameplay latches Frame 1's release_aim; Frame 2 must not override it.
            let frame_one_release = settings.release_aim(PlayerId::P1, &input).expect("frame 1 release aim");
            assert!(
                frame_one_release.1 > 0.5 && frame_one_release.0.abs() < 0.01,
                "split=true expected +Y release aim on frame 1, got {frame_one_release:?}"
            );
            input.end_frame();
        }
        input.queue_event(InputEvent::Touch(input::TouchEvent {
            id: 1,
            phase: TouchPhase::Ended,
            position: to_design(grip_surface),
        }));
        input.process_queued_events();
        screen.update(&mut input, &settings, design);
        let release = settings.combined_hold_release_aim(
            PlayerId::P1,
            GameAction::Action1,
            aim_actions,
            0.18,
            &input,
        );
        if split_frames {
            assert_eq!(release, None, "split=true keeps frame 1's latched +Y aim");
        } else {
            let release = release.expect("release aim");
            assert!(release.1 > 0.5 && release.0.abs() < 0.01, "split=false expected +Y endpoint, got {release:?}");
        }
    };

    run_case(false);
    run_case(true);
}

#[test]
fn touch_sticks_without_auto_hold_keep_rotated_aim_on_grip_release() {
    let aim_actions = [
        GameAction::Custom(0),
        GameAction::Custom(1),
        GameAction::Custom(2),
        GameAction::Custom(3),
    ];
    let design = Vec2::new(800.0, 600.0);
    let surface = PhoneScreen::Landscape.surface();
    let controls = TouchControls::new(TouchLayout::MoveAimAction)
        .with_style(TouchStyle::Sticks)
        .with_button(GameAction::Action1, "Grip");
    let mut screen = TouchScreen::new(Some(controls), true, true);
    let presentation = screen.arrange(&surface, design);
    let aim_surface = screen.stick_bounds(true).expect("aim stick bounds");
    let (grip_surface, _) = screen.control_gesture(GameAction::Action1).expect("Grip button");
    let (scale, offset) = presentation.pointer_mapping(surface.size);
    let to_design = |point: Vec2| point * Vec2::from(scale) - Vec2::from(offset);
    let radius = aim_surface.width.min(aim_surface.height) * (0.35 - 0.145) * 0.7;
    let aim_center = aim_surface.center();
    let aim_right = aim_center + Vec2::X * radius;
    let aim_up = aim_center - Vec2::Y * radius;

    let mut input = InputHandler::new();
    input.set_pointer_mapping(scale, offset);
    let settings = InputSettings::default_two_player();
    for event in [
        InputEvent::Touch(input::TouchEvent { id: 1, phase: TouchPhase::Started, position: to_design(grip_surface) }),
        InputEvent::Touch(input::TouchEvent { id: 2, phase: TouchPhase::Started, position: to_design(aim_center) }),
        InputEvent::Touch(input::TouchEvent { id: 2, phase: TouchPhase::Moved, position: to_design(aim_right) }),
    ] {
        input.queue_event(event);
    }
    input.process_queued_events();
    screen.update(&mut input, &settings, design);
    assert!(!settings.is_aim_hold_active(PlayerId::P1, &input));
    assert!(settings.is_active(PlayerId::P1, GameAction::Action1, &input));
    input.end_frame();

    input.queue_event(InputEvent::Touch(input::TouchEvent {
        id: 2,
        phase: TouchPhase::Moved,
        position: to_design(aim_up),
    }));
    input.queue_event(InputEvent::Touch(input::TouchEvent {
        id: 1,
        phase: TouchPhase::Ended,
        position: to_design(grip_surface),
    }));
    input.process_queued_events();
    screen.update(&mut input, &settings, design);
    let release = settings
        .combined_hold_release_aim(PlayerId::P1, GameAction::Action1, aim_actions, 0.18, &input)
        .expect("release aim without auto-hold");
    assert!(release.1 > 0.5 && release.0.abs() < 0.01, "expected +Y release aim, got {release:?}");
}
