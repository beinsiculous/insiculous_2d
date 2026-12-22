//! Headless integration tests for inner-game modal input isolation inside Editor Play.

use editor::PanelId;
use engine_core::{test_support::GameHarness, GameConfig};
use glam::Vec2;
use input::{prelude::MouseButton, InputEvent};
use winit::keyboard::KeyCode;

use super::focus_loss_tests::find_text_box_center;
use super::test_support::{editor_game, press_play};
use super::EditorGame;

const STEP: f32 = 1.0 / 60.0;

#[test]
fn test_exit_confirmation_buttons_stay_clickable_while_inner_modal_is_active() {
    let mut harness = GameHarness::new(
        editor_game(),
        GameConfig { width: 1600, height: 1000, ..Default::default() },
    );
    harness.step(STEP, &[]);
    harness.context(|game, context| {
        let entity = context.world.create_entity();
        game.command_history.push_already_executed(Box::new(
            editor::commands::CreateEntityCommand::already_created(context.world, entity),
        ));
        press_play(game, context.world);
    });
    harness.step(STEP, &[]);
    assert!(harness.game().editor.is_playing());
    harness.game_mut().inner_modal_active = true;
    assert!(!harness.game_mut().request_editor_exit());
    harness.step(STEP, &[]);
    assert!(harness.game().exit_confirmation_up());

    let cancel = find_text_box_center(
        harness.ui_commands(),
        ui::Rect::new(0.0, 0.0, 1600.0, 1000.0),
        "Cancel",
    );
    harness.step(STEP, &[
        InputEvent::MouseMoved(cancel.x, cancel.y),
        InputEvent::MouseButtonPressed(MouseButton::Left),
    ]);
    harness.step(STEP, &[InputEvent::MouseButtonReleased(MouseButton::Left)]);
    assert!(
        !harness.game().exit_confirmation_up(),
        "Cancel button must dismiss exit dialog even when inner modal is active"
    );
}

#[derive(Default)]
struct ModalInputProbeGame {
    modal_open: bool,
    focus_inner_text: bool,
    inner_text: String,
    inner_clicks: usize,
}

impl engine_core::Game for ModalInputProbeGame {
    fn on_key_pressed(&mut self, key: KeyCode, ctx: &mut engine_core::contexts::GameContext) {
        if key == KeyCode::KeyM {
            self.modal_open = true;
            ctx.ui.focus_text_input("inner_modal_field", &self.inner_text);
        }
    }

    fn update(&mut self, ctx: &mut engine_core::contexts::GameContext) {
        if self.modal_open {
            ctx.request_modal_input_capture();
            if self.focus_inner_text {
                self.focus_inner_text = false;
                ctx.ui.focus_text_input("inner_modal_field", &self.inner_text);
            }
            if let Some(committed) = ctx.ui.text_input(
                "inner_modal_field",
                &self.inner_text,
                ui::Rect::new(20.0, 20.0, 200.0, 28.0),
            ) {
                self.inner_text = committed;
            }
            let _ = ctx.ui.text_input("inner_modal_second", "", ui::Rect::new(20.0, 56.0, 200.0, 28.0));
            if ctx.input.mouse().is_button_just_pressed(MouseButton::Left) {
                self.inner_clicks += 1;
            }
        }
    }
}

#[test]
fn test_inner_modal_isolates_editor_fields_popups_and_narrow_overlays_while_keeping_inner_focus() {
    let mut harness = GameHarness::new(
        EditorGame::new(ModalInputProbeGame::default()),
        GameConfig { width: 1600, height: 1000, ..Default::default() },
    );
    harness.step(STEP, &[]);
    harness.context(|game, context| {
        game.editor.dock_area.show_panel(PanelId::SETTINGS);
        press_play(game, context.world);
    });
    harness.step(STEP, &[]);

    // Focus External Tools "Program" field and open a context menu over the scene view.
    let program_field = editor::FieldId::new(920, 0, 1);
    let scene_center = harness.game().editor.scene_view_bounds().expect("scene view").center();
    harness.context(|game, context| {
        context.ui.focus_text_input(program_field, "custom_tool");
        game.editor.context_menu.open_for_tab(scene_center, PanelId::HIERARCHY, &game.editor.dock_area);
    });
    assert!(harness.game().editor.context_menu.is_open());

    // Open the inner modal: editor field focus drops and transient popup closes.
    harness.game_mut().inner.modal_open = true;
    harness.step(STEP, &[]);
    assert!(!harness.game().editor.context_menu.is_open());
    assert!(!harness.context(|_, context| context.ui.wants_keyboard()));

    // Typing + Enter while the modal is up never commits into External Tools.
    harness.step(STEP, &[InputEvent::KeyPressed(KeyCode::KeyX), InputEvent::KeyPressed(KeyCode::Enter)]);
    harness.step(STEP, &[InputEvent::KeyReleased(KeyCode::KeyX), InputEvent::KeyReleased(KeyCode::Enter)]);
    assert!(harness.game().editor.external_tools.programs.is_empty());

    // Inner modal's own text inputs keep focus and wrap Tab strictly inside the modal.
    harness.game_mut().inner.focus_inner_text = true;
    harness.step(STEP, &[]);
    harness.step(STEP, &[InputEvent::KeyPressed(KeyCode::KeyZ)]);
    harness.step(STEP, &[InputEvent::KeyPressed(KeyCode::Tab)]);
    harness.step(STEP, &[InputEvent::KeyReleased(KeyCode::Tab)]);
    assert_eq!(harness.game().inner.inner_text, "z");
    assert_eq!(
        harness.context(|_, ctx| ctx.ui.focused_widget()),
        Some(ui::WidgetId::from("inner_modal_second"))
    );
    harness.step(STEP, &[InputEvent::KeyPressed(KeyCode::Tab)]);
    harness.step(STEP, &[InputEvent::KeyReleased(KeyCode::Tab)]);
    assert_eq!(
        harness.context(|_, ctx| ctx.ui.focused_widget()),
        Some(ui::WidgetId::from("inner_modal_field"))
    );

    // Click inside scene view reaches inner modal.
    let center = harness.game().editor.scene_view_bounds().expect("scene view").center()
        * harness.game().resolved_ui_scale;
    harness.step(STEP, &[InputEvent::MouseMoved(center.x, center.y), InputEvent::MouseButtonPressed(MouseButton::Left)]);
    assert_eq!(harness.game().inner.inner_clicks, 1);

    // Narrow-window Inspector dock overlay is dismissed on modal entry and clicks over it reach the modal.
    harness.game_mut().inner.modal_open = false;
    harness.step(STEP, &[InputEvent::MouseButtonReleased(MouseButton::Left)]);
    harness.set_window_size(Vec2::new(700.0, 600.0));
    harness.step(STEP, &[]);
    harness.game_mut().editor.dock_area.open_narrow_overlay(PanelId::INSPECTOR);
    assert!(harness.game().editor.dock_area.narrow_overlay().is_some());
    harness.game_mut().inner.modal_open = true;
    harness.step(STEP, &[]);
    assert_eq!(harness.game().editor.dock_area.narrow_overlay(), None);
    harness.step(STEP, &[InputEvent::MouseMoved(620.0, 200.0), InputEvent::MouseButtonPressed(MouseButton::Left)]);
    assert_eq!(harness.game().inner.inner_clicks, 2, "click over former narrow dock overlay reaches modal");
}

#[test]
fn test_modal_focus_acquired_in_on_key_pressed_survives_modal_entry() {
    let mut harness = GameHarness::new(
        EditorGame::new(ModalInputProbeGame::default()),
        GameConfig { width: 1600, height: 1000, ..Default::default() },
    );
    harness.step(STEP, &[]);
    harness.context(|game, context| press_play(game, context.world));
    harness.step(STEP, &[]);

    // Press M so the inner game opens its modal and focuses its field from on_key_pressed.
    harness.context(|game, ctx| engine_core::Game::on_key_pressed(game, KeyCode::KeyM, ctx));
    harness.step(STEP, &[]);
    assert_eq!(
        harness.context(|_, ctx| ctx.ui.focused_widget()),
        Some(ui::WidgetId::from("inner_modal_field")),
        "inner focus acquired in on_key_pressed must survive entering inner_modal_active"
    );
}
