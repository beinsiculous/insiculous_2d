use std::sync::{Arc, Mutex};

use editor::status_bar::STATUS_BAR_HEIGHT;
use glam::Vec2;

use super::shortcuts::KeyRoute;
use super::test_support::{editor_game, press_mouse, release_mouse, DummyGame};
use super::{EditorGame, TextClipboard};
use winit::keyboard::KeyCode;

#[derive(Default)]
struct FakeClipboard {
    copies: Mutex<Vec<String>>,
}

impl TextClipboard for FakeClipboard {
    fn copy(&self, text: String) -> Result<(), String> {
        self.copies.lock().expect("the copies lock").push(text);
        Ok(())
    }
}

fn click_copy(editor: &mut EditorGame<DummyGame>, label: &str) {
    let window = Vec2::new(1280.0, 720.0);
    let font_size = editor.editor.theme.fonts.small;
    let mut measuring_ui = ui::UIContext::new();
    let input = input::InputHandler::new();
    measuring_ui.begin_frame(&input, window);
    let version_width = measuring_ui.measure_text_styled("v0.1.0", font_size).x;
    let copy_width =
        measuring_ui.measure_text_styled(label, font_size).x + 2.0 * editor::layout::PADDING;
    measuring_ui.end_frame();
    let on_copy = Vec2::new(
        window.x - 2.0 * editor::layout::PADDING - version_width - copy_width / 2.0,
        window.y - STATUS_BAR_HEIGHT / 2.0,
    );

    let mut input = input::InputHandler::new();
    let mut ui = ui::UIContext::new();
    press_mouse(&mut input, on_copy);
    ui.begin_frame(&input, window);
    editor.draw_status_bar(&mut ui, window);
    ui.end_frame();
    release_mouse(&mut input);
    ui.begin_frame(&input, window);
    editor.draw_status_bar(&mut ui, window);
    ui.end_frame();
}

#[test]
fn an_immediate_copy_carries_the_shown_error_and_reports_success() {
    let mut editor = editor_game();
    let clipboard = Arc::new(FakeClipboard::default());
    editor.system_clipboard = Some(clipboard.clone());
    editor.editor.status_bar.show_error("Preview failed");

    click_copy(&mut editor, "Copy");

    assert_eq!(
        clipboard.copies.lock().expect("the copies lock").as_slice(),
        ["Error: Preview failed"]
    );
    assert_eq!(
        editor.editor.status_bar.shown_text().as_deref(),
        Some("Error: Preview failed")
    );
    assert!(editor.editor.status_bar.is_showing_error(), "a copy never dismisses the error");
}

#[derive(Default)]
struct FailingClipboard {
    copies: Mutex<Vec<String>>,
}

impl TextClipboard for FailingClipboard {
    fn copy(&self, text: String) -> Result<(), String> {
        self.copies.lock().expect("the copies lock").push(text);
        Err("the clipboard is occupied".to_string())
    }
}

#[test]
fn a_failed_copy_preserves_the_error_and_retries_its_text() {
    let mut editor = editor_game();
    let clipboard = Arc::new(FailingClipboard::default());
    editor.system_clipboard = Some(clipboard.clone());
    let link = editor::open_file_request("scripts/paddle.rhai");
    editor.editor.status_bar.show_linked_error("Preview failed", Some(link.clone()));

    click_copy(&mut editor, "Copy");
    click_copy(&mut editor, "Copy failed");

    assert_eq!(editor.editor.status_bar.shown_text().as_deref(), Some("Error: Preview failed"));
    assert_eq!(editor.editor.status_bar.link(), Some(&link));
    assert_eq!(
        clipboard.copies.lock().expect("the copies lock").as_slice(),
        ["Error: Preview failed", "Error: Preview failed"]
    );
}

#[test]
fn the_status_mirror_queues_every_error_raised_before_a_poll() {
    let mut editor = editor_game();
    let mirror = Arc::new(Mutex::new(editor::status_bar::StatusMirror::default()));
    editor.status_text_mirror = Some(mirror.clone());
    editor.editor.status_bar.show_error("First failure");
    editor.editor.status_bar.show_error("Second failure");
    editor.sync_status_text_mirror();

    let snapshot = mirror.lock().expect("the mirror lock").clone();
    assert_eq!(snapshot.current.text, "Error: Second failure");
    assert_eq!(snapshot.current.revision, 2, "each refusal revises the current status");
    assert!(snapshot.current.error);
    let pending: Vec<String> = snapshot.pending_errors.into_iter().map(|error| error.text).collect();
    assert_eq!(pending, ["Error: First failure", "Error: Second failure"]);
}


#[test]
fn an_unavailable_clipboard_preserves_the_error_and_disables_the_web_menu_item() {
    let mut editor = editor_game();
    let link = editor::open_file_request("scripts/paddle.rhai");
    editor.editor.status_bar.show_linked_error("Preview failed", Some(link.clone()));

    editor.copy_status_text("Error: Preview failed".to_string());
    editor.sync_copy_status_item();

    assert_eq!(editor.editor.status_bar.shown_text().as_deref(), Some("Error: Preview failed"));
    assert_eq!(editor.editor.status_bar.link(), Some(&link));
    let disabled = editor.editor.menu_bar.menus().iter().flat_map(|menu| &menu.items).any(|item| {
        matches!(item, editor::MenuItem::Action { label, enabled: false, .. } if label == "Copy Status Message")
    });
    assert!(disabled, "the DOM-backed host disables its canvas clipboard menu item");
}

#[test]
fn the_status_shortcut_routes_during_play_without_leaking_to_the_game() {
    let mut editor = editor_game();
    editor.system_clipboard = Some(Arc::new(FakeClipboard::default()));
    editor.editor.set_play_state(editor::EditorPlayState::Playing);

    let route = editor.route_editor_key(
        KeyCode::KeyC,
        false,
        editor::Modifiers { ctrl: true, shift: true },
    );

    assert!(matches!(route, KeyRoute::Editor { action: editor::EditorAction::CopyStatus, .. }));
}
