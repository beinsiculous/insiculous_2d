//! Rebase regression tests for whole-component Reset and Paste operations
//! performed while a play session is paused.

use common::{SheetGrid, Transform2D};
use ecs::clip_state_machine::ClipStateMachine;
use ecs::sprite_components::{AnimationClip, Sprite, SpriteAnimation};
use ecs::World;
use glam::Vec2;

use super::*;
use crate::commands::CommandHistory;
use crate::context_menu::{ComponentMenuAction, ComponentMenuKind};
use crate::inspector_state::InspectorState;

fn test_textures(handle: u32) -> Option<String> {
    match handle {
        1 => Some("sheets/hero_8x8.png".to_string()),
        2 => Some("sheets/crate_4x4.png".to_string()),
        _ => None,
    }
}

fn make_sheet_animation(sheet: &str, clips: Vec<(&str, Vec<u32>)>, current_clip: &str) -> SpriteAnimation {
    let mut animation = SpriteAnimation::new(SheetGrid::new(4, 2));
    animation.sheet = Some(sheet.to_string());
    for (name, frames) in clips {
        animation
            .clips
            .push((name.to_string(), AnimationClip::new(frames, 8.0)));
    }
    animation.current_clip = Some(current_clip.to_string());
    animation.current_frame = 0;
    animation
}

#[test]
fn paused_reset_and_paste_preserve_whole_component_when_fields_match_simulation() {
    let mut world = World::new();
    let entity = world.create_entity();
    world
        .add_component(&entity, Transform2D::new(Vec2::new(0.0, 25.0)))
        .ok();
    let source = world.create_entity();
    world
        .add_component(&source, Transform2D::new(Vec2::new(0.0, -10.0)))
        .ok();

    let mut history = CommandHistory::new();
    let mut state = InspectorState::default();
    history.begin_session();

    let reset_outcome = apply_component_menu_action(
        &ComponentMenuAction {
            entity,
            component: "Transform2D".to_string(),
            kind: ComponentMenuKind::Reset,
        },
        &mut world,
        &mut history,
        &mut state,
        &test_textures,
    );
    assert!(matches!(reset_outcome, ComponentActionOutcome::Notice(_)));
    assert_eq!(world.get::<Transform2D>(entity).map(|t| t.position), Some(Vec2::ZERO));

    let dropped = history.rebase_session_entries(&mut world, |restored| {
        restored
            .get_mut::<Transform2D>(entity)
            .expect("authored transform")
            .position = Vec2::new(88.0, 12.0);
    });
    history.end_session();
    assert_eq!(dropped, 0);
    assert_eq!(world.get::<Transform2D>(entity).map(|t| t.position), Some(Vec2::ZERO));
    assert!(history.undo(&mut world));
    assert_eq!(
        world.get::<Transform2D>(entity).map(|t| t.position),
        Some(Vec2::new(88.0, 12.0))
    );

    // Whole-component Paste sharing simulated X = 0.0 must also overwrite authored X = 88.0.
    world
        .get_mut::<Transform2D>(entity)
        .expect("transform")
        .position = Vec2::new(0.0, 25.0);
    history.begin_session();
    assert!(matches!(
        apply_component_menu_action(
            &ComponentMenuAction {
                entity: source,
                component: "Transform2D".to_string(),
                kind: ComponentMenuKind::Copy,
            },
            &mut world,
            &mut history,
            &mut state,
            &test_textures,
        ),
        ComponentActionOutcome::Notice(_)
    ));
    assert!(matches!(
        apply_component_menu_action(
            &ComponentMenuAction {
                entity,
                component: "Transform2D".to_string(),
                kind: ComponentMenuKind::Paste,
            },
            &mut world,
            &mut history,
            &mut state,
            &test_textures,
        ),
        ComponentActionOutcome::Notice(_)
    ));
    let dropped = history.rebase_session_entries(&mut world, |restored| {
        restored
            .get_mut::<Transform2D>(entity)
            .expect("authored transform")
            .position = Vec2::new(88.0, 12.0);
    });
    history.end_session();
    assert_eq!(dropped, 0);
    assert_eq!(
        world.get::<Transform2D>(entity).map(|t| t.position),
        Some(Vec2::new(0.0, -10.0))
    );
}

#[test]
fn paused_replace_paste_drops_on_stop_when_restored_animation_lacks_clip() {
    let mut world = World::new();
    let entity = world.create_entity();
    world.add_component(&entity, Sprite::new(1)).ok();
    world
        .add_component(
            &entity,
            make_sheet_animation(
                "sheets/hero_8x8.png",
                vec![("idle", vec![0]), ("run", vec![1])],
                "run",
            ),
        )
        .ok();
    world
        .add_component(&entity, ClipStateMachine::single("idle"))
        .ok();

    let mut history = CommandHistory::new();
    let mut state = InspectorState::default();
    state.copy_component(StoredComponent::ClipStateMachine(ClipStateMachine::single("run")));

    history.begin_session();
    assert!(matches!(
        apply_component_menu_action(
            &ComponentMenuAction {
                entity,
                component: "ClipStateMachine".to_string(),
                kind: ComponentMenuKind::Paste,
            },
            &mut world,
            &mut history,
            &mut state,
            &test_textures,
        ),
        ComponentActionOutcome::Notice(_)
    ));
    assert_eq!(
        world.get::<ClipStateMachine>(entity).map(ClipStateMachine::initial),
        Some("run")
    );

    let dropped = history.rebase_session_entries(&mut world, |restored| {
        *restored
            .get_mut::<SpriteAnimation>(entity)
            .expect("authored animation") =
            make_sheet_animation("sheets/hero_8x8.png", vec![("idle", vec![0])], "idle");
        *restored
            .get_mut::<ClipStateMachine>(entity)
            .expect("authored machine") = ClipStateMachine::single("idle");
    });
    history.end_session();
    assert_eq!(dropped, 1);
    assert_eq!(
        world.get::<ClipStateMachine>(entity).map(ClipStateMachine::initial),
        Some("idle")
    );
}

#[test]
fn paused_sheet_dependent_add_and_replace_drop_on_stop_when_restored_sibling_mismatches() {
    // Subcase A: AddComponentWithValueCommand adding a sheet-backed SpriteAnimation.
    let mut world = World::new();
    let entity = world.create_entity();
    world.add_component(&entity, Sprite::new(1)).ok();

    let mut history = CommandHistory::new();
    let mut state = InspectorState::default();
    state.copy_component(StoredComponent::SpriteAnimation(make_sheet_animation(
        "sheets/hero_8x8.png",
        vec![("idle", vec![0])],
        "idle",
    )));

    history.begin_session();
    assert!(matches!(
        apply_component_menu_action(
            &ComponentMenuAction {
                entity,
                component: "SpriteAnimation".to_string(),
                kind: ComponentMenuKind::Paste,
            },
            &mut world,
            &mut history,
            &mut state,
            &test_textures,
        ),
        ComponentActionOutcome::Notice(_)
    ));
    let dropped = history.rebase_session_entries(&mut world, |restored| {
        restored.get_mut::<Sprite>(entity).expect("authored sprite").texture_handle = 2;
    });
    history.end_session();
    assert_eq!(dropped, 1);
    assert!(world.get::<SpriteAnimation>(entity).is_none());

    // Subcase B: whole-component SetComponentValueCommand replacing Sprite.
    let mut world = World::new();
    let entity = world.create_entity();
    world.add_component(&entity, Sprite::new(2)).ok();
    world
        .add_component(
            &entity,
            make_sheet_animation("sheets/crate_4x4.png", vec![("idle", vec![0])], "idle"),
        )
        .ok();
    let mut state = InspectorState::default();
    state.copy_component(StoredComponent::Sprite(Sprite::new(2)));

    let mut history = CommandHistory::new();
    history.begin_session();
    assert!(matches!(
        apply_component_menu_action(
            &ComponentMenuAction {
                entity,
                component: "Sprite".to_string(),
                kind: ComponentMenuKind::Paste,
            },
            &mut world,
            &mut history,
            &mut state,
            &test_textures,
        ),
        ComponentActionOutcome::Notice(_)
    ));
    let dropped = history.rebase_session_entries(&mut world, |restored| {
        restored.get_mut::<Sprite>(entity).expect("authored sprite").texture_handle = 1;
        *restored
            .get_mut::<SpriteAnimation>(entity)
            .expect("authored animation") =
            make_sheet_animation("sheets/hero_8x8.png", vec![("idle", vec![0])], "idle");
    });
    history.end_session();
    assert_eq!(dropped, 1);
    assert_eq!(world.get::<Sprite>(entity).map(|s| s.texture_handle), Some(1));
}

#[test]
fn paused_rigid_body_paste_and_reset_keep_destination_physics_ownership_across_collider_rebuild() {
    use ecs::System;
    use physics::components::{Collider, RigidBody};
    use physics::PhysicsSystem;

    let mut world = World::new();
    let entity_a = world.create_entity();
    world.add_component(&entity_a, Transform2D::new(Vec2::new(0.0, 0.0))).ok();
    world.add_component(&entity_a, RigidBody::new_dynamic().with_linear_damping(2.5)).ok();
    world.add_component(&entity_a, Collider::box_collider(16.0, 16.0)).ok();

    let entity_b = world.create_entity();
    world.add_component(&entity_b, Transform2D::new(Vec2::new(200.0, 0.0))).ok();
    world.add_component(&entity_b, RigidBody::new_dynamic()).ok();
    world.add_component(&entity_b, Collider::box_collider(16.0, 16.0)).ok();

    // Static floor beneath B only; A should fall freely.
    let floor = world.create_entity();
    world.add_component(&floor, Transform2D::new(Vec2::new(200.0, -30.0))).ok();
    world.add_component(&floor, RigidBody::new_static()).ok();
    world.add_component(&floor, Collider::box_collider(80.0, 10.0)).ok();

    let mut physics = PhysicsSystem::new();
    physics.update(&mut world, 1.0 / 60.0);

    let mut history = CommandHistory::new();
    let mut state = InspectorState::default();
    history.begin_session();
    assert!(matches!(
        apply_component_menu_action(
            &ComponentMenuAction {
                entity: entity_a,
                component: "RigidBody".to_string(),
                kind: ComponentMenuKind::Copy,
            },
            &mut world,
            &mut history,
            &mut state,
            &test_textures,
        ),
        ComponentActionOutcome::Notice(_)
    ));
    let paste_outcome = apply_component_menu_action(
        &ComponentMenuAction {
            entity: entity_b,
            component: "RigidBody".to_string(),
            kind: ComponentMenuKind::Paste,
        },
        &mut world,
        &mut history,
        &mut state,
        &test_textures,
    );
    assert!(
        matches!(
            &paste_outcome,
            ComponentActionOutcome::Notice(message)
                if message.contains("live velocity stays with simulation; initial velocity applies after Stop")
        ),
        "expected paused RigidBody paste notice, got {paste_outcome:?}"
    );
    // Force B's collider to rebuild after Paste.
    world.add_component(&entity_b, Collider::box_collider(20.0, 20.0)).ok();
    for _ in 0..45 {
        physics.update(&mut world, 1.0 / 60.0);
    }

    let pos_a = world.get::<Transform2D>(entity_a).expect("A transform").position;
    let pos_b = world.get::<Transform2D>(entity_b).expect("B transform").position;
    assert!(pos_a.y < -30.0, "entity A must fall freely without B's collider: {pos_a:?}");
    assert!(pos_b.y > -30.0 && pos_b.y < 0.0, "entity B must land on its floor: {pos_b:?}");

    // Reset B's RigidBody, rebuild B's collider again, and lift B above the floor.
    let reset_outcome = apply_component_menu_action(
        &ComponentMenuAction {
            entity: entity_b,
            component: "RigidBody".to_string(),
            kind: ComponentMenuKind::Reset,
        },
        &mut world,
        &mut history,
        &mut state,
        &test_textures,
    );
    assert!(
        matches!(
            &reset_outcome,
            ComponentActionOutcome::Notice(message)
                if message.contains("live velocity stays with simulation; initial velocity applies after Stop")
        ),
        "expected paused RigidBody reset notice, got {reset_outcome:?}"
    );
    world.add_component(&entity_b, Collider::box_collider(18.0, 18.0)).ok();
    world.get_mut::<Transform2D>(entity_b).expect("B transform").position = Vec2::new(200.0, 10.0);
    for _ in 0..45 {
        physics.update(&mut world, 1.0 / 60.0);
    }

    let pos_b_after_reset = world.get::<Transform2D>(entity_b).expect("B transform").position;
    assert!(
        pos_b_after_reset.y > -30.0 && pos_b_after_reset.y < 10.0,
        "entity B must still stop on its floor after RigidBody Reset + collider rebuild: {pos_b_after_reset:?}"
    );

    // On Stop -> Keep Edits, the reset initial velocity (0, 0) applies to the authored body.
    let dropped = history.rebase_session_entries(&mut world, |restored| {
        *restored.get_mut::<RigidBody>(entity_b).expect("authored body") =
            RigidBody::new_dynamic().with_velocity(Vec2::new(150.0, 20.0));
    });
    history.end_session();
    assert_eq!(dropped, 0);
    assert_eq!(world.get::<RigidBody>(entity_b).map(|body| body.velocity), Some(Vec2::ZERO));

    // Removing the floor's RigidBody keeps its standalone collider at (200, -30), not (0, 0).
    world.remove_component::<RigidBody>(&floor).ok();
    physics.reset_body(entity_b, Vec2::new(200.0, 10.0));
    world.get_mut::<Transform2D>(entity_b).expect("B transform").position = Vec2::new(200.0, 10.0);
    for _ in 0..45 { physics.update(&mut world, 1.0 / 60.0); }
    let pos_after_body_removal = world.get::<Transform2D>(entity_b).expect("B transform").position;
    assert!(
        pos_after_body_removal.y > -30.0 && pos_after_body_removal.y < 10.0,
        "floor collider must stay at (200, -30) after RigidBody removal: {pos_after_body_removal:?}"
    );
}

#[test]
fn standalone_collider_paste_and_reset_work_without_rigid_body_and_preserve_static_collision() {
    use ecs::System;
    use physics::components::{Collider, RigidBody};
    use physics::PhysicsSystem;

    let mut world = World::new();
    let source = world.create_entity();
    let mut wide_floor = Collider::box_collider(80.0, 10.0);
    wide_floor.offset = Vec2::new(0.0, -30.0);
    world.add_component(&source, wide_floor).ok();

    // Bodyless platform entity (standalone static collision geometry).
    let platform = world.create_entity();
    let ball = world.create_entity();
    world.add_component(&ball, Transform2D::new(Vec2::new(0.0, 20.0))).ok();
    world.add_component(&ball, RigidBody::new_dynamic()).ok();
    world.add_component(&ball, Collider::box_collider(10.0, 10.0)).ok();

    let mut history = CommandHistory::new();
    let mut state = InspectorState::default();
    assert!(matches!(
        apply_component_menu_action(
            &ComponentMenuAction {
                entity: source,
                component: "Collider".to_string(),
                kind: ComponentMenuKind::Copy,
            },
            &mut world,
            &mut history,
            &mut state,
            &test_textures,
        ),
        ComponentActionOutcome::Notice(_)
    ));
    // Remove the copy source so only `platform`'s collider exists at the test coordinates.
    world.remove_entity(&source).ok();
    assert!(matches!(
        apply_component_menu_action(
            &ComponentMenuAction {
                entity: platform,
                component: "Collider".to_string(),
                kind: ComponentMenuKind::Paste,
            },
            &mut world,
            &mut history,
            &mut state,
            &test_textures,
        ),
        ComponentActionOutcome::Notice(_)
    ));
    assert!(world.get::<RigidBody>(platform).is_none());

    let mut physics = PhysicsSystem::new();
    for _ in 0..45 {
        physics.update(&mut world, 1.0 / 60.0);
    }
    let landed_after_paste = world.get::<Transform2D>(ball).expect("ball transform").position;
    assert!(
        landed_after_paste.y > -30.0 && landed_after_paste.y < 20.0,
        "ball must collide with pasted standalone collider: {landed_after_paste:?}"
    );

    // Resetting the standalone collider keeps it bodyless and static at the default offset (0, 0).
    assert!(matches!(
        apply_component_menu_action(
            &ComponentMenuAction {
                entity: platform,
                component: "Collider".to_string(),
                kind: ComponentMenuKind::Reset,
            },
            &mut world,
            &mut history,
            &mut state,
            &test_textures,
        ),
        ComponentActionOutcome::Notice(_)
    ));
    assert!(world.get::<RigidBody>(platform).is_none());
    assert_eq!(world.get::<Collider>(platform).map(|c| c.offset), Some(Vec2::ZERO));

    world.get_mut::<Transform2D>(ball).expect("ball transform").position = Vec2::new(0.0, 60.0);
    for _ in 0..45 {
        physics.update(&mut world, 1.0 / 60.0);
    }
    let landed_after_reset = world.get::<Transform2D>(ball).expect("ball transform").position;
    assert!(
        landed_after_reset.y > 0.0 && landed_after_reset.y < 60.0,
        "ball must collide with reset standalone default collider: {landed_after_reset:?}"
    );

    // Undo Reset, then undo Paste so the platform has neither RigidBody nor Collider.
    assert!(history.undo(&mut world));
    assert!(history.undo(&mut world));
    assert!(world.get::<Collider>(platform).is_none());
    assert!(world.get::<RigidBody>(platform).is_none());

    physics.reset_body(ball, Vec2::new(0.0, 40.0));
    world.get_mut::<Transform2D>(ball).expect("ball transform").position = Vec2::new(0.0, 40.0);
    for _ in 0..45 {
        physics.update(&mut world, 1.0 / 60.0);
    }
    assert!(
        !physics.physics_world().has_collider(platform),
        "undone standalone collider must be removed from the physics world"
    );
    let fell_after_undo = world.get::<Transform2D>(ball).expect("ball transform").position;
    assert!(
        fell_after_undo.y < -40.0,
        "ball must fall freely after undoing standalone collider paste: {fell_after_undo:?}"
    );
}

#[test]
fn scrolled_offscreen_header_ignores_clicks_and_right_clicks_outside_viewport() {
    use crate::component_header::header_button_rect;
    use crate::context::default_layout::INSPECTOR_MIN_WIDTH;
    use crate::layout::{PADDING, ROW_HEIGHT};

    let mut ui = ui::UIContext::new();
    let mut input = input::InputHandler::new();
    let style = crate::EditableFieldStyle::default();
    let width = INSPECTOR_MIN_WIDTH - 2.0 * PADDING;
    let viewport = ui::Rect::new(10.0, 50.0, width, 200.0);
    let region = ui::WidgetId::new(999);

    input.update();
    input.mouse_mut().update_position(20.0, 20.0);
    input.mouse_mut().handle_button_press(input::prelude::MouseButton::Right);
    let offscreen_right = crate::test_support::frame(&mut ui, &input, |ui| {
        ui.with_field_viewport(region, viewport, |ui| {
            let mut inspector = crate::EditableInspector::new(ui, &style, 10.0, 10.0)
                .with_width(width)
                .with_header_actions(true, true);
            inspector.header("SpriteAnimation");
            inspector.take_toggles()
        })
        .0
    });
    assert!(offscreen_right.menu_request.is_none());
    input.update();
    input.mouse_mut().handle_button_release(input::prelude::MouseButton::Right);

    let offscreen_reset = header_button_rect(10.0, 10.0, width, ROW_HEIGHT, 2).center();
    input.update();
    input.mouse_mut().update_position(offscreen_reset.x, offscreen_reset.y);
    input.mouse_mut().handle_button_press(input::prelude::MouseButton::Left);
    let _ = crate::test_support::frame(&mut ui, &input, |ui| {
        ui.with_field_viewport(region, viewport, |ui| {
            let mut inspector = crate::EditableInspector::new(ui, &style, 10.0, 10.0)
                .with_width(width)
                .with_header_actions(true, true);
            inspector.header("SpriteAnimation");
            inspector.take_toggles()
        })
        .0
    });
    input.update();
    input.mouse_mut().handle_button_release(input::prelude::MouseButton::Left);
    let offscreen_click = crate::test_support::frame(&mut ui, &input, |ui| {
        ui.with_field_viewport(region, viewport, |ui| {
            let mut inspector = crate::EditableInspector::new(ui, &style, 10.0, 10.0)
                .with_width(width)
                .with_header_actions(true, true);
            inspector.header("SpriteAnimation");
            inspector.take_toggles()
        })
        .0
    });
    assert!(!offscreen_click.reset_clicked && !offscreen_click.header);

    input.update();
    input.mouse_mut().update_position(20.0, 70.0);
    input.mouse_mut().handle_button_press(input::prelude::MouseButton::Right);
    let visible_right = crate::test_support::frame(&mut ui, &input, |ui| {
        ui.with_field_viewport(region, viewport, |ui| {
            let mut inspector = crate::EditableInspector::new(ui, &style, 10.0, 60.0)
                .with_width(width)
                .with_header_actions(true, true);
            inspector.header("SpriteAnimation");
            inspector.take_toggles()
        })
        .0
    });
    assert_eq!(visible_right.menu_request, Some(Vec2::new(20.0, 70.0)));
}
