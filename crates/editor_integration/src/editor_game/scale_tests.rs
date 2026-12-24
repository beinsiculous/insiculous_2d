//! Scale contracts driven through the editor and the engine's real frame tail.

use glam::Vec2;
use input::{InputEvent, prelude::MouseButton};
use engine_core::{Game, GameConfig, contexts::GameContext, test_support::GameHarness};
use editor::editor_preferences::UiScale;
use ui::{DrawCommand, Rect};
use super::{EditorGame, test_support::{editor_game, DummyGame}};

const WINDOW: Vec2 = Vec2::new(1600.0, 1000.0);
const STEP: f32 = 1.0 / 60.0;

fn harness(percent: u16) -> GameHarness<EditorGame<DummyGame>> {
    let mut harness = GameHarness::new(editor_game(), GameConfig {
        width: WINDOW.x as u32, height: WINDOW.y as u32, ..Default::default()
    });
    harness.step(STEP, &[]);
    harness.game_mut().ui_scale = UiScale::Percent(percent);
    harness.step(STEP, &[]);
    harness
}

fn pointer(position: Vec2) -> InputEvent { InputEvent::MouseMoved(position.x, position.y) }

fn click(harness: &mut GameHarness<EditorGame<DummyGame>>, position_pixels: Vec2) {
    harness.step(STEP, &[pointer(position_pixels), InputEvent::MouseButtonPressed(MouseButton::Left)]);
    harness.step(STEP, &[InputEvent::MouseButtonReleased(MouseButton::Left)]);
}

fn sprite(harness: &mut GameHarness<EditorGame<DummyGame>>) -> ecs::EntityId {
    let world = harness.world_mut();
    let entity = world.create_entity();
    world.add_component(&entity, common::Transform2D::default()).unwrap();
    world.add_component(&entity, ecs::sprite_components::Sprite::new(0)).unwrap();
    harness.step(STEP, &[]);
    entity
}

#[test]
fn a_scaled_pointer_selects_the_sprite_it_is_over() {
    let mut harness = harness(150);
    let entity = sprite(&mut harness);
    let position = harness.game().editor.world_to_screen(Vec2::ZERO) * 1.5;
    click(&mut harness, position);
    assert_eq!(harness.game().editor.selection.primary(), Some(entity));
}

#[test]
fn viewport_clicks_follow_rotated_offset_sprite_art() {
    let mut harness = harness(100);
    harness.game_mut().editor.set_tool(editor::EditorTool::Select);
    let world = harness.world_mut();
    let entity = world.create_entity();
    let transform = common::Transform2D::default().with_rotation(std::f32::consts::FRAC_PI_4);
    world.add_component(&entity, transform).unwrap();
    let mut sprite = ecs::Sprite::new(0);
    sprite.scale = Vec2::new(-1.0, 0.2);
    sprite.offset = Vec2::new(80.0, 0.0);
    world.add_component(&entity, sprite).unwrap();
    harness.step(STEP, &[]);

    let tip = harness.game().editor.world_to_screen(Vec2::splat(80.0));
    click(&mut harness, tip);
    assert_eq!(harness.game().editor.selection.primary(), Some(entity));

    let beside_art = harness.game().editor.world_to_screen(Vec2::new(77.0, 35.0));
    click(&mut harness, beside_art);
    assert!(harness.game().editor.selection.is_empty());
}

#[test]
fn click_slack_is_two_physical_pixels_at_different_zoom_and_ui_scales() {
    for (percent, zoom) in [(100, 0.5), (150, 1.0), (200, 2.0)] {
        let mut harness = harness(percent);
        let entity = sprite(&mut harness);
        harness.game_mut().editor.set_tool(editor::EditorTool::Select);
        harness.game_mut().editor.viewport.set_camera_zoom(zoom);
        let edge_pixels = harness.game().editor.world_to_screen(Vec2::new(40.0, 0.0))
            * (f32::from(percent) / 100.0);
        click(&mut harness, edge_pixels + Vec2::new(1.5, 0.0));
        assert_eq!(harness.game().editor.selection.primary(), Some(entity), "{percent}% at {zoom}x");
        click(&mut harness, edge_pixels + Vec2::new(3.0, 0.0));
        assert!(harness.game().editor.selection.is_empty(), "{percent}% at {zoom}x");
    }
}

#[test]
fn viewport_clicks_reach_cameras_empty_parents_and_screen_anchored_hud() {
    let mut harness = harness(150);
    harness.game_mut().editor.set_tool(editor::EditorTool::Select);
    let empty_position = Vec2::new(-90.0, -30.0);
    let camera_position = Vec2::new(100.0, 35.0);
    let world = harness.world_mut();
    let empty = world.create_entity();
    world.add_component(&empty, common::Transform2D::new(empty_position)).unwrap();
    let camera = world.create_entity();
    world.add_component(&camera, common::Transform2D::new(camera_position)).unwrap();
    world.add_component(&camera, common::Camera::default()).unwrap();
    let label = world.create_entity();
    let offset_pixels = Vec2::new(-50.0, 35.0);
    world.add_component(&label, ecs::UiLabel {
        anchor: ecs::UiAnchor::TopRight,
        offset: offset_pixels,
        ..Default::default()
    }).unwrap();
    harness.step(STEP, &[]);

    for (entity, position) in [(empty, empty_position), (camera, camera_position)] {
        let position_pixels = harness.game().editor.world_to_screen(position) * 1.5;
        click(&mut harness, position_pixels);
        assert_eq!(harness.game().editor.selection.primary(), Some(entity));
    }
    let viewport = harness.game().editor.scene_view_bounds().unwrap();
    let anchor_pixels = Vec2::new(viewport.right(), viewport.y) * 1.5 + offset_pixels;
    harness.game_mut().editor.viewport.set_camera_position(Vec2::new(300.0, -200.0));
    harness.game_mut().editor.viewport.set_camera_zoom(2.0);
    click(&mut harness, anchor_pixels);
    assert_eq!(harness.game().editor.selection.primary(), Some(label));
}

#[test]
fn marquee_and_escape_restart_viewport_click_cycling() {
    let mut harness = harness(100);
    let front = sprite(&mut harness);
    harness.game_mut().editor.set_tool(editor::EditorTool::Select);
    let world = harness.world_mut();
    let handle = world.create_entity();
    world.add_component(&handle, common::Transform2D::default()).unwrap();
    harness.step(STEP, &[]);
    let center = harness.game().editor.world_to_screen(Vec2::ZERO);

    click(&mut harness, center);
    assert_eq!(harness.game().editor.selection.primary(), Some(front));
    harness.step(STEP, &[InputEvent::KeyPressed(input::prelude::KeyCode::Escape)]);
    harness.step(STEP, &[InputEvent::KeyReleased(input::prelude::KeyCode::Escape)]);
    assert!(harness.game().editor.selection.is_empty());
    click(&mut harness, center);
    assert_eq!(harness.game().editor.selection.primary(), Some(front));
    click(&mut harness, center);
    assert_eq!(harness.game().editor.selection.primary(), Some(handle));
    click(&mut harness, center);
    assert_eq!(harness.game().editor.selection.primary(), Some(front));

    harness.step(STEP, &[
        pointer(center - Vec2::splat(35.0)),
        InputEvent::MouseButtonPressed(MouseButton::Left),
    ]);
    harness.step(STEP, &[pointer(center + Vec2::splat(35.0))]);
    harness.step(STEP, &[InputEvent::MouseButtonReleased(MouseButton::Left)]);
    assert_eq!(harness.game().editor.selection.len(), 2);
    click(&mut harness, center);
    assert_eq!(harness.game().editor.selection.primary(), Some(front));
    assert_eq!(harness.game().editor.selection.len(), 1);
}

#[test]
fn successive_modifier_clicks_cycle_through_overlaps_without_changing_the_primary() {
    use input::prelude::KeyCode;

    for modifier in [KeyCode::ShiftLeft, KeyCode::ControlLeft] {
        let mut harness = harness(100);
        let front = sprite(&mut harness);
        let back = sprite(&mut harness);
        harness.game_mut().editor.set_tool(editor::EditorTool::Select);
        let world = harness.world_mut();
        let handle = world.create_entity();
        world.add_component(&handle, common::Transform2D::default()).unwrap();
        let primary = world.create_entity();
        world.add_component(&primary, common::Transform2D::new(Vec2::splat(100.0))).unwrap();
        harness.step(STEP, &[]);
        let primary_position = harness.game().editor.world_to_screen(Vec2::splat(100.0));
        let center = harness.game().editor.world_to_screen(Vec2::ZERO);
        click(&mut harness, primary_position);
        assert_eq!(harness.game().editor.selection.primary(), Some(primary));
        harness.step(STEP, &[InputEvent::KeyPressed(modifier)]);
        for entity in [front, back, handle] {
            click(&mut harness, center);
            let selection = &harness.game().editor.selection;
            assert_eq!(selection.primary(), Some(primary));
            assert!(selection.contains(entity), "{modifier:?} click should reach {entity:?}");
        }
    }
}

#[test]
fn a_scaled_marquee_draws_at_the_pointer_corners_and_selects_what_it_encloses() {
    let mut harness = harness(150);
    let entity = sprite(&mut harness);
    let center = harness.game().editor.world_to_screen(Vec2::ZERO);
    let start = (center - Vec2::new(65.0, 55.0)) * 1.5;
    let end = (center + Vec2::new(65.0, 55.0)) * 1.5;
    harness.step(STEP, &[pointer(start), InputEvent::MouseButtonPressed(MouseButton::Left)]);
    harness.step(STEP, &[pointer(end)]);
    let expected = Rect::new(start.x, start.y, end.x - start.x, end.y - start.y);
    assert!(harness.ui_commands().iter().any(|command| matches!(command,
        DrawCommand::RectBorder { bounds, .. } if (bounds.center() - expected.center()).length() < 0.001
            && (bounds.width - expected.width).abs() < 0.001 && (bounds.height - expected.height).abs() < 0.001)));
    harness.step(STEP, &[InputEvent::MouseButtonReleased(MouseButton::Left)]);
    assert_eq!(harness.game().editor.selection.primary(), Some(entity));
}

#[test]
fn a_scaled_pan_moves_the_camera_by_the_pointer_distance_in_points() {
    let mut harness = harness(150);
    let center = harness.game().editor.world_to_screen(Vec2::ZERO) * 1.5;
    let before = harness.game().editor.viewport.camera_position();
    harness.step(STEP, &[pointer(center), InputEvent::MouseButtonPressed(MouseButton::Middle)]);
    harness.step(STEP, &[pointer(center + Vec2::new(60.0, 30.0))]);
    assert!((harness.game().editor.viewport.camera_position() - before - Vec2::new(-40.0, 20.0)).length() < 0.001);
}

#[test]
fn a_scaled_gizmo_drag_moves_the_entity_with_its_handle_and_undo_restores_it() {
    let mut harness = harness(150);
    let entity = sprite(&mut harness);
    harness.game_mut().editor.selection.select(entity);
    harness.game_mut().editor.set_tool(editor::EditorTool::Move);
    harness.game_mut().editor.view.snap = false;
    let center = harness.game().editor.world_to_screen(Vec2::ZERO) * 1.5;
    harness.step(STEP, &[pointer(center), InputEvent::MouseButtonPressed(MouseButton::Left)]);
    harness.step(STEP, &[pointer(center + Vec2::new(45.0, 30.0))]);
    harness.step(STEP, &[InputEvent::MouseButtonReleased(MouseButton::Left)]);
    assert!((harness.world().get::<common::Transform2D>(entity).unwrap().position - Vec2::new(30.0, -20.0)).length() < 0.001);
    harness.context(|game, context| game.undo_with_feedback(context.world));
    assert_eq!(harness.world().get::<common::Transform2D>(entity).unwrap().position, Vec2::ZERO);
}

#[test]
fn fractional_scissors_and_gpu_centers_share_the_same_snapped_rect() {
    let mut harness = harness(150);
    harness.set_window_size(Vec2::new(1601.0, 1001.0));
    harness.step(STEP, &[]);
    let bounds = harness.game().editor.scene_view_bounds().unwrap();
    let mut camera = common::Camera::default();
    let mut sprites = renderer::sprite::SpriteBatcher::new();
    let mut scissor = None;
    let world = ecs::World::new();
    harness.game_mut().render(&mut engine_core::contexts::RenderContext {
        world: &world, sprites: &mut sprites, camera: &mut camera,
        window_size: Vec2::new(1601.0, 1001.0), ui_commands: &[],
        glyph_textures: &Default::default(), viewport_scissor: &mut scissor,
    });
    let scissor = scissor.unwrap();
    let (left, top) = ((bounds.x * 1.5).floor(), (bounds.y * 1.5).floor());
    assert_eq!(scissor, common::Rect::new(left, top,
        (bounds.right() * 1.5).ceil() - left, (bounds.bottom() * 1.5).ceil() - top));
    let center = camera.world_to_screen(harness.game().editor.viewport.camera_position());
    assert!((center - scissor.center()).length() < 0.001);
}

/// Where the dialog drew `label`, in physical pixels, nudged into the glyphs from the
/// baseline-left origin the text command carries: a press there lands in the button.
fn drawn_label(harness: &GameHarness<EditorGame<DummyGame>>, label: &str) -> Vec2 {
    harness.ui_commands().iter().find_map(|command| match command {
        DrawCommand::Text { data, .. } if data.text == label => Some(data.position + Vec2::new(8.0, -4.0)),
        _ => None,
    }).unwrap_or_else(|| panic!("the dialog drew {label}"))
}

fn assert_dialog_and_buttons_inside(harness: &GameHarness<EditorGame<DummyGame>>, labels: &[&str]) {
    let panel = editor::ConfirmDialog::panel_rect(WINDOW / 2.0);
    let physical = Rect::new(panel.x * 2.0, panel.y * 2.0, panel.width * 2.0, panel.height * 2.0);
    assert!(physical.x >= 0.0 && physical.y >= 0.0 && physical.right() <= WINDOW.x && physical.bottom() <= WINDOW.y);
    assert!(harness.ui_commands().iter().any(|command| matches!(command,
        DrawCommand::RectBorder { bounds, .. } if *bounds == physical)));
    for label in labels {
        assert!(harness.ui_commands().iter().any(|command| matches!(command,
            DrawCommand::Text { data, .. } if data.text == *label && physical.contains(data.position))));
    }
}

#[test]
fn the_scene_dialog_is_inside_a_double_scale_window_and_its_cancel_button_works() {
    let mut harness = harness(200);
    harness.game_mut().scene_confirm.pending_action = Some(super::scene_confirm::PendingSceneAction::NewScene);
    harness.step(STEP, &[]);
    assert_dialog_and_buttons_inside(&harness, &["Save", "Discard", "Cancel"]);
    let cancel = drawn_label(&harness, "Cancel");
    harness.step(STEP, &[pointer(cancel), InputEvent::MouseButtonPressed(MouseButton::Left)]);
    harness.step(STEP, &[InputEvent::MouseButtonReleased(MouseButton::Left)]);
    assert!(harness.game().scene_confirm.pending_action.is_none());
}

#[test]
fn the_stop_dialog_is_inside_a_double_scale_window_and_its_cancel_button_works() {
    let mut harness = harness(200);
    harness.game_mut().stop_confirm.pending = true;
    harness.step(STEP, &[]);
    assert_dialog_and_buttons_inside(&harness, &["Keep", "Discard", "Cancel"]);
    let cancel = drawn_label(&harness, "Cancel");
    harness.step(STEP, &[pointer(cancel), InputEvent::MouseButtonPressed(MouseButton::Left)]);
    harness.step(STEP, &[InputEvent::MouseButtonReleased(MouseButton::Left)]);
    assert!(!harness.game().stop_confirm.pending);
}

#[test]
fn the_status_bar_stays_at_the_physical_bottom_and_a_double_scale_window_goes_narrow() {
    let mut harness = harness(200);
    let color = harness.game().editor.theme.status_bar_bg;
    let bounds = harness.ui_commands().iter().find_map(|command| match command {
        DrawCommand::Rect { bounds, color: drawn, .. } if *drawn == color && bounds.bottom() == WINDOW.y => Some(*bounds),
        _ => None,
    }).expect("status bar at the window bottom");
    assert_eq!(bounds.x, 0.0);
    assert_eq!(bounds.width, WINDOW.x);
    assert!(bounds.y > 0.0);
    harness.set_window_size(Vec2::new(1024.0, 720.0));
    harness.step(STEP, &[]);
    assert!(harness.game().editor.dock_area.is_narrow());
}

#[test]
fn the_selected_scale_persists_and_shortcuts_step_and_reset_it() {
    use input::prelude::KeyCode;
    let mut harness = harness(150);
    harness.step(STEP, &[InputEvent::KeyPressed(KeyCode::ControlLeft)]);
    harness.step(STEP, &[InputEvent::KeyPressed(KeyCode::Equal)]);
    assert_eq!(harness.game().ui_scale, UiScale::Percent(175));
    harness.game_mut().save_preferences_now();
    let saved = engine_core::save_store::read(&harness.game().prefs_slot).unwrap().unwrap();
    assert_eq!(editor::EditorPreferences::from_json(&saved).unwrap().ui_scale, UiScale::Percent(175));
    harness.step(STEP, &[InputEvent::KeyReleased(KeyCode::Equal), InputEvent::KeyPressed(KeyCode::Minus)]);
    assert_eq!(harness.game().ui_scale, UiScale::Percent(150));
    harness.step(STEP, &[InputEvent::KeyPressed(KeyCode::Digit0)]);
    assert_eq!(harness.game().ui_scale, UiScale::FollowDisplay);
}

#[test]
fn a_scale_shortcut_during_a_gizmo_drag_is_refused_and_says_so() {
    use input::prelude::KeyCode;
    let mut harness = harness(150);
    harness.step(STEP, &[InputEvent::KeyPressed(KeyCode::ControlLeft)]);
    harness.game_mut().gizmo_drag = Some(super::gizmo_drag::GizmoDragState {
        entities: Vec::new(), accumulated_rotation: 0.0,
    });
    harness.step(STEP, &[InputEvent::KeyPressed(KeyCode::Equal)]);
    assert_eq!(harness.game().ui_scale, UiScale::Percent(150));
    assert_eq!(harness.game().editor.status_bar.message(), Some("Finish or Escape the gesture first"));
}

#[test]
fn a_scale_shortcut_during_a_pan_is_refused_and_the_release_steps_it() {
    use input::prelude::KeyCode;
    let mut harness = harness(150);
    let center = harness.game().editor.world_to_screen(Vec2::ZERO) * 1.5;
    harness.step(STEP, &[pointer(center), InputEvent::MouseButtonPressed(MouseButton::Middle)]);
    assert!(harness.game().editor.viewport_input.is_panning());
    harness.step(STEP, &[InputEvent::KeyPressed(KeyCode::ControlLeft)]);
    harness.step(STEP, &[InputEvent::KeyPressed(KeyCode::Equal)]);
    assert_eq!(harness.game().ui_scale, UiScale::Percent(150));
    assert_eq!(harness.game().editor.status_bar.message(), Some("Finish or Escape the gesture first"));
    harness.step(STEP, &[InputEvent::MouseButtonReleased(MouseButton::Middle), InputEvent::KeyReleased(KeyCode::Equal)]);
    harness.step(STEP, &[InputEvent::KeyPressed(KeyCode::Equal)]);
    assert_eq!(harness.game().ui_scale, UiScale::Percent(175));
}

#[derive(Default)]
struct HudGame {
    seen_scale: f32,
    seen_window: Vec2,
    seen_bounds: Rect,
    projection: common::Camera,
}
impl Game for HudGame {
    fn update(&mut self, context: &mut GameContext) {
        self.seen_scale = context.ui.pixels_per_point();
        self.seen_window = context.window_size;
        self.seen_bounds = context.game_ui_bounds();
        // A game can offer its standalone camera even under the editor.
        context.set_game_ui_camera(common::Camera::new(Vec2::ZERO, context.window_size));
        self.projection = context.game_ui_camera();
        context.ui.label_styled("Inner HUD", Vec2::new(400.0, 200.0), ui::Color::WHITE, 14.0);
    }
}

#[test]
fn world_labels_use_the_render_camera_even_in_a_panned_dock() {
    let mut game = EditorGame::new(HudGame::default());
    game.prefs_slot = editor_game().prefs_slot;
    let mut harness = GameHarness::new(game, GameConfig { width: 1200, height: 800, ..Default::default() });
    harness.step(STEP, &[]);
    harness.context(|game, context| super::test_support::press_play(game, context.world));
    for (percent, zoom, window) in [(100, 0.75, WINDOW), (150, 1.5, Vec2::new(1361., 873.))] {
        harness.set_window_size(window);
        harness.game_mut().ui_scale = UiScale::Percent(percent);
        harness.game_mut().editor.set_camera_follow(false);
        let viewport = &mut harness.game_mut().editor.viewport;
        viewport.set_camera_position(Vec2::new(23., -44.));
        viewport.set_camera_zoom(zoom);
        harness.step(STEP, &[]);
        let (rendered, _) = super::tests::render_with(harness.game_mut(), window);
        let projection = &harness.game().inner.projection;
        assert_eq!(projection, &rendered);
        assert_eq!(projection.zoom, zoom * percent as f32 / 100.);
        let point = Vec2::new(123., -90.);
        let expected = harness.game().editor.world_to_screen(point) * (percent as f32 / 100.);
        assert!(projection.world_to_screen(point).distance(expected) < 1.);
    }
}

#[test]
fn the_inner_hud_and_bottom_right_scene_button_stay_physical_at_editor_scale() {
    let mut game = EditorGame::new(HudGame::default());
    game.prefs_slot = editor_game().prefs_slot;
    let mut harness = GameHarness::new(game, GameConfig { width: 1600, height: 1000, ..Default::default() });
    harness.step(STEP, &[]);
    harness.game_mut().ui_scale = UiScale::Percent(150);
    harness.step(STEP, &[]);
    let center = harness.game().editor.scene_view_bounds().unwrap().center() * 1.5;
    let size = Vec2::new(120.0, 32.0);
    let entity = harness.world_mut().create_entity();
    harness.world_mut().add_component(&entity, ecs::UiButton {
        text: "Tail button".into(), id: "tail".into(), anchor: ecs::UiAnchor::BottomRight,
        offset: center - WINDOW + size / 2.0, size, ..Default::default()
    }).unwrap();
    harness.context(|game, context| super::test_support::press_play(game, context.world));
    harness.step(STEP, &[]);
    assert_eq!(harness.game().inner.seen_scale, 1.0);
    assert_eq!(harness.game().inner.seen_window, WINDOW);
    // A scene button is drawn at the theme's own body size, unscaled like the inner HUD's.
    let body_size = harness.game().editor.theme.fonts.body;
    for (label, font_size) in [("Inner HUD", 14.0), ("Tail button", body_size)] {
        assert!(harness.ui_commands().iter().any(|command| matches!(command,
            DrawCommand::Text { data, .. } if data.text == label && data.font_size == font_size)));
    }
    let clip = harness.game().editor.scene_view_bounds().unwrap();
    let physical_clip = Rect::new(clip.x * 1.5, clip.y * 1.5, clip.width * 1.5, clip.height * 1.5);
    assert_eq!(harness.game().inner.seen_bounds, physical_clip);
    assert!(harness.ui_commands().iter().any(|command| matches!(command,
        DrawCommand::PushClipRect { bounds } if *bounds == physical_clip)));
    harness.step(STEP, &[pointer(center), InputEvent::MouseButtonPressed(MouseButton::Left)]);
    harness.step(STEP, &[InputEvent::MouseButtonReleased(MouseButton::Left)]);
    harness.step(STEP, &[]);
    assert!(harness.world().read_events::<engine_core::UiButtonPressed>().iter().any(|event| event.id == "tail"));
    harness.context(|_, context| assert_eq!(context.ui.pixels_per_point(), 1.5));

    harness.set_window_size(Vec2::new(1280.0, 780.0));
    harness.step(STEP, &[]);
    let resized = harness.game().editor.scene_view_bounds().unwrap();
    let game_bounds = harness.game().inner.seen_bounds;
    assert_ne!(game_bounds, physical_clip);
    assert_eq!(game_bounds, Rect::from_pos_size(resized.position() * 1.5, resized.size() * 1.5));
}

#[test]
fn a_scene_button_accepts_a_new_click_when_display_scale_cancels_an_editor_pan() {
    let mut harness = harness(100);
    harness.game_mut().ui_scale = UiScale::FollowDisplay;
    let center = harness.game().editor.scene_view_bounds().expect("scene view").center();
    let size = Vec2::new(120.0, 32.0);
    let button = harness.world_mut().create_entity();
    harness.world_mut().add_component(&button, ecs::UiButton {
        text: "Game button".into(),
        id: "game-button".into(),
        offset: center - size / 2.0,
        size,
        ..Default::default()
    }).unwrap();
    harness.context(|game, context| super::test_support::press_play(game, context.world));
    harness.step(STEP, &[]);
    harness.step(STEP, &[pointer(center), InputEvent::MouseButtonPressed(MouseButton::Middle)]);
    assert!(harness.game().editor.viewport_input.is_panning());

    harness.set_display_scale(1.05);
    harness.step(STEP, &[InputEvent::MouseButtonPressed(MouseButton::Left)]);
    harness.step(STEP, &[InputEvent::MouseButtonReleased(MouseButton::Left)]);
    harness.step(STEP, &[]);
    assert!(!harness.game().editor.viewport_input.is_panning());
    assert!(harness.world().read_events::<engine_core::UiButtonPressed>()
        .iter().any(|event| event.entity == button));
}

#[test]
fn control_plus_and_minus_resize_editor_text_from_the_main_keyboard_and_number_pad() {
    use input::prelude::KeyCode;
    for (increase, decrease, shifted) in [
        (KeyCode::Equal, KeyCode::Minus, true),
        (KeyCode::NumpadAdd, KeyCode::NumpadSubtract, false),
    ] {
        let mut harness = harness(100);
        let body_size = harness.game().editor.theme.fonts.body;
        harness.step(STEP, &[InputEvent::KeyPressed(KeyCode::ControlLeft)]);
        if shifted { harness.step(STEP, &[InputEvent::KeyPressed(KeyCode::ShiftLeft)]); }
        harness.step(STEP, &[InputEvent::KeyPressed(increase)]);
        assert_eq!(harness.game().ui_scale, UiScale::Percent(125));
        harness.step(STEP, &[InputEvent::KeyReleased(increase), InputEvent::KeyReleased(KeyCode::ShiftLeft)]);
        assert!(harness.ui_commands().iter().any(|command| matches!(command,
            DrawCommand::Text { data, .. } if data.text == "Hierarchy" && data.font_size == body_size * 1.25)));
        harness.step(STEP, &[InputEvent::KeyPressed(decrease)]);
        assert_eq!(harness.game().ui_scale, UiScale::Percent(100));
        harness.step(STEP, &[InputEvent::KeyReleased(decrease)]);
        assert!(harness.ui_commands().iter().any(|command| matches!(command,
            DrawCommand::Text { data, .. } if data.text == "Hierarchy" && data.font_size == body_size)));
    }
}
