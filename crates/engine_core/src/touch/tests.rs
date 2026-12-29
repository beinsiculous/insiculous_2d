//! A game played with fingers, through the engine's real frame.

use glam::Vec2;
use input::{GameAction, InputEvent, PlayerId, TouchPhase};
use winit::event::WindowEvent;
use winit::keyboard::KeyCode;

use super::{TouchControls, TouchLayout};
use crate::test_support::{GameHarness, PhoneScreen};
use crate::contexts::GameContext;
use crate::{Game, GameConfig, MenuInput, MenuPanel, PauseAction, PauseMenu, SettingsDescriptor};

const FRAME: f32 = 1.0 / 60.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Screen {
    #[default]
    Title,
    /// Laid out exactly like the title, so a tap that leaked through would press a row.
    Select,
    Playing,
}

#[derive(Default)]
struct TouchGame {
    screen: Screen,
    chosen: Vec<u8>,
    fired: usize,
    moved: Vec2,
    pause: Option<PauseMenu>,
    restarts: usize,
    resizes: usize,
    scrolled: f32,
}

fn panel(ctx: &GameContext) -> MenuPanel {
    MenuPanel::new("MENU", ctx.window_size / 2.0, 360.0, 4).scaled(ctx.touch.menu_scale())
}

impl Game for TouchGame {
    fn board_swipes(&self) -> bool {
        self.screen == Screen::Playing
    }

    fn on_resize(&mut self, _width: u32, _height: u32) {
        self.resizes += 1;
    }

    fn update(&mut self, ctx: &mut GameContext) {
        self.scrolled += ctx.input.mouse().wheel_delta();
        match self.screen {
            Screen::Title | Screen::Select => {
                let menu = MenuInput::read(ctx.input);
                let clicked = panel(ctx).mouse_select(ctx.input).clicked;
                if menu.back {
                    self.screen = Screen::Title;
                } else if let Some(row) = clicked {
                    self.chosen.push(row);
                    self.screen = if self.screen == Screen::Title { Screen::Select } else { Screen::Playing };
                }
            }
            Screen::Playing => {
                let pause = self.pause.get_or_insert_with(|| PauseMenu::with_settings(SettingsDescriptor::new()));
                match pause.update_with_settings(ctx) {
                    PauseAction::Restart => self.restarts += 1,
                    PauseAction::Idle if !pause.is_active() => {
                        self.fired += usize::from(ctx.players.just_activated(PlayerId::P1, GameAction::Action1, ctx.input));
                        self.moved = Vec2::new(
                            ctx.players.move_x(PlayerId::P1, ctx.input),
                            ctx.players.move_y(PlayerId::P1, ctx.input),
                        );
                    }
                    _ => {}
                }
            }
        }
    }
}

fn harness_with(layout: TouchLayout, screen: PhoneScreen) -> GameHarness<TouchGame> {
    let controls = TouchControls::new(layout).with_button(GameAction::Action1, "Fire");
    let config = GameConfig::new("Touch").with_size(800, 600).with_touch_controls(controls);
    let mut harness = GameHarness::new(TouchGame::default(), config);
    harness.use_phone(screen);
    harness.step(FRAME, &[]);
    harness
}

fn harness() -> GameHarness<TouchGame> {
    harness_with(TouchLayout::DpadAction, PhoneScreen::Portrait)
}

fn playing(screen: PhoneScreen) -> GameHarness<TouchGame> {
    let mut harness = harness_with(TouchLayout::DpadAction, screen);
    harness.context(|game, _| game.screen = Screen::Playing);
    harness
}

fn row(harness: &mut GameHarness<TouchGame>, index: usize) -> Vec2 {
    harness.context(|_, ctx| {
        let row = panel(ctx).row_rect(index);
        row.position() + row.size() / 2.0
    })
}

#[test]
fn a_tap_opens_one_row_and_never_a_row_of_the_screen_it_opened() {
    for screen in [PhoneScreen::Portrait, PhoneScreen::Landscape] {
        let mut harness = harness_with(TouchLayout::DpadAction, screen);
        let second = row(&mut harness, 1);

        harness.finger(1, TouchPhase::Started, harness.on_phone(second));
        harness.step(FRAME, &[]);
        assert_eq!(harness.game().screen, Screen::Title, "a finger still down has chosen nothing");
        harness.finger(1, TouchPhase::Ended, harness.on_phone(second));
        for _ in 0..5 {
            harness.step(FRAME, &[]);
        }
        assert_eq!(harness.game().screen, Screen::Select);
        assert_eq!(harness.game().chosen, [1], "one tap, one row");

        harness.tap_control(GameAction::Menu);
        assert_eq!(harness.game().screen, Screen::Title, "the Menu button is Back in a menu");
        assert_eq!(harness.game().chosen, [1], "and it confirms nothing");
    }
}

#[test]
fn a_tap_down_and_up_between_two_frames_still_counts_once() {
    let mut harness = harness();
    let first = row(&mut harness, 0);
    let position = harness.on_phone(first);
    harness.finger(4, TouchPhase::Started, position);
    harness.finger(4, TouchPhase::Ended, position);
    harness.step(FRAME, &[]);
    assert_eq!(harness.game().chosen, [0]);

    let mut harness = playing(PhoneScreen::Portrait);
    let fire = harness.control_for(GameAction::Action1);
    harness.finger(4, TouchPhase::Started, fire);
    harness.finger(4, TouchPhase::Ended, fire);
    harness.step(FRAME, &[]);
    harness.step(FRAME, &[]);
    assert_eq!(harness.game().fired, 1);
}

#[test]
fn a_drag_and_a_cancelled_finger_press_nothing() {
    let mut harness = harness();
    let first = row(&mut harness, 0);
    let position = harness.on_phone(first);
    harness.finger(1, TouchPhase::Started, position);
    harness.finger(1, TouchPhase::Cancelled, position);
    harness.step(FRAME, &[]);
    assert!(harness.game().chosen.is_empty(), "cancelled");

    harness.finger(2, TouchPhase::Started, position);
    harness.finger(2, TouchPhase::Moved, position + Vec2::new(0.0, 60.0));
    harness.finger(2, TouchPhase::Moved, position);
    harness.finger(2, TouchPhase::Ended, position);
    harness.step(FRAME, &[]);
    assert!(harness.game().chosen.is_empty(), "dragged away and back");
}

#[test]
fn two_fingers_move_and_fire_together_and_lift_apart() {
    for screen in [PhoneScreen::Portrait, PhoneScreen::Landscape] {
        let mut harness = playing(screen);
        let left = harness.control_for(GameAction::MoveLeft);
        let up = harness.control_for(GameAction::MoveUp);
        let fire = harness.control_for(GameAction::Action1);

        harness.finger(1, TouchPhase::Started, left);
        harness.step(FRAME, &[]);
        assert_eq!(harness.game().moved, Vec2::new(-1.0, 0.0));
        harness.finger(2, TouchPhase::Started, fire);
        harness.step(FRAME, &[]);
        assert_eq!((harness.game().fired, harness.game().moved.x), (1, -1.0));

        harness.finger(2, TouchPhase::Ended, fire);
        harness.finger(1, TouchPhase::Moved, up);
        harness.step(FRAME, &[]);
        assert_eq!(harness.game().moved, Vec2::new(0.0, 1.0), "the finger slid to another direction");
        harness.finger(1, TouchPhase::Ended, up);
        harness.step(FRAME, &[]);
        assert_eq!(harness.game().moved, Vec2::ZERO);
    }
}

#[test]
fn a_cancelled_touch_lost_focus_and_a_turned_phone_each_let_go() {
    type Interruption = fn(&mut GameHarness<TouchGame>, Vec2);
    let interruptions: [(&str, Interruption); 5] = [
        ("cancelled", |harness, position| harness.finger(1, TouchPhase::Cancelled, position)),
        ("lost focus", |harness, _| harness.handle_window_event(&WindowEvent::Focused(false))),
        ("a hidden tab", |harness, _| harness.handle_window_event(&WindowEvent::Occluded(true))),
        ("put away", |harness, _| {
            harness.suspend();
            harness.resume();
        }),
        ("turned", |harness, _| harness.use_phone(PhoneScreen::Landscape)),
    ];
    for (what, interrupt) in interruptions {
        let mut harness = playing(PhoneScreen::Portrait);
        let left = harness.control_for(GameAction::MoveLeft);
        harness.finger(1, TouchPhase::Started, left);
        harness.step(FRAME, &[]);
        assert_eq!(harness.game().moved.x, -1.0);

        interrupt(&mut harness, left);
        harness.step(FRAME, &[]);
        assert_eq!(harness.input().touches().controls().action_mask(), 0, "{what}");
        harness.finger(1, TouchPhase::Moved, left);
        harness.step(FRAME, &[]);
        assert_eq!(harness.input().touches().controls().action_mask(), 0, "{what}: a resting finger holds nothing");
    }
}

#[test]
fn a_match_pauses_resumes_and_restarts_by_touch() {
    let mut harness = playing(PhoneScreen::Portrait);
    harness.step(FRAME, &[]);
    let paused = |harness: &GameHarness<TouchGame>| harness.game().pause.as_ref().is_some_and(PauseMenu::is_active);

    harness.tap_control(GameAction::Menu);
    assert!(paused(&harness));
    harness.tap_control(GameAction::Menu);
    assert!(!paused(&harness), "the same button resumes");

    harness.tap_control(GameAction::Menu);
    // Resume, Settings, Restart: down twice, then the action button.
    harness.tap_control(GameAction::MoveDown);
    harness.tap_control(GameAction::MoveDown);
    harness.tap_control(GameAction::Action1);
    assert_eq!((harness.game().restarts, paused(&harness)), (1, false));
}

#[test]
fn leaving_the_screen_pauses_a_match_played_by_touch_only() {
    let mut harness = playing(PhoneScreen::Portrait);
    harness.step(FRAME, &[]);
    harness.handle_window_event(&WindowEvent::Focused(false));
    harness.step(FRAME, &[]);
    assert!(harness.game().pause.as_ref().is_some_and(PauseMenu::is_active));

    let mut desk = GameHarness::new(TouchGame { screen: Screen::Playing, ..TouchGame::default() }, GameConfig::new("Desk"));
    desk.step(FRAME, &[]);
    desk.handle_window_event(&WindowEvent::Focused(false));
    desk.step(FRAME, &[]);
    assert!(!desk.game().pause.as_ref().is_some_and(PauseMenu::is_active), "a desktop match plays on");
}

#[test]
fn a_match_put_away_falls_silent_and_comes_back_paused() {
    let mut harness = playing(PhoneScreen::Portrait);
    harness.step(FRAME, &[]);
    harness.suspend();
    assert!(harness.audio_mut().is_suspended());
    harness.resume();
    harness.step(FRAME, &[]);
    assert!(!harness.audio_mut().is_suspended());
    assert!(harness.game().pause.as_ref().is_some_and(PauseMenu::is_active));
}

#[test]
fn a_finger_that_lands_as_the_controls_go_away_is_not_lost() {
    let mut harness = harness();
    let left = harness.control_for(GameAction::MoveLeft);
    harness.step(FRAME, &[InputEvent::KeyPressed(KeyCode::KeyW)]);
    harness.finger(1, TouchPhase::Started, left);
    harness.step(FRAME, &[]);
    assert_eq!(harness.input().touches().contacts().len(), 1);
    assert!(harness.touch_controls_shown());
}

#[test]
fn a_finger_that_sets_off_across_never_scrolls() {
    for (way, scrolls) in [(Vec2::new(60.0, 10.0), false), (Vec2::new(10.0, 60.0), true)] {
        let mut harness = harness();
        let first = row(&mut harness, 0);
        let start = harness.on_phone(first);
        harness.finger(1, TouchPhase::Started, start);
        harness.finger(1, TouchPhase::Moved, start + way);
        harness.finger(1, TouchPhase::Moved, start + way + Vec2::new(0.0, 30.0));
        harness.step(FRAME, &[]);
        assert_eq!(harness.game().scrolled != 0.0, scrolls, "{way:?}");
    }
}

#[test]
fn a_phones_hidden_tab_is_silent_and_a_desktops_is_not() {
    let mut phone = playing(PhoneScreen::Portrait);
    let mut desk = GameHarness::new(TouchGame::default(), GameConfig::new("Desk"));
    for (harness, silent) in [(&mut phone, true), (&mut desk, false)] {
        harness.step(FRAME, &[InputEvent::KeyPressed(KeyCode::KeyA)]);
        harness.handle_window_event(&WindowEvent::Occluded(true));
        assert_eq!(harness.audio_mut().is_suspended(), silent);
        harness.step(FRAME, &[]);
        assert!(!harness.input().is_key_pressed(KeyCode::KeyA), "a held key is let go");
        harness.handle_window_event(&WindowEvent::Occluded(false));
        assert!(!harness.audio_mut().is_suspended());
    }
}

#[test]
fn the_other_players_keys_and_assigned_pad_leave_the_first_finger_ready() {
    use input::{GamepadButton, PlayerSource};

    for screen in [PhoneScreen::Portrait, PhoneScreen::Landscape] {
        let mut harness = playing(screen);
        let fire = harness.control_for(GameAction::Action1);
        harness.context(|_, ctx| {
            ctx.players.assign_pad(PlayerId::P2, Some(7));
            let bindings = ctx.players.player_mut(PlayerId::P2).unwrap();
            bindings.bind(GameAction::MoveRight, PlayerSource::Keyboard(KeyCode::KeyL));
        });
        for event in [
            InputEvent::KeyPressed(KeyCode::ArrowRight),
            InputEvent::KeyPressed(KeyCode::KeyL),
            InputEvent::KeyPressed(KeyCode::Escape),
            InputEvent::KeyPressed(KeyCode::Slash),
            InputEvent::KeyPressed(KeyCode::ControlRight),
            InputEvent::GamepadButtonPressed(2, GamepadButton::A),
            InputEvent::GamepadButtonPressed(7, GamepadButton::A),
        ] {
            harness.step(FRAME, &[event]);
            harness.step(FRAME, &[]);
            assert!(harness.touch_controls_shown());
            assert_eq!(harness.control_for(GameAction::Action1), fire);
        }
        harness.tap_control(GameAction::Action1);
        assert_eq!(harness.game().fired, 1);
        harness.step(FRAME, &[InputEvent::GamepadButtonPressed(0, GamepadButton::A)]);
        harness.step(FRAME, &[]);
        assert!(!harness.touch_controls_shown());
    }
}

#[test]
fn solo_alternate_keys_drive_the_game_without_dismissing_the_pad() {
    let mut harness = playing(PhoneScreen::Landscape);
    harness.step(
        FRAME,
        &[
            InputEvent::KeyPressed(KeyCode::ArrowRight),
            InputEvent::KeyPressed(KeyCode::Enter),
        ],
    );
    harness.context(|_, ctx| {
        let players = ctx.players.for_match(true);
        // A completed frame retains held controls, but has consumed the press edges.
        assert_eq!(players.move_x(PlayerId::P2, ctx.input), 1.);
        assert!(players.is_active(PlayerId::P2, GameAction::Action1, ctx.input));
    });
    harness.step(FRAME, &[]);
    assert!(harness.touch_controls_shown());
}

#[test]
fn a_keyboard_puts_the_controls_away_and_a_finger_brings_them_back() {
    let mut harness = harness();
    let first = row(&mut harness, 0);
    assert!(harness.touch_controls_shown());

    harness.step(FRAME, &[InputEvent::KeyPressed(KeyCode::KeyW), InputEvent::KeyReleased(KeyCode::KeyW)]);
    harness.step(FRAME, &[]);
    assert!(!harness.touch_controls_shown());
    let scale = harness.context(|_, ctx| ctx.touch.menu_scale());
    assert!(scale > 1.9, "the picture is still placed and still small: {scale}");

    let position = harness.on_phone(first);
    harness.finger(1, TouchPhase::Started, position);
    harness.step(FRAME, &[]);
    assert!(!harness.touch_controls_shown(), "nothing moves under a finger");
    harness.finger(1, TouchPhase::Ended, position);
    harness.step(FRAME, &[]);
    assert_eq!(harness.game().chosen, [0], "and that tap pressed the row it was on");
    harness.step(FRAME, &[]);
    assert!(harness.touch_controls_shown());
}

#[test]
fn the_games_window_keeps_its_size_and_a_desktop_keeps_its_frame() {
    let mut harness = harness();
    assert_eq!(harness.context(|_, ctx| ctx.window_size), Vec2::new(800.0, 600.0));
    assert_eq!(harness.game().resizes, 0);
    let drawn = harness.ui_commands().len();
    assert!(drawn > 0, "the controls are drawn");

    let mut desk = GameHarness::new(TouchGame::default(), GameConfig::new("Desk"));
    desk.step(FRAME, &[]);
    assert!(desk.ui_commands().is_empty());
    desk.finger(1, TouchPhase::Started, Vec2::new(400.0, 300.0));
    desk.finger(1, TouchPhase::Ended, Vec2::new(400.0, 300.0));
    desk.step(FRAME, &[]);
    assert!(desk.game().chosen.is_empty(), "a game that declares no controls ignores touches");
}

#[test]
fn a_menu_row_and_its_settings_are_a_finger_high_on_a_phone() {
    for screen in [PhoneScreen::Portrait, PhoneScreen::Landscape] {
        let mut harness = harness_with(TouchLayout::DpadAction, screen);
        let points_per_unit = harness.context(|_, ctx| {
            let bounds = panel(ctx).panel_rect();
            assert!(bounds.x >= 0.0 && bounds.y >= 0.0, "{screen:?}: {bounds:?}");
            assert!(bounds.x + bounds.width <= 800.0 && bounds.y + bounds.height <= 600.0, "{screen:?}: {bounds:?}");
            1.0 / ctx.touch.menu_scale()
        });
        let height = harness.context(|_, ctx| panel(ctx).row_rect(0).height);
        assert!(height * points_per_unit >= 24.0, "{screen:?}: {}", height * points_per_unit);
    }
}

#[test]
fn a_second_finger_on_the_picture_never_becomes_the_pointer() {
    let mut harness = harness();
    let (first, second) = (row(&mut harness, 0), row(&mut harness, 1));
    harness.finger(1, TouchPhase::Started, harness.on_phone(first));
    harness.finger(2, TouchPhase::Started, harness.on_phone(second));
    harness.step(FRAME, &[]);
    harness.finger(1, TouchPhase::Cancelled, harness.on_phone(first));
    harness.finger(2, TouchPhase::Ended, harness.on_phone(second));
    harness.step(FRAME, &[]);
    assert!(harness.game().chosen.is_empty());
}

#[test]
fn hud_font_size_holds_a_css_point_floor_on_a_phone_and_leaves_desktop_unchanged() {
    let mut phone = harness_with(TouchLayout::DpadAction, PhoneScreen::Portrait);
    phone.context(|_, ctx| {
        let scale = ctx.touch.menu_scale();
        let sized = ctx.touch.hud_font_size(14.0, 12.0);
        assert!(sized / scale >= 12.0, "portrait phone HUD font is {} CSS px", sized / scale);
    });

    let mut desk = GameHarness::new(TouchGame::default(), GameConfig::new("Desk"));
    desk.step(FRAME, &[]);
    desk.context(|_, ctx| {
        assert_eq!(ctx.touch.hud_font_size(14.0, 12.0), 14.0);
        assert_eq!(ctx.touch.hud_font_size(11.0, 12.0), 11.0);
    });
}

#[test]
#[should_panic(expected = "gesture_for")]
fn control_for_rejects_floating_sticks_while_gesture_for_and_buttons_work() {
    let config = GameConfig::new("Sticks")
        .with_size(800, 600)
        .with_touch_controls(
            TouchControls::new(TouchLayout::MoveAimAction)
                .with_style(crate::touch::TouchStyle::Sticks)
                .with_button(GameAction::Action1, "Grip"),
        );
    let mut harness = GameHarness::new(TouchGame::default(), config);
    harness.use_phone(PhoneScreen::Landscape);
    harness.step(FRAME, &[]);
    let _grip = harness.control_for(GameAction::Action1);
    let (start, active) = harness.gesture_for(GameAction::MoveUp);
    assert_ne!(start, active);
    let _ = harness.control_for(GameAction::MoveUp);
}

#[test]
fn move_stick_dims_when_returned_to_origin_while_aim_stick_stays_lit() {
    let controls = TouchControls::new(TouchLayout::MoveAimAction)
        .with_style(crate::touch::TouchStyle::Sticks)
        .with_button(GameAction::Action1, "Grip");
    let design = Vec2::new(800.0, 600.0);
    let mut screen = super::screen::TouchScreen::new(Some(controls), true, true);
    screen.arrange(&PhoneScreen::Landscape.surface(), design);
    let players = input::InputSettings::default_two_player();
    let mut input = input::InputHandler::new();

    let is_lit = |screen: &super::screen::TouchScreen, is_aim: bool| {
        screen
            .controls_with_holds()
            .find_map(|(control, _, visual)| {
                let matches_role = matches!(
                    (is_aim, &control.kind),
                    (false, super::placement::ControlKind::Stick { role: super::placement::StickRole::Move })
                        | (true, super::placement::ControlKind::Stick { role: super::placement::StickRole::Aim { .. } })
                );
                matches_role.then(|| visual.is_some_and(|stick| stick.lit))
            })
            .unwrap_or(false)
    };
    let send = |screen: &mut super::screen::TouchScreen, input: &mut input::InputHandler, id, phase, position| {
        input.queue_event(InputEvent::Touch(input::TouchEvent { id, phase, position }));
        input.process_queued_events();
        screen.update(input, &players, design);
        input.end_frame();
    };

    let stick_rect = |screen: &super::screen::TouchScreen, is_aim: bool| {
        screen
            .controls_with_holds()
            .find_map(|(control, _, _)| {
                let matches_role = matches!(
                    (is_aim, &control.kind),
                    (false, super::placement::ControlKind::Stick { role: super::placement::StickRole::Move })
                        | (true, super::placement::ControlKind::Stick { role: super::placement::StickRole::Aim { .. } })
                );
                matches_role.then_some(control.bounds)
            })
            .expect("stick bounds")
    };
    let move_bounds = stick_rect(&screen, false);
    let aim_bounds = stick_rect(&screen, true);
    let move_step = move_bounds.width.min(move_bounds.height) * (0.35 - 0.145) * 0.7;
    let aim_step = aim_bounds.width.min(aim_bounds.height) * (0.35 - 0.145) * 0.7;

    send(&mut screen, &mut input, 1, TouchPhase::Started, move_bounds.center());
    send(&mut screen, &mut input, 1, TouchPhase::Moved, move_bounds.center() + Vec2::X * move_step);
    assert!(is_lit(&screen, false), "deflected move stick lights up");
    send(&mut screen, &mut input, 1, TouchPhase::Moved, move_bounds.center());
    assert!(!is_lit(&screen, false), "move stick dims when returned to origin");

    send(&mut screen, &mut input, 2, TouchPhase::Started, aim_bounds.center());
    send(&mut screen, &mut input, 2, TouchPhase::Moved, aim_bounds.center() + Vec2::X * aim_step);
    assert!(is_lit(&screen, true), "deflected aim stick lights up");
    send(&mut screen, &mut input, 2, TouchPhase::Moved, aim_bounds.center());
    assert!(is_lit(&screen, true), "aim stick stays lit while grip remains latched");
}

#[test]
fn focus_loss_followed_by_same_frame_touch_start_does_not_resurrect_old_stick() {
    let controls = TouchControls::new(TouchLayout::MoveAimAction)
        .with_style(crate::touch::TouchStyle::Sticks)
        .with_aim_stick_hold(true)
        .with_button(GameAction::Action1, "Grip");
    let design = Vec2::new(800.0, 600.0);
    let mut screen = super::screen::TouchScreen::new(Some(controls), true, true);
    screen.arrange(&PhoneScreen::Landscape.surface(), design);
    let players = input::InputSettings::default_two_player();
    let mut input = input::InputHandler::new();
    let aim_bounds = screen
        .controls_with_holds()
        .find_map(|(control, _, _)| {
            matches!(
                control.kind,
                super::placement::ControlKind::Stick {
                    role: super::placement::StickRole::Aim { .. }
                }
            )
            .then_some(control.bounds)
        })
        .expect("aim stick bounds");
    let center = aim_bounds.center();
    let step = aim_bounds.width.min(aim_bounds.height) * (0.35 - 0.145) * 0.7;

    input.queue_event(InputEvent::Touch(input::TouchEvent {
        id: 1,
        phase: TouchPhase::Started,
        position: center,
    }));
    input.queue_event(InputEvent::Touch(input::TouchEvent {
        id: 1,
        phase: TouchPhase::Moved,
        position: center + Vec2::X * step,
    }));
    input.process_queued_events();
    screen.update(&mut input, &players, design);
    input.end_frame();
    assert!(players.is_aim_hold_active(PlayerId::P1, &input));

    // Focus loss and a new finger touchdown arrive together in one event batch.
    input.queue_event(InputEvent::FocusLost);
    input.queue_event(InputEvent::Touch(input::TouchEvent {
        id: 2,
        phase: TouchPhase::Started,
        position: center,
    }));
    input.process_queued_events();
    screen.update(&mut input, &players, design);
    input.end_frame();
    assert!(!players.is_aim_hold_active(PlayerId::P1, &input));
    assert_eq!(players.aim(PlayerId::P1, [GameAction::Custom(0), GameAction::Custom(1), GameAction::Custom(2), GameAction::Custom(3)], 0.18, &input), (0.0, 0.0));

    // Dragging the new finger engages the aim stick cleanly.
    input.queue_event(InputEvent::Touch(input::TouchEvent {
        id: 2,
        phase: TouchPhase::Moved,
        position: center - Vec2::Y * step,
    }));
    input.process_queued_events();
    screen.update(&mut input, &players, design);
    assert!(players.is_aim_hold_active(PlayerId::P1, &input));
    let aim = players.aim(
        PlayerId::P1,
        [GameAction::Custom(0), GameAction::Custom(1), GameAction::Custom(2), GameAction::Custom(3)],
        0.18,
        &input,
    );
    assert!(aim.1 > 0.5 && aim.0.abs() < 0.01, "expected upward aim from new finger, got {aim:?}");
}

#[path = "swipe_tests.rs"]
mod swipe_tests;
