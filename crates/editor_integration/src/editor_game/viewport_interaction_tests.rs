//! Viewport interaction against the real drag state and picking path:
//! chrome owns the mouse through the release frame, and sprite bounds match
//! the `RENDER_UNIT`-scaled render.

use ecs::{GlobalTransform2D, World};
use glam::Vec2;

use super::test_support::editor_game;
use super::viewport_interaction::{build_pickable_entities, chrome_owns_mouse};

// ---------------------------------------------------------------------------
// Picking
// ---------------------------------------------------------------------------

#[test]
fn test_chrome_owns_mouse_through_the_release_frame_and_under_an_overlay() {
    use input::prelude::MouseButton;

    let mut ui = ui::UIContext::new();
    let mut input = input::InputHandler::new();
    let btn = ui::Rect::new(10.0, 10.0, 80.0, 20.0);
    let window = Vec2::new(1280.0, 720.0);

    // No gesture, no overlay: the viewport owns the mouse.
    ui.begin_frame(&input, window);
    assert!(!chrome_owns_mouse(&ui));
    ui.end_frame();

    // Press on a chrome widget (toolbar/play-control style button).
    input.mouse_mut().update_position(50.0, 20.0);
    input.mouse_mut().handle_button_press(MouseButton::Left);
    ui.begin_frame(&input, window);
    ui.button("chrome_btn", "Play", btn);
    assert!(chrome_owns_mouse(&ui), "widget press must keep picking away");
    ui.end_frame();

    // Release frame — the frame ViewportInputResult.clicked fires on, so
    // the guard MUST still hold here or the toolbar click repicks beneath.
    input.update();
    input.mouse_mut().handle_button_release(MouseButton::Left);
    ui.begin_frame(&input, window);
    ui.button("chrome_btn", "Play", btn);
    assert!(chrome_owns_mouse(&ui), "release frame is when picking decides");
    ui.end_frame();

    // Gesture over: picking is free again.
    input.update();
    ui.begin_frame(&input, window);
    assert!(!chrome_owns_mouse(&ui));
    ui.end_frame();

    // An open overlay (menu dropdown) under the cursor swallows the click.
    ui.begin_frame(&input, window);
    ui.begin_overlay(ui::Rect::new(0.0, 0.0, 100.0, 100.0));
    ui.end_overlay();
    assert!(chrome_owns_mouse(&ui), "an open dropdown swallows viewport clicks");
    ui.end_frame();
}

#[test]
fn test_pickables_match_sprite_size_and_offer_an_origin_for_transform_only_entities() {
    let mut world = World::new();
    let both = world.create_entity();
    world
        .add_component(
            &both,
            GlobalTransform2D { position: Vec2::new(100.0, 200.0), scale: Vec2::splat(2.0), ..Default::default() },
        )
        .ok();
    let mut sprite = ecs::sprite_components::Sprite::new(0);
    sprite.scale = Vec2::splat(0.5);
    sprite.depth = 5.0;
    world.add_component(&both, sprite).ok();
    let transform_only = world.create_entity();
    world.add_component(&transform_only, GlobalTransform2D::default()).ok();
    let sprite_only = world.create_entity();
    world.add_component(&sprite_only, ecs::sprite_components::Sprite::new(0)).ok();

    let pickables = build_pickable_entities(&world, 1.0);

    assert_eq!(pickables.len(), 2, "only the sprite without any transform is unpickable");
    let sprite = pickables.iter().find(|pickable| pickable.entity_id == both).unwrap();
    assert_eq!(sprite.position, Vec2::new(100.0, 200.0));
    // Size matches the render path: sprite.scale * transform.scale *
    // RENDER_UNIT = (0.5, 0.5) * (2, 2) * 80 = (80, 80) pixels.
    assert_eq!(sprite.size, Vec2::new(80.0, 80.0));
    assert_eq!(sprite.depth, 5.0);

    let viewport = editor::SceneViewport::new();
    let pick = editor::EntityPicker::new().pick_at_screen_pos(
        &viewport, viewport.world_to_screen(Vec2::ZERO), &pickables,
    );
    assert_eq!(pick.topmost(), Some(transform_only));
}

#[test]
fn test_pick_hits_sprite_at_rendered_size_with_offset_panel() {
    // Regression for two shipped bugs at once:
    // 1. pick size ignored RENDER_UNIT (AABBs 80x smaller than sprites)
    // 2. picking must work with a NONZERO panel origin (dock chrome)
    let mut world = World::new();
    let entity = world.create_entity();
    world
        .add_component(&entity, GlobalTransform2D { position: Vec2::new(100.0, 50.0), ..Default::default() })
        .ok();
    // Unit transform + unit sprite scale renders as an 80x80px sprite.
    world.add_component(&entity, ecs::sprite_components::Sprite::new(0)).ok();
    let mut viewport = editor::SceneViewport::new();
    viewport.set_viewport_bounds(common::Rect::new(300.0, 100.0, 800.0, 600.0));
    let pickables = build_pickable_entities(&world, 1.0);
    let mut picker = editor::EntityPicker::new();

    // Click 30px off-center — inside the rendered 80x80 sprite, but a miss
    // with the old 1x1 pick AABB.
    let click = viewport.world_to_screen(Vec2::new(100.0, 50.0)) + Vec2::new(30.0, 30.0);
    let result = picker.pick_at_screen_pos(&viewport, click, &pickables);
    assert_eq!(result.topmost(), Some(entity));

    // A click well outside the sprite still misses.
    let miss = viewport.world_to_screen(Vec2::new(100.0, 50.0)) + Vec2::new(90.0, 0.0);
    let result = picker.pick_at_screen_pos(&viewport, miss, &pickables);
    assert_eq!(result.topmost(), None);
}

#[test]
fn picking_follows_the_pictures_own_rotation() {
    let mut world = World::new();
    let quarter = std::f32::consts::FRAC_PI_2;
    let entity = world.create_entity();
    world.add_component(&entity, GlobalTransform2D { rotation: quarter, ..Default::default() }).ok();
    // 160 by 80, kept lying down on a body that stands up.
    let sprite = ecs::sprite_components::Sprite::new(0).with_scale(Vec2::new(2.0, 1.0)).with_rotation(-quarter);
    world.add_component(&entity, sprite).ok();
    let mut viewport = editor::SceneViewport::new();
    viewport.set_viewport_bounds(common::Rect::new(0.0, 0.0, 800.0, 600.0));
    let pickables = build_pickable_entities(&world, 1.0);
    let mut picker = editor::EntityPicker::new();
    let mut hit = |offset| picker.pick_at_screen_pos(&viewport, viewport.world_to_screen(Vec2::ZERO) + offset, &pickables).topmost();
    assert_eq!(hit(Vec2::new(60.0, 0.0)), Some(entity));
    assert_eq!(hit(Vec2::new(0.0, 60.0)), None);
}

#[test]
fn dropping_a_master_on_an_empty_entitys_handle_creates_a_sprite_on_its_first_cell() {
    let mut game = editor_game();
    game.editor.update_layout(Vec2::new(1280.0, 720.0));
    let mut world = World::new();
    let empty = world.create_entity();
    world.add_component(&empty, GlobalTransform2D::default()).unwrap();
    let position = game.editor.world_to_screen(Vec2::ZERO);
    let first_cell = [0.0, 0.0, 0.25, 0.5];
    game.editor.drag_drop.arm(
        editor::DragPayload::Texture {
            texture: editor::SpriteTexture { handle: 17, first_cell: Some(first_cell), is_master: true },
            path: "sprites/crate.aseprite".into(),
        },
        position - Vec2::new(20.0, 0.0),
    );
    game.editor.drag_drop.begin_frame(position, true, false);
    game.editor.drag_drop.begin_frame(position, false, true);
    let pickables = build_pickable_entities(&world, 1.0);

    let assets = engine_core::AssetManager::headless(Default::default());
    game.handle_viewport_picking(
        &mut ui::UIContext::new(), &input::InputHandler::new(), &mut world, &assets, &pickables,
    );

    let spawned = game.editor.selection.primary().expect("drop selects the new sprite");
    assert_ne!(spawned, empty);
    assert!(world.get::<ecs::Sprite>(empty).is_none());
    assert_eq!(world.get::<ecs::Sprite>(spawned).unwrap().texture_handle, 17);
    assert_eq!(world.get::<ecs::Sprite>(spawned).unwrap().tex_region, first_cell);
    assert_eq!(world.get::<ecs::Sprite>(spawned).unwrap().master_first_cell, Some(first_cell));
    assert_eq!(world.get::<common::Transform2D>(spawned).unwrap().position, Vec2::ZERO);
    assert!(game.command_history.undo(&mut world));
    assert!(world.get::<ecs::Sprite>(spawned).is_none());
}

// ---------------------------------------------------------------------------
// Marquee
// ---------------------------------------------------------------------------

/// An EditorGame with a laid-out viewport and one pickable sprite at
/// world origin (screen center (400, 300), 80px square).
fn marquee_rig() -> (super::EditorGame<super::test_support::DummyGame>, World, ecs::EntityId) {
    let mut game = editor_game();
    game.editor
        .viewport
        .set_viewport_bounds(common::Rect::new(0.0, 0.0, 800.0, 600.0));
    let mut world = World::new();
    let entity = world.create_entity();
    world.add_component(&entity, GlobalTransform2D::default()).ok();
    world.add_component(&entity, ecs::sprite_components::Sprite::new(0)).ok();
    (game, world, entity)
}

const HIT_START: Vec2 = Vec2::new(350.0, 250.0);
const HIT_END: Vec2 = Vec2::new(450.0, 350.0);

#[test]
fn test_marquee_modifiers_match_click_selection() {
    let (mut game, mut world, entity) = marquee_rig();
    let far = world.create_entity();
    world
        .add_component(&far, GlobalTransform2D { position: Vec2::new(1000.0, 0.0), ..Default::default() })
        .ok();
    world.add_component(&far, ecs::sprite_components::Sprite::new(0)).ok();

    // Plain: replaces. A marquee over empty space clears.
    let pickables = super::viewport_interaction::build_pickable_entities(&world, 1.0);
    game.editor.selection.select(far);
    game.apply_marquee_selection(&pickables, HIT_START, HIT_END, false, false);
    assert!(game.editor.selection.contains(entity));
    assert!(!game.editor.selection.contains(far), "a plain marquee replaces");
    game.apply_marquee_selection(&pickables, Vec2::new(700.0, 500.0), Vec2::new(780.0, 580.0), false, false);
    assert!(game.editor.selection.is_empty());

    // Shift: adds without clearing.
    game.editor.selection.select(far);
    game.apply_marquee_selection(&pickables, HIT_START, HIT_END, true, false);
    assert!(game.editor.selection.contains(entity), "shift adds the hits");
    assert!(game.editor.selection.contains(far), "shift keeps the rest");

    // Ctrl: toggles each hit, never destructively.
    game.apply_marquee_selection(&pickables, HIT_START, HIT_END, false, true);
    assert!(!game.editor.selection.contains(entity), "ctrl deselects a selected hit");
    assert!(game.editor.selection.contains(far));
    game.apply_marquee_selection(&pickables, HIT_START, HIT_END, false, true);
    assert!(game.editor.selection.contains(entity), "ctrl re-selects it");
}

#[test]
fn test_live_marquee_draws_a_clipped_fill_and_border() {
    let (mut game, _world, _entity) = marquee_rig();
    // Lay out the dock so scene_view_bounds() exists.
    game.editor.update_layout(Vec2::new(1280.0, 720.0));
    assert!(game.editor.scene_view_bounds().is_some());
    let mut ui = ui::UIContext::new();

    // Drag up-and-left: the emitted rect must normalize to min/max.
    game.draw_marquee(&mut ui, Vec2::new(300.0, 300.0), Vec2::new(250.0, 200.0));

    let commands = ui.draw_list().commands();
    let expected = (250.0, 200.0, 50.0, 100.0);
    let fill = commands
        .iter()
        .find_map(|c| match c {
            ui::DrawCommand::Rect { bounds, .. } => Some(*bounds),
            _ => None,
        })
        .expect("the rubber-band fill must render");
    let border = commands
        .iter()
        .find_map(|c| match c {
            ui::DrawCommand::RectBorder { bounds, .. } => Some(*bounds),
            _ => None,
        })
        .expect("the rubber-band border must render");
    assert_eq!(
        (fill.x, fill.y, fill.width, fill.height),
        expected,
        "corners normalize whichever direction the drag went"
    );
    assert_eq!((border.x, border.y, border.width, border.height), expected);
    assert!(commands.iter().any(|c| matches!(c, ui::DrawCommand::PushClipRect { .. })));
    assert!(commands.iter().any(|c| matches!(c, ui::DrawCommand::PopClipRect)));
}

#[test]
fn test_viewport_click_selects_while_editing_and_nothing_while_playing() {
    use super::test_support::{press_mouse, release_mouse, ui_frame};

    let (mut game, mut world, entity) = marquee_rig();
    let window = Vec2::new(800.0, 600.0);
    let click_position = Vec2::new(400.0, 300.0);

    let mut ui = ui::UIContext::new();
    let mut input = input::InputHandler::new();
    let assets = engine_core::AssetManager::headless(Default::default());

    // The list is rebuilt for every frame, as `update` does.
    // 1. While Editing: press frame then release frame selects the entity.
    press_mouse(&mut input, click_position);
    ui_frame(&mut ui, &input, window, |_| {});
    let pickables = build_pickable_entities(&world, 1.0);
    game.handle_viewport_picking(&mut ui, &input, &mut world, &assets, &pickables);
    assert!(game.editor.selection.is_empty(), "press alone does not select yet");

    release_mouse(&mut input);
    ui_frame(&mut ui, &input, window, |_| {});
    let pickables = build_pickable_entities(&world, 1.0);
    game.handle_viewport_picking(&mut ui, &input, &mut world, &assets, &pickables);
    assert_eq!(game.editor.selection.primary(), Some(entity), "release frame completes the click pick");

    // 2. While Playing: the same two frames leave selection untouched.
    game.editor.selection.clear();
    game.editor.set_play_state(editor::EditorPlayState::Playing);

    press_mouse(&mut input, click_position);
    ui_frame(&mut ui, &input, window, |_| {});
    let pickables = build_pickable_entities(&world, 1.0);
    game.handle_viewport_picking(&mut ui, &input, &mut world, &assets, &pickables);

    release_mouse(&mut input);
    ui_frame(&mut ui, &input, window, |_| {});
    let pickables = build_pickable_entities(&world, 1.0);
    game.handle_viewport_picking(&mut ui, &input, &mut world, &assets, &pickables);
    assert!(game.editor.selection.is_empty(), "picking is completely disabled while playing");
}
