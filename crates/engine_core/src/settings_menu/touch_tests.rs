//! The settings with fingers: every target a finger's size, and a tap for whatever a drag does.

use common::Rect;
use glam::Vec2;
use input::GameAction;

use super::descriptor::SettingsTab;
use super::layout::SettingsLayout;
use super::rows::build_rows;
use super::tests::sample_descriptor;
use super::SettingsMenu;
use crate::contexts::GameContext;
use crate::game::Game;
use crate::game_config::GameConfig;
use crate::test_support::{GameHarness, PhoneScreen};
use crate::touch::{TouchControls, TouchLayout};

const FRAME: f32 = 1.0 / 60.0;
/// WCAG 2.2's least target size, in CSS pixels.
const LEAST_TARGET: f32 = 24.0;
/// The first row of Audio, for a game with no settings file of its own.
const MASTER_VOLUME: usize = 0;

struct SettingsGame(SettingsMenu);

impl Game for SettingsGame {
    fn update(&mut self, ctx: &mut GameContext) {
        self.0.update(ctx);
    }
}

fn harness(screen: PhoneScreen) -> GameHarness<SettingsGame> {
    let mut menu = SettingsMenu::new(sample_descriptor());
    menu.open();
    let controls = TouchControls::new(TouchLayout::DpadAction).with_button(GameAction::Action1, "Fire");
    let config = GameConfig::new("Settings").with_size(800, 600).with_touch_controls(controls);
    let mut harness = GameHarness::new(SettingsGame(menu), config);
    harness.use_phone(screen);
    harness.step(FRAME, &[]);
    harness
}

/// The open tab's layout in points, and how many of the window's units a point is.
fn layout(harness: &mut GameHarness<SettingsGame>, has_banner: bool) -> (SettingsLayout, f32) {
    harness.context(|game, ctx| {
        let rows = build_rows(game.0.active_tab, &game.0.descriptor, ctx.settings, ctx.strings).len();
        let scale = ctx.touch.menu_scale();
        (ctx.at_menu_scale(|ctx| SettingsLayout::compute(ctx.game_ui_bounds(), has_banner, has_banner, rows)), scale)
    })
}

fn middle(rect: Rect) -> Vec2 {
    rect.position() + rect.size() / 2.0
}

fn master_volume(harness: &mut GameHarness<SettingsGame>) -> f32 {
    harness.context(|_, ctx| ctx.settings.effective().master_volume)
}

#[test]
fn a_tap_sets_a_slider_and_the_pad_steps_it_so_no_drag_is_needed() {
    for screen in [PhoneScreen::Portrait, PhoneScreen::Landscape] {
        let mut harness = harness(screen);
        let (layout, scale) = layout(&mut harness, false);
        let track = layout.slider_track_rect(layout.row_rect(MASTER_VOLUME, 0.0));
        harness.tap_window((track.position() + track.size() * Vec2::new(0.25, 0.5)) * scale);
        let tapped = master_volume(&mut harness);
        assert!((tapped - 0.25).abs() < 0.05, "{screen:?}: {tapped}");

        harness.tap_control(GameAction::MoveRight);
        let stepped = master_volume(&mut harness);
        assert!(stepped > tapped, "{screen:?}: {stepped}");
        harness.tap_control(GameAction::MoveLeft);
        assert!(master_volume(&mut harness) < stepped, "{screen:?}");
    }
}

#[test]
fn a_tap_opens_a_tab_and_the_pad_reaches_its_last_row_so_no_swipe_is_needed() {
    let mut harness = harness(PhoneScreen::Portrait);
    let (audio, scale) = layout(&mut harness, false);
    harness.tap_window(middle(audio.tab_rects[SettingsTab::Controls.index()]) * scale);
    assert_eq!(harness.game().0.active_tab, SettingsTab::Controls);

    let (controls, _) = layout(&mut harness, false);
    assert!(controls.scrollbar_track.is_some(), "the tab is taller than its view");
    // Up from the first row is the last.
    harness.tap_control(GameAction::MoveUp);
    assert!(harness.game().0.scroll_offset > 0.0);

    harness.tap_window(middle(controls.back_button_rect) * scale);
    assert!(!harness.game().0.open, "a tap on Back leaves");
}

fn assert_big_enough(layout: &SettingsLayout, case: &str) {
    // A slider answers anywhere in its row's height, along its track.
    let row = layout.row_rect(MASTER_VOLUME, 0.0);
    let track = layout.slider_track_rect(row);
    let slider = Rect::new(track.x, row.y, track.width, row.height);
    let targets = layout.tab_rects.into_iter().chain([layout.back_button_rect, row, slider]).chain(layout.banner_action_rect);
    for target in targets {
        // At the menu's scale a point is a CSS pixel.
        assert!(target.size().min_element() >= LEAST_TARGET, "{case}: {target:?}");
    }
}

#[test]
fn every_target_is_big_enough_for_a_finger_on_a_phone() {
    for has_banner in [false, true] {
        for screen in [PhoneScreen::Portrait, PhoneScreen::Landscape] {
            let mut harness = harness(screen);
            let (layout, _) = layout(&mut harness, has_banner);
            assert_big_enough(&layout, &format!("{screen:?}, banner {has_banner}"));
        }
        // A picture in half a phone's screen.
        for height in 170_u16..=320 {
            let height = f32::from(height);
            let bounds = Rect::new(0.0, 0.0, height * 4.0 / 3.0, height);
            let layout = SettingsLayout::compute(bounds, has_banner, has_banner, 8);
            assert_big_enough(&layout, &format!("{height} high, banner {has_banner}"));
        }
    }
}

#[test]
fn vertical_navigation_suppresses_same_frame_horizontal_step_on_keyboard_and_gamepad() {
    use crate::test_support::InputEvent;
    use input::GamepadButton;
    use winit::keyboard::KeyCode;

    let mut keyboard = harness(PhoneScreen::Landscape);
    let before_volume = master_volume(&mut keyboard);
    let before_music = keyboard.context(|_, ctx| ctx.settings.effective().music_volume);
    keyboard.step(FRAME, &[
        InputEvent::KeyPressed(KeyCode::ArrowDown),
        InputEvent::KeyPressed(KeyCode::ArrowLeft),
    ]);
    assert_eq!(keyboard.game().0.selected_row, 1);
    assert_eq!(master_volume(&mut keyboard), before_volume);
    assert_eq!(keyboard.context(|_, ctx| ctx.settings.effective().music_volume), before_music);

    let mut gamepad = harness(PhoneScreen::Landscape);
    let before_volume = master_volume(&mut gamepad);
    let before_music = gamepad.context(|_, ctx| ctx.settings.effective().music_volume);
    gamepad.step(FRAME, &[
        InputEvent::GamepadButtonPressed(0, GamepadButton::DPadDown),
        InputEvent::GamepadButtonPressed(0, GamepadButton::DPadLeft),
    ]);
    assert_eq!(gamepad.game().0.selected_row, 1);
    assert_eq!(master_volume(&mut gamepad), before_volume);
    assert_eq!(gamepad.context(|_, ctx| ctx.settings.effective().music_volume), before_music);
}
