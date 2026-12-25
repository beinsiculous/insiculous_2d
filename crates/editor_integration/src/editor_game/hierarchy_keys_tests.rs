use std::sync::{Arc, Mutex};

use ecs::{Name, World, WorldHierarchyExt};
use editor::{EditorAction, Modifiers, PanelId};
use glam::Vec2;
use ui::{AccessibleRole, UIContext};
use winit::keyboard::KeyCode;

use super::hierarchy_keys::HierarchyKey;
use super::shortcuts::KeyRoute;
use super::test_support::{editor_game, press_mouse, DummyGame};
use super::EditorGame;

const PLAIN: Modifiers = Modifiers { ctrl: false, shift: false };
const WINDOW: Vec2 = Vec2::new(1280.0, 720.0);

fn press_in(editor: &mut EditorGame<DummyGame>, panel: PanelId) {
    let position = editor
        .editor
        .dock_area
        .get_panel(panel)
        .expect("panel is laid out")
        .content_bounds()
        .center();
    let mut input = input::InputHandler::new();
    let mut ui = UIContext::new();
    press_mouse(&mut input, position);
    ui.begin_frame(&input, WINDOW);
    editor.settle_conductor(&ui);
    editor.settle_asset_browser(&ui);
    editor.settle_console(&ui);
    editor.settle_settings(&ui);
    editor.settle_hierarchy(&ui);
    ui.end_frame();
}

#[test]
fn hierarchy_click_claims_arrow_walk_and_escape_returns_arrows_to_scene_nudge() {
    let mut world = World::new();
    let parent = world.create_entity();
    world.add_component(&parent, Name::new("Parent")).ok();
    let child = world.create_entity();
    world.add_component(&child, Name::new("Child")).ok();
    world.set_parent(child, parent).ok();

    let mut editor = editor_game();
    editor.editor.update_layout(WINDOW);
    editor.editor.selection.select(parent);

    let mirror = Arc::new(Mutex::new(None));
    editor.focused_control_mirror = Some(Arc::clone(&mirror));

    // Render hierarchy once to populate visible_order, then press inside Hierarchy.
    let bounds = editor
        .editor
        .dock_area
        .get_panel(PanelId::HIERARCHY)
        .expect("hierarchy laid out")
        .content_bounds();
    press_in(&mut editor, PanelId::HIERARCHY);
    assert!(editor.editor.hierarchy.holds_keyboard);

    let input = input::InputHandler::new();
    let mut ui = UIContext::new();
    ui.begin_frame(&input, WINDOW);
    editor.editor.hierarchy.render(
        &mut ui,
        &world,
        &mut editor.editor.selection,
        bounds,
        &editor.editor.theme,
        &mut editor.editor.drag_drop,
    );
    editor.sync_editor_accessibility(&mut ui);
    ui.end_frame();

    let mirrored = mirror
        .lock()
        .expect("lock")
        .clone()
        .expect("focused tree item mirrored");
    assert_eq!(mirrored.panel, "Hierarchy");
    assert_eq!(mirrored.name, "Parent");
    assert_eq!(mirrored.role, AccessibleRole::TreeItem);

    // ArrowDown routes to Hierarchy and steps selection to Child.
    let route = editor.route_editor_key(KeyCode::ArrowDown, false, PLAIN);
    assert_eq!(route, KeyRoute::Hierarchy(HierarchyKey::Step(true)));
    editor.run_hierarchy_key(HierarchyKey::Step(true), &world);
    assert_eq!(editor.editor.selection.primary(), Some(child));

    // Escape releases Hierarchy so ArrowRight returns to Scene View nudging.
    let escape = editor.route_editor_key(KeyCode::Escape, false, PLAIN);
    assert_eq!(escape, KeyRoute::Hierarchy(HierarchyKey::Release));
    editor.run_hierarchy_key(HierarchyKey::Release, &world);
    assert!(!editor.editor.hierarchy.holds_keyboard);

    assert_eq!(
        editor.route_editor_key(KeyCode::ArrowRight, false, PLAIN),
        KeyRoute::Editor { action: EditorAction::NudgeRight, shift: false }
    );
}

#[test]
fn status_accessibility_events_forward_to_ui_without_starving_status_text_mirror() {
    let mut editor = editor_game();
    let status_mirror = Arc::new(Mutex::new(editor::status_bar::StatusMirror::default()));
    editor.status_text_mirror = Some(Arc::clone(&status_mirror));

    editor.editor.status_bar.show_error("Disk full");
    editor.editor.status_bar.show_message("Saved");

    let input = input::InputHandler::new();
    let mut ui = UIContext::new();
    ui.begin_frame(&input, WINDOW);
    editor.sync_status_text_mirror();
    editor.sync_editor_accessibility(&mut ui);
    let queued = ui.status_announcements().to_vec();
    ui.end_frame();

    let mirrored = status_mirror.lock().expect("lock");
    assert_eq!(mirrored.pending_errors.len(), 1);
    assert_eq!(mirrored.pending_errors[0].text, "Error: Disk full");
    assert_eq!(queued.len(), 2);
    assert_eq!(queued[0].text, "Error: Disk full");
    assert!(queued[0].is_error);
    assert_eq!(queued[1].text, "Saved");
    assert!(!queued[1].is_error);
}
