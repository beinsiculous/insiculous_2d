//! Inspector field entry and scroll reveal through the editor's key handler.

use editor::{FieldId, PanelId};
use engine_core::{test_support::GameHarness, GameConfig};
use glam::Vec2;
use input::InputEvent;
use winit::keyboard::KeyCode;

use super::{test_support::{editor_game, DummyGame}, EditorGame};

const STEP: f32 = 1.0 / 60.0;

fn inspector_with_many_fields() -> GameHarness<EditorGame<DummyGame>> {
    let mut harness = GameHarness::new(editor_game(), GameConfig { width: 1280, height: 340, ..Default::default() });
    harness.context(|game, ctx| {
        let entity = ctx.world.create_entity();
        ctx.world.add_component(&entity, ecs::Name::new("First field")).unwrap();
        ctx.world.add_component(&entity, common::Transform2D::new(Vec2::ZERO)).unwrap();
        ctx.world.add_component(&entity, ecs::sprite_components::Sprite::new(0)).unwrap();
        ctx.world.add_component(&entity, physics::components::RigidBody::default()).unwrap();
        ctx.world.add_component(&entity, physics::components::Collider::default()).unwrap();
        game.editor.selection.select(entity);
    });
    harness.step(STEP, &[]);
    let inspector = harness.game().editor.dock_area.get_panel(PanelId::INSPECTOR).unwrap();
    assert!(inspector.content_bounds().height > 100.0);
    harness
}

#[test]
fn tab_enters_the_inspector_from_its_tab_strip_and_again_after_escape() {
    let mut harness = inspector_with_many_fields();
    for _ in 0..2 {
        harness.step(STEP, &[InputEvent::KeyPressed(KeyCode::F6)]);
        harness.step(STEP, &[InputEvent::KeyReleased(KeyCode::F6)]);
    }
    assert_eq!(harness.game().editor.dock_area.focused_tab(), Some(PanelId::INSPECTOR));

    for _ in 0..2 {
        harness.step(STEP, &[InputEvent::KeyPressed(KeyCode::Tab)]);
        harness.step(STEP, &[InputEvent::KeyReleased(KeyCode::Tab)]);
        assert!(harness.context(|_, ctx| ctx.ui.is_focused(FieldId::new(0, 0, 0))));
        assert_eq!(harness.game().editor.dock_area.focused_tab(), None);
        harness.step(STEP, &[InputEvent::KeyPressed(KeyCode::Escape)]);
        harness.step(STEP, &[InputEvent::KeyReleased(KeyCode::Escape)]);
        assert!(!harness.context(|_, ctx| ctx.ui.wants_keyboard()));
    }
}

#[test]
fn shift_tab_reveals_the_last_field_and_forward_tab_reveals_the_first() {
    let mut harness = inspector_with_many_fields();
    let first = FieldId::new(0, 0, 0);
    harness.step(STEP, &[
        InputEvent::KeyPressed(KeyCode::ShiftLeft),
        InputEvent::KeyPressed(KeyCode::Tab),
        InputEvent::KeyReleased(KeyCode::ShiftLeft),
    ]);
    let last_field_offset = harness.game().editor.inspector_scroll.offset();
    assert!(last_field_offset > 100.0, "reveal the field below the fold");
    assert!(harness.context(|_, ctx| ctx.ui.focused_widget().is_none()), "scroll before accepting text");
    harness.step(STEP, &[InputEvent::KeyReleased(KeyCode::Tab)]);
    assert!(harness.context(|_, ctx| ctx.ui.wants_keyboard() && !ctx.ui.is_focused(first)));

    harness.step(STEP, &[InputEvent::KeyPressed(KeyCode::Tab)]);
    assert!(harness.game().editor.inspector_scroll.offset() < last_field_offset);
    assert!(harness.context(|_, ctx| ctx.ui.focused_widget().is_none()), "scroll before entering the first field");
    harness.step(STEP, &[InputEvent::KeyReleased(KeyCode::Tab)]);
    assert!(harness.context(|_, ctx| ctx.ui.is_focused(first)));
}

#[test]
fn changing_selection_during_entry_cannot_focus_the_same_widget_id_on_another_entity() {
    let mut harness = inspector_with_many_fields();
    harness.step(STEP, &[InputEvent::KeyPressed(KeyCode::Tab)]);
    harness.context(|game, ctx| {
        let entity = ctx.world.create_entity();
        ctx.world.add_component(&entity, ecs::Name::new("Same widget, different entity")).unwrap();
        game.editor.selection.select(entity);
    });
    harness.step(STEP, &[InputEvent::KeyReleased(KeyCode::Tab)]);
    assert!(harness.context(|_, ctx| ctx.ui.focused_widget().is_none()));

    harness.step(STEP, &[InputEvent::KeyPressed(KeyCode::Tab)]);
    harness.step(STEP, &[InputEvent::KeyReleased(KeyCode::Tab)]);
    assert!(harness.context(|_, ctx| ctx.ui.is_focused(FieldId::new(0, 0, 0))));
}

#[test]
fn operating_system_tab_chords_leave_the_inspector_unfocused() {
    let mut harness = inspector_with_many_fields();
    for modifier in [KeyCode::AltLeft, KeyCode::SuperLeft, KeyCode::ControlLeft] {
        harness.step(STEP, &[InputEvent::KeyPressed(modifier), InputEvent::KeyPressed(KeyCode::Tab)]);
        harness.step(STEP, &[InputEvent::KeyReleased(KeyCode::Tab), InputEvent::KeyReleased(modifier)]);
        assert!(!harness.context(|_, ctx| ctx.ui.wants_keyboard()), "{modifier:?} + Tab belongs outside the Inspector");
    }
}
