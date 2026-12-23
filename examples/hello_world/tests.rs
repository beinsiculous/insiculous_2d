//! The demo's update loop through the real headless runner.

use engine_core::prelude::*;
use engine_core::test_support::{GameHarness, InputEvent};
use input::PlayerSource;
use winit::event::MouseButton;

use super::platformer::{PlatformerGame, ASSET_BASE};

const FRAME: f32 = 1.0 / 60.0;

fn demo() -> GameHarness<PlatformerGame> {
    let config = GameConfig::new("demo shortcuts").with_asset_base_path(ASSET_BASE).with_locales_dir("locales");
    let mut harness = GameHarness::new(PlatformerGame::new(), config);
    harness.step(FRAME, &[]);
    harness
}

fn locale_after_pressing_l(harness: &mut GameHarness<PlatformerGame>) -> String {
    harness.step(FRAME, &[InputEvent::KeyPressed(KeyCode::KeyL)]);
    harness.context(|_, ctx| ctx.strings.current_locale().to_string())
}

#[test]
fn a_demo_shortcut_yields_to_a_player_who_binds_its_key_to_gameplay() {
    let mut unbound = demo();
    let starting_locale = unbound.context(|_, ctx| ctx.strings.current_locale().to_string());
    assert_ne!(locale_after_pressing_l(&mut unbound), starting_locale, "the shortcut works while free");

    let mut rebound = demo();
    rebound.context(|_, ctx| {
        let player = ctx.players.player_mut(PlayerId::P1).expect("the first player exists");
        player.bind(GameAction::Action1, PlayerSource::Keyboard(KeyCode::KeyL));
    });
    assert_eq!(locale_after_pressing_l(&mut rebound), starting_locale);
}

#[test]
fn the_click_that_resumes_the_demo_never_moves_the_volume_slider_beneath_it() {
    let config = GameConfig::new("resume click")
        .with_size(400, 280)
        .with_asset_base_path(ASSET_BASE)
        .with_locales_dir("locales");
    let mut harness = GameHarness::new(PlatformerGame::new(), config);
    harness.step(FRAME, &[]);
    let volume = harness.context(|_, ctx| ctx.settings.effective().master_volume);

    harness.step(FRAME, &[InputEvent::KeyPressed(KeyCode::Escape)]);
    harness.step(FRAME, &[InputEvent::KeyReleased(KeyCode::Escape)]);
    harness.step(FRAME, &[InputEvent::MouseMoved(100.0, 120.0)]);
    assert_eq!(harness.context(|_, ctx| ctx.time_scale), 0.0, "the menu is open");
    harness.step(FRAME, &[InputEvent::MouseButtonPressed(MouseButton::Left)]);
    harness.step(FRAME, &[InputEvent::MouseMoved(60.0, 120.0)]);
    harness.step(FRAME, &[InputEvent::MouseButtonReleased(MouseButton::Left)]);

    assert_eq!(harness.context(|_, ctx| ctx.time_scale), 1.0, "the click resumed");
    assert_eq!(harness.context(|_, ctx| ctx.settings.effective().master_volume), volume);
}
