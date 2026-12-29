//! Swipe settings and interaction with modal screens.
use super::*;
use crate::touch::TouchStyle;

#[test]
fn saved_gestures_are_independent_of_default_but_require_a_matching_layout() {
    use TouchStyle::*;
    for style in [Dpads, Sticks, Swipes] {
        for default in [Dpads, Sticks, Swipes] {
            assert_eq!(TouchStyle::from_setting(style.as_str(), default), style);
        }
        assert_eq!(style.for_layout(TouchLayout::DpadAction), style);
    }
    assert_eq!(Swipes.for_layout(TouchLayout::MoveAimAction), Dpads);
    assert_eq!(Sticks.for_layout(TouchLayout::MoveAimAction), Sticks);
}

#[test]
fn a_modal_pause_keeps_its_taps_even_if_the_game_still_requests_board_swipes() {
    let controls = TouchControls::new(TouchLayout::DpadAction).with_style(TouchStyle::Swipes);
    let config = GameConfig::new("Swipe").with_size(800, 600).with_touch_controls(controls);
    let mut run = GameHarness::new(TouchGame { screen: Screen::Playing, ..Default::default() }, config);
    run.use_phone(PhoneScreen::Portrait);
    run.steps(2, FRAME);
    run.tap_control(GameAction::Menu);
    assert!(run.game().pause.as_ref().unwrap().is_active());
    let resume = run.context(|game, ctx| game.pause.as_ref().unwrap().row_centre(ctx, crate::pause::PauseRow::Resume));
    run.tap_window(resume);
    assert!(!run.game().pause.as_ref().unwrap().is_active());
}
