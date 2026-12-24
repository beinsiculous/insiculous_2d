//! A compound collider's parts in the inspector: what each row edits, and which ids the rows keep.

use glam::Vec2;
use input::prelude::KeyCode;
use physics::components::{Collider, ColliderShape};

use super::edit_collider;
use crate::component_editors::ComponentEdit;
use crate::test_support::{click_through, drawn_text, extras, frame, text_center};
use crate::{DragDropState, EditableFieldStyle, EditableInspector, FieldId};

const ORIGIN: Vec2 = Vec2::new(10.0, 10.0);

fn collider_rows(ui: &mut ui::UIContext, collider: &Collider, read_only: bool) -> Option<ComponentEdit<Collider>> {
    let mut drag_drop = DragDropState::new();
    let mut inspector_state = crate::InspectorState::default();
    let style = EditableFieldStyle::default();
    let mut inspector = EditableInspector::new(ui, &style, ORIGIN.x, ORIGIN.y).with_read_only(read_only);
    edit_collider(&mut inspector, collider, &mut extras(&mut drag_drop, &mut inspector_state))
}

/// The value that typing `text` into `field` leaves.
fn typed(collider: &Collider, field: FieldId, text: &str) -> ColliderShape {
    let mut ui = ui::UIContext::new();
    let mut input = input::InputHandler::new();
    ui.focus_text_input(field, text);
    input.keyboard_mut().handle_key_press(KeyCode::Enter);
    let edit = frame(&mut ui, &input, |ui| collider_rows(ui, collider, false));
    edit.expect("Enter commits").new_value.shape
}

/// The value that a click on the button reading `label` leaves.
fn clicked(collider: &Collider, label: &str) -> ColliderShape {
    let mut ui = ui::UIContext::new();
    let mut input = input::InputHandler::new();
    frame(&mut ui, &input, |ui| collider_rows(ui, collider, false));
    let button = text_center(&ui, label).unwrap_or_else(|| panic!("no {label} in {}", drawn_text(&ui)));
    let (_, release) = click_through(&mut ui, &mut input, button, |ui| collider_rows(ui, collider, false));
    release.expect("the click edits").new_value.shape
}

fn arm(x: f32) -> ColliderShape {
    ColliderShape::capsule(Vec2::ZERO, Vec2::new(x, 20.0), 4.0)
}

fn compound(parts: Vec<ColliderShape>) -> Collider {
    Collider::new(ColliderShape::compound(parts))
}

/// Part `index`'s row `field`, at its place whatever the other parts are.
fn part_field(index: usize, field: usize, subfield: usize) -> FieldId {
    FieldId::new((index + 1) * crate::editable_inspector::NESTED_COMPONENT_STRIDE, field, subfield)
}

#[test]
fn a_parts_rows_edit_that_part_whatever_stands_before_it() {
    let ball = ColliderShape::circle(3.0);
    for first in [ball.clone(), arm(-9.0)] {
        let jaw = compound(vec![first.clone(), arm(30.0)]);
        // Row 0 is the part's variant, 2 the capsule's far end.
        assert_eq!(typed(&jaw, part_field(1, 2, 0), "42"), ColliderShape::compound(vec![first, arm(42.0)]));
    }
}

#[test]
fn the_rows_after_the_parts_keep_their_ids_when_a_part_is_added() {
    for parts in [vec![arm(1.0)], vec![arm(1.0), arm(2.0), ColliderShape::circle(3.0)]] {
        let collider = compound(parts);
        let mut ui = ui::UIContext::new();
        let mut input = input::InputHandler::new();
        ui.focus_text_input(FieldId::new(0, 2, 0), "7");
        input.keyboard_mut().handle_key_press(KeyCode::Enter);
        let edit = frame(&mut ui, &input, |ui| collider_rows(ui, &collider, false)).expect("Enter commits");
        assert_eq!((edit.field_hint, edit.new_value.offset.x), ("offset", 7.0));
    }
}

#[test]
fn parts_are_added_and_removed_but_never_all_of_them() {
    let two = compound(vec![arm(1.0), arm(2.0)]);
    assert_eq!(clicked(&two, "- Remove Part 1"), ColliderShape::compound(vec![arm(2.0)]));

    let ColliderShape::Compound(parts) = clicked(&two, "+ Add Part") else { panic!("still a compound") };
    assert_eq!(parts[..2], [arm(1.0), arm(2.0)]);
    assert!(matches!(parts[2..], [ColliderShape::Capsule { .. }]), "a new part has a place of its own: {parts:?}");

    let mut ui = ui::UIContext::new();
    frame(&mut ui, &input::InputHandler::new(), |ui| collider_rows(ui, &compound(vec![arm(1.0)]), false));
    assert!(!drawn_text(&ui).contains("Remove"), "the scene loader refuses a compound of nothing");
}

#[test]
fn a_parts_size_is_held_at_its_floor() {
    let collider = compound(vec![arm(1.0), ColliderShape::circle(3.0)]);
    let floor = ColliderShape::circle(crate::physical_floors::COLLIDER_EXTENT_FLOOR);
    assert_eq!(typed(&collider, part_field(1, 1, 0), "-5"), ColliderShape::compound(vec![arm(1.0), floor]));
}

#[test]
fn a_part_never_becomes_a_compound() {
    // The arrow before the first variant wraps to the last leaf.
    let collider = compound(vec![ColliderShape::box_shape(8.0, 8.0)]);
    let mut ui = ui::UIContext::new();
    let mut input = input::InputHandler::new();
    frame(&mut ui, &input, |ui| collider_rows(ui, &collider, false));
    let row = text_center(&ui, "Part 1").expect("the part's row");
    let style = EditableFieldStyle::default();
    let previous = Vec2::new(ORIGIN.x + style.indent + style.label_width + 9.0, row.y);
    let (_, release) = click_through(&mut ui, &mut input, previous, |ui| collider_rows(ui, &collider, false));
    let shape = release.expect("the arrow cycles").new_value.shape;
    assert!(matches!(&shape, ColliderShape::Compound(parts) if matches!(parts[..], [ColliderShape::Capsule { .. }])), "{shape:?}");
}

#[test]
fn a_running_game_shows_the_parts_and_edits_none() {
    let collider = compound(vec![arm(1.0), arm(2.0)]);
    let mut ui = ui::UIContext::new();
    let mut input = input::InputHandler::new();
    ui.focus_text_input(part_field(0, 2, 0), "42");
    input.keyboard_mut().handle_key_press(KeyCode::Enter);
    let edit = frame(&mut ui, &input, |ui| collider_rows(ui, &collider, true));
    assert!(edit.is_none());
    let shown = drawn_text(&ui);
    assert!(shown.contains("Part 2") && shown.contains("Capsule"), "{shown}");
}

#[test]
fn an_edit_leaves_every_other_size_as_the_file_has_it() {
    // A thin shape a scene may hold, below the floor the inspector puts on a size typed into it.
    let thin = ColliderShape::capsule(Vec2::ZERO, Vec2::new(8.0, 0.0), 0.25);
    let alone = typed(&Collider::new(thin.clone()), FieldId::new(0, 2, 0), "9");
    assert_eq!(alone, ColliderShape::capsule(Vec2::ZERO, Vec2::new(9.0, 0.0), 0.25));

    let beside = compound(vec![thin.clone(), arm(1.0)]);
    assert_eq!(typed(&beside, part_field(1, 2, 0), "5"), ColliderShape::compound(vec![thin, arm(5.0)]));
}

#[test]
fn a_nested_compound_shows_its_shapes_and_keeps_the_last() {
    let ball = ColliderShape::circle(3.0);
    let nested = |inner| Collider::new(ColliderShape::Compound(vec![ColliderShape::Compound(inner), ball.clone()]));
    assert_eq!(clicked(&nested(vec![arm(1.0)]), "- Remove Part 1"), ColliderShape::compound(vec![ball.clone()]));

    let mut ui = ui::UIContext::new();
    frame(&mut ui, &input::InputHandler::new(), |ui| collider_rows(ui, &nested(vec![]), false));
    assert!(!drawn_text(&ui).contains("Remove"), "an empty part is no shape, so the ball is the last one");
}
