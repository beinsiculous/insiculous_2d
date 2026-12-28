//! Window focus-loss integration tests for live editor gestures.

use ecs::{EntityId, World};
use editor::conductor::{ConductorKeyAction, SidebarSection, drop_action};
use editor::{DragPayload, EditorTool, PanelId};
use engine_core::{GameConfig, test_support::GameHarness};
use glam::Vec2;
use input::{InputEvent, prelude::MouseButton};
use winit::event::WindowEvent;

use super::EditorGame;
use super::test_support::{DummyGame, editor_game, melody_song, position};

const STEP: f32 = 1.0 / 60.0;

fn editor_harness() -> GameHarness<EditorGame<DummyGame>> {
    let mut harness = GameHarness::new(
        editor_game(),
        GameConfig { width: 1600, height: 1000, ..Default::default() },
    );
    harness.step(STEP, &[]);
    harness
}

fn spawn_sprite_at(harness: &mut GameHarness<EditorGame<DummyGame>>, world_pos: Vec2) -> EntityId {
    let entity = harness.world_mut().create_entity();
    harness
        .world_mut()
        .add_component(&entity, common::Transform2D::new(world_pos))
        .ok();
    harness
        .world_mut()
        .add_component(&entity, ecs::sprite_components::Sprite::new(0))
        .ok();
    harness.step(STEP, &[]);
    entity
}

fn physical_for_world(harness: &GameHarness<EditorGame<DummyGame>>, world_pos: Vec2) -> Vec2 {
    let game = harness.game();
    game.editor.world_to_screen(world_pos) * game.resolved_ui_scale
}

fn step_focus_lost(harness: &mut GameHarness<EditorGame<DummyGame>>) {
    harness.handle_window_event(&WindowEvent::Focused(false));
    harness.step(STEP, &[]);
}

fn step_focus_gained_and_click(
    harness: &mut GameHarness<EditorGame<DummyGame>>,
    target_world: Vec2,
) {
    harness.handle_window_event(&WindowEvent::Focused(true));
    let point = physical_for_world(harness, target_world);
    harness.step(
        STEP,
        &[
            InputEvent::MouseMoved(point.x, point.y),
            InputEvent::MouseButtonPressed(MouseButton::Left),
        ],
    );
    harness.step(STEP, &[InputEvent::MouseButtonReleased(MouseButton::Left)]);
}

fn find_drawn_text(
    commands: &[ui::DrawCommand],
    panel_physical: ui::Rect,
    label: &str,
) -> Option<Vec2> {
    commands.iter().find_map(|command| match command {
        ui::DrawCommand::Text { data, .. }
            if data.text == label && panel_physical.contains(data.position) =>
        {
            Some(data.position)
        }
        ui::DrawCommand::TextPlaceholder { text, position, .. }
            if text == label && panel_physical.contains(*position) =>
        {
            Some(*position)
        }
        _ => None,
    })
}

pub(super) fn find_text_box_center(
    commands: &[ui::DrawCommand],
    panel_physical: ui::Rect,
    label: &str,
) -> Vec2 {
    let text_pos = find_drawn_text(commands, panel_physical, label)
        .expect("target float text drawn inside panel");

    commands
        .iter()
        .rev()
        .find_map(|command| match command {
            ui::DrawCommand::Rect { bounds, corner_radius, .. }
                if *corner_radius > 0.0
                    && bounds.width > 20.0
                    && bounds.height > 10.0
                    && bounds.height < 40.0
                    && bounds.contains(text_pos + Vec2::new(2.0, -2.0)) =>
            {
                Some(bounds.center())
            }
            _ => None,
        })
        .unwrap_or(text_pos + Vec2::new(8.0, -4.0))
}

#[test]
fn test_focus_loss_cancels_gizmo_drag_restores_transform_and_allows_fresh_click() {
    let mut harness = editor_harness();
    let dragged = spawn_sprite_at(&mut harness, Vec2::ZERO);
    let other = spawn_sprite_at(&mut harness, Vec2::new(250.0, 0.0));

    harness.game_mut().editor.selection.select(dragged);
    harness.game_mut().editor.set_tool(EditorTool::Move);
    harness.step(STEP, &[]);

    let handle_point = physical_for_world(&harness, Vec2::ZERO);
    harness.step(
        STEP,
        &[
            InputEvent::MouseMoved(handle_point.x, handle_point.y),
            InputEvent::MouseButtonPressed(MouseButton::Left),
        ],
    );
    let drag_point = physical_for_world(&harness, Vec2::new(80.0, 0.0));
    harness.step(STEP, &[InputEvent::MouseMoved(drag_point.x, drag_point.y)]);

    assert!(harness.game().editor.gizmo.is_active());
    assert!(harness.game().gizmo_drag.is_some());
    assert_ne!(position(harness.world(), dragged), Vec2::ZERO);

    step_focus_lost(&mut harness);

    assert!(harness.game().gizmo_drag.is_none());
    assert!(!harness.game().editor.gizmo.is_active());
    assert_eq!(position(harness.world(), dragged), Vec2::ZERO);
    assert!(!harness.game().command_history.can_undo());

    step_focus_gained_and_click(&mut harness, Vec2::new(250.0, 0.0));
    assert_eq!(harness.game().editor.selection.primary(), Some(other));
}

#[test]
fn test_focus_loss_cancels_marquee_without_selecting_and_allows_fresh_click() {
    let mut harness = editor_harness();
    let _enclosed = spawn_sprite_at(&mut harness, Vec2::ZERO);
    let target = spawn_sprite_at(&mut harness, Vec2::new(250.0, 0.0));

    let start_point = physical_for_world(&harness, Vec2::new(-100.0, 100.0));
    let end_point = physical_for_world(&harness, Vec2::new(100.0, -100.0));
    harness.step(
        STEP,
        &[
            InputEvent::MouseMoved(start_point.x, start_point.y),
            InputEvent::MouseButtonPressed(MouseButton::Left),
        ],
    );
    harness.step(STEP, &[InputEvent::MouseMoved(end_point.x, end_point.y)]);

    assert!(harness.game().editor.viewport_input.has_pending_marquee());
    assert!(harness.game().editor.selection.is_empty());

    step_focus_lost(&mut harness);

    assert!(!harness.game().editor.viewport_input.has_pending_marquee());
    assert!(harness.game().editor.selection.is_empty());

    step_focus_gained_and_click(&mut harness, Vec2::new(250.0, 0.0));
    assert_eq!(harness.game().editor.selection.primary(), Some(target));
}

#[test]
fn test_focus_loss_cancels_viewport_pan_and_allows_fresh_click() {
    let mut harness = editor_harness();
    let target = spawn_sprite_at(&mut harness, Vec2::new(250.0, 0.0));

    let start_point = physical_for_world(&harness, Vec2::ZERO);
    let drag_point = physical_for_world(&harness, Vec2::new(40.0, 20.0));
    harness.step(
        STEP,
        &[
            InputEvent::MouseMoved(start_point.x, start_point.y),
            InputEvent::MouseButtonPressed(MouseButton::Middle),
        ],
    );
    harness.step(STEP, &[InputEvent::MouseMoved(drag_point.x, drag_point.y)]);
    assert!(harness.game().editor.viewport_input.is_panning());

    step_focus_lost(&mut harness);
    assert!(!harness.game().editor.viewport_input.is_panning());

    let camera_after_blur = harness.game().editor.viewport.camera_position();
    harness.handle_window_event(&WindowEvent::Focused(true));
    let stray_point = physical_for_world(&harness, Vec2::new(120.0, 60.0));
    harness.step(STEP, &[InputEvent::MouseMoved(stray_point.x, stray_point.y)]);
    assert!(!harness.game().editor.viewport_input.is_panning());
    assert_eq!(harness.game().editor.viewport.camera_position(), camera_after_blur);

    step_focus_gained_and_click(&mut harness, Vec2::new(250.0, 0.0));
    assert_eq!(harness.game().editor.selection.primary(), Some(target));
}

#[test]
fn test_display_scale_change_cancels_pan_until_release() {
    let mut harness = editor_harness();
    let point = physical_for_world(&harness, Vec2::ZERO);
    harness.step(STEP, &[
        InputEvent::MouseMoved(point.x, point.y),
        InputEvent::MouseButtonPressed(MouseButton::Middle),
    ]);
    assert!(harness.game().editor.viewport_input.is_panning());
    let camera = harness.game().editor.viewport.camera_position();

    harness.set_display_scale(1.25);
    harness.steps(2, STEP);
    assert_eq!(harness.game().resolved_ui_scale, 1.25);
    assert!(!harness.game().editor.viewport_input.is_panning());
    assert_eq!(harness.game().editor.viewport.camera_position(), camera);

    harness.step(STEP, &[InputEvent::MouseButtonReleased(MouseButton::Middle)]);
    let point = physical_for_world(&harness, Vec2::ZERO);
    harness.step(STEP, &[
        InputEvent::MouseMoved(point.x, point.y),
        InputEvent::MouseButtonPressed(MouseButton::Middle),
    ]);
    assert!(harness.game().editor.viewport_input.is_panning());
}

#[test]
fn test_display_scale_change_on_release_rolls_back_gizmo_drag() {
    let mut harness = editor_harness();
    let entity = spawn_sprite_at(&mut harness, Vec2::ZERO);
    harness.game_mut().editor.selection.select(entity);
    harness.game_mut().editor.set_tool(EditorTool::Move);
    harness.step(STEP, &[]);

    let handle = physical_for_world(&harness, Vec2::ZERO);
    harness.step(STEP, &[
        InputEvent::MouseMoved(handle.x, handle.y),
        InputEvent::MouseButtonPressed(MouseButton::Left),
    ]);
    let moved = physical_for_world(&harness, Vec2::new(80.0, 0.0));
    harness.step(STEP, &[InputEvent::MouseMoved(moved.x, moved.y)]);
    assert_ne!(position(harness.world(), entity), Vec2::ZERO);

    harness.set_display_scale(1.25);
    harness.step(STEP, &[InputEvent::MouseButtonReleased(MouseButton::Left)]);
    assert_eq!(harness.game().resolved_ui_scale, 1.25);
    assert_eq!(position(harness.world(), entity), Vec2::ZERO);
    assert!(!harness.game().command_history.can_undo());
}

#[test]
fn test_display_scale_change_cancels_a_click_in_the_exit_dialog_during_play() {
    let mut harness = editor_harness();
    harness.context(|game, context| {
        let entity = context.world.create_entity();
        game.command_history.push_already_executed(Box::new(
            editor::commands::CreateEntityCommand::already_created(context.world, entity),
        ));
        super::test_support::press_play(game, context.world);
    });
    harness.step(STEP, &[]);
    assert!(harness.game().editor.is_playing());
    assert!(!harness.game_mut().request_editor_exit());
    harness.step(STEP, &[]);

    let discard = find_text_box_center(
        harness.ui_commands(), ui::Rect::new(0.0, 0.0, 1600.0, 1000.0), "Discard",
    );
    harness.step(STEP, &[
        InputEvent::MouseMoved(discard.x, discard.y),
        InputEvent::MouseButtonPressed(MouseButton::Left),
    ]);
    assert!(harness.context(|_, context| context.ui.wants_mouse()));

    harness.set_display_scale(1.05);
    harness.step(STEP, &[InputEvent::MouseButtonReleased(MouseButton::Left)]);
    assert!(harness.game().exit_confirmation_up());
    assert!(!harness.exit_requested());
}

#[test]
fn test_focus_loss_cancels_asset_drag_without_dropping_and_allows_fresh_click() {
    let mut harness = editor_harness();
    let target = spawn_sprite_at(&mut harness, Vec2::new(250.0, 0.0));
    let entity_count_before = World::entity_count(harness.world());

    let scale = harness.game().resolved_ui_scale;
    let scene_center = harness
        .game()
        .editor
        .scene_view_bounds()
        .expect("scene view bounds exist")
        .center();
    let arm_pos = scene_center - Vec2::new(30.0, 0.0);
    let arm_physical = arm_pos * scale;
    let drag_physical = scene_center * scale;

    harness.step(
        STEP,
        &[
            InputEvent::MouseMoved(arm_physical.x, arm_physical.y),
            InputEvent::MouseButtonPressed(MouseButton::Left),
        ],
    );
    harness.game_mut().editor.drag_drop.arm(
        DragPayload::Texture { texture: editor::SpriteTexture { handle: 0, first_cell: None, is_master: false }, path: "hero.png".to_string() },
        arm_pos,
    );
    harness.step(STEP, &[InputEvent::MouseMoved(drag_physical.x, drag_physical.y)]);

    assert!(harness.game().editor.drag_drop.dragging_payload().is_some());
    assert!(harness.game().editor.drag_drop.suppresses_click());

    step_focus_lost(&mut harness);

    assert!(harness.game().editor.drag_drop.dragging_payload().is_none());
    assert!(!harness.game().editor.drag_drop.suppresses_click());
    assert_eq!(World::entity_count(harness.world()), entity_count_before);
    assert!(!harness.game().command_history.can_undo());

    step_focus_gained_and_click(&mut harness, Vec2::new(250.0, 0.0));
    assert_eq!(harness.game().editor.selection.primary(), Some(target));
}

#[test]
fn test_focus_loss_cancels_dock_tab_drag_without_moving_panel_and_allows_fresh_click() {
    let mut harness = editor_harness();
    let target = spawn_sprite_at(&mut harness, Vec2::new(250.0, 0.0));

    let original_group = harness
        .game()
        .editor
        .dock_area
        .group_of(PanelId::INSPECTOR)
        .expect("inspector group exists");
    let group_bounds = harness.game().editor.dock_area.groups()[original_group].bounds();
    let scale = harness.game().resolved_ui_scale;
    let tab_press_point = Vec2::new(group_bounds.x + 20.0, group_bounds.y + 12.0) * scale;
    let drop_zone_point = Vec2::new(16.0, group_bounds.center().y) * scale;

    harness.step(
        STEP,
        &[
            InputEvent::MouseMoved(tab_press_point.x, tab_press_point.y),
            InputEvent::MouseButtonPressed(MouseButton::Left),
        ],
    );
    harness.step(STEP, &[InputEvent::MouseMoved(drop_zone_point.x, drop_zone_point.y)]);

    assert_eq!(harness.game().editor.dock_area.dragged_tab(), Some(PanelId::INSPECTOR));
    assert!(harness.game().editor.dock_area.tab_press_pending());

    step_focus_lost(&mut harness);

    assert_eq!(harness.game().editor.dock_area.dragged_tab(), None);
    assert!(!harness.game().editor.dock_area.tab_press_pending());
    assert_eq!(
        harness.game().editor.dock_area.group_of(PanelId::INSPECTOR),
        Some(original_group)
    );

    step_focus_gained_and_click(&mut harness, Vec2::new(250.0, 0.0));
    assert_eq!(harness.game().editor.selection.primary(), Some(target));
}

#[test]
fn test_focus_loss_cancels_inspector_scrub_and_undo_does_not_resurrect_it() {
    let mut harness = editor_harness();
    let entity = spawn_sprite_at(&mut harness, Vec2::new(5.0, 0.0));
    harness.game_mut().editor.selection.select(entity);
    harness.step(STEP, &[]);

    let scale = harness.game().resolved_ui_scale;
    let content = harness
        .game()
        .editor
        .dock_area
        .get_panel(PanelId::INSPECTOR)
        .expect("inspector panel exists")
        .content_bounds();
    let panel_physical = ui::Rect::new(
        content.x * scale,
        content.y * scale,
        content.width * scale,
        content.height * scale,
    );
    let field_center = find_text_box_center(harness.ui_commands(), panel_physical, "5.00");

    harness.step(
        STEP,
        &[
            InputEvent::MouseMoved(field_center.x, field_center.y),
            InputEvent::MouseButtonPressed(MouseButton::Left),
        ],
    );
    harness.step(
        STEP,
        &[InputEvent::MouseMoved(field_center.x + 25.0 * scale, field_center.y)],
    );
    assert!((position(harness.world(), entity).x - 30.0).abs() < 0.01);

    step_focus_lost(&mut harness);
    assert!((position(harness.world(), entity).x - 5.0).abs() < 0.01);

    // One Undo after focus-loss rollback must not reapply the cancelled 30.0 value.
    harness.context(|editor, context| editor.undo_with_feedback(context.world));
    assert!(
        (position(harness.world(), entity).x - 5.0).abs() < 0.01,
        "undo resurrected cancelled scrub: {:?}",
        position(harness.world(), entity)
    );
}

#[test]
fn test_focus_loss_cancels_conductor_scrub_and_undo_does_not_resurrect_it() {
    let mut harness = editor_harness();
    let wav = DragPayload::Sound { path: "sounds/kick.wav".to_string() };
    {
        let game = harness.game_mut();
        game.song = Some(melody_song());
        game.follow_song();
        let add = drop_action(game.song.as_ref(), &wav);
        game.run_conductor_actions(vec![add]);
        game.editor
            .dock_area
            .move_panel_to_edge(PanelId::CONDUCTOR, editor::DockPosition::Left);
        game.editor.dock_area.show_panel(PanelId::CONDUCTOR);
        game.editor.conductor.sidebar_section = SidebarSection::Instruments;
    }
    harness.step(STEP, &[]);

    let scale = harness.game().resolved_ui_scale;
    let content = harness
        .game()
        .editor
        .dock_area
        .get_panel(PanelId::CONDUCTOR)
        .expect("conductor panel exists")
        .content_bounds();
    let sidebar_rect = editor::conductor::layout::compute(content).sidebar;
    let sidebar_physical = ui::Rect::new(
        sidebar_rect.x * scale,
        sidebar_rect.y * scale,
        sidebar_rect.width * scale,
        sidebar_rect.height * scale,
    );
    let field_center = find_text_box_center(harness.ui_commands(), sidebar_physical, "1.00");

    let gain_of = |game: &EditorGame<DummyGame>| -> f64 {
        let instrument = &game.song.as_ref().expect("song open").file().instruments[0];
        serde_json::to_value(instrument).expect("instrument serializes")["source"]["Sample"]["gain"]
            .as_f64()
            .expect("sample gain present")
    };
    assert!((gain_of(harness.game()) - 1.0).abs() < 0.001);

    harness.step(
        STEP,
        &[
            InputEvent::MouseMoved(field_center.x, field_center.y),
            InputEvent::MouseButtonPressed(MouseButton::Left),
        ],
    );
    harness.step(
        STEP,
        &[InputEvent::MouseMoved(field_center.x + 20.0 * scale, field_center.y)],
    );
    assert!(
        gain_of(harness.game()) > 1.5,
        "scrub should increase gain cleanly, got {}",
        gain_of(harness.game())
    );

    step_focus_lost(&mut harness);
    assert!((gain_of(harness.game()) - 1.0).abs() < 0.001);

    // One Conductor Undo after focus-loss rollback must not resurrect the cancelled gain.
    harness
        .game_mut()
        .run_conductor_key(ConductorKeyAction::Undo);
    assert!(
        (gain_of(harness.game()) - 1.0).abs() < 0.001,
        "conductor undo resurrected cancelled gain: {}",
        gain_of(harness.game())
    );
}
