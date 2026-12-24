//! A value longer than its field: shown shortened at rest, followed by its caret in edit.

use glam::Vec2;

use super::UIContext;
use crate::test_support::{focus_field, frame, idle, move_to, press_at, release, type_key, FIXTURE_FONT};
use crate::{DrawCommand, FontError, Rect};
use input::prelude::KeyCode;

const FIELD: Rect = Rect { x: 10.0, y: 10.0, width: 60.0, height: 20.0 };
const LONG: &str = "sprites/characters/wood_texture.png";

fn field(ui: &mut UIContext) -> Option<String> {
    ui.text_input("long_field", LONG, FIELD)
}

fn texts(ui: &UIContext) -> Vec<(String, f32)> {
    ui.draw_list()
        .commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Text { data, .. } => Some((data.text.clone(), data.position.x)),
            _ => None,
        })
        .collect()
}

/// The caret: the one-point-wide rect a focused field draws.
fn caret_x(ui: &UIContext) -> Option<f32> {
    ui.draw_list().commands().iter().find_map(|command| match command {
        DrawCommand::Rect { bounds, .. } if bounds.width == 1.0 => Some(bounds.x),
        _ => None,
    })
}

#[test]
fn a_value_wider_than_its_field_ends_inside_it_and_its_tooltip_carries_the_whole() -> Result<(), FontError> {
    let mut ui = UIContext::new();
    ui.load_font(FIXTURE_FONT)?;
    let mut input = input::InputHandler::new();
    frame(&mut ui, &input, field);

    let drawn = texts(&ui);
    let (shown, left) = drawn.first().expect("the value is drawn");
    assert!(shown.ends_with('…'), "shortened: {shown}");
    let font_size = ui.theme().text_input.font_size;
    assert!(left + ui.measure_text_styled(shown, font_size).x <= FIELD.right(), "and inside the field");

    move_to(&mut ui, &mut input, FIELD.center(), field);
    for _ in 0..240 {
        idle(&mut ui, &mut input, field);
    }
    assert!(texts(&ui).iter().any(|(text, _)| text == LONG), "resting on it shows the whole value");
    Ok(())
}

#[test]
fn the_caret_stays_in_view_and_a_click_lands_on_the_scrolled_text() -> Result<(), FontError> {
    let mut ui = UIContext::new();
    ui.load_font(FIXTURE_FONT)?;
    let mut input = input::InputHandler::new();

    focus_field(&mut ui, &mut input, FIELD, field);
    for key in [KeyCode::End, KeyCode::Home, KeyCode::End] {
        type_key(&mut ui, &mut input, key, field);
        let caret = caret_x(&ui).expect("a focused field draws its caret");
        assert!((FIELD.x..=FIELD.right()).contains(&caret), "{key:?} left the caret at {caret}");
    }

    // At the end of the text, a click at the field's left edge lands in the middle of
    // the value, not at its start.
    press_at(&mut ui, &mut input, Vec2::new(FIELD.x + 1.0, FIELD.center().y), field);
    release(&mut ui, &mut input, field);
    type_key(&mut ui, &mut input, KeyCode::KeyX, field);
    let committed = type_key(&mut ui, &mut input, KeyCode::Enter, field).expect("Enter commits");
    assert_eq!(committed.len(), LONG.len() + 1);
    assert!(!committed.starts_with('x'), "the click was mapped through the scroll: {committed}");
    Ok(())
}
