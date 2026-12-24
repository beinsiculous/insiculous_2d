//! F2's inline rename where the dock does not draw the Hierarchy.

use editor::PanelId;
use engine_core::{test_support::GameHarness, GameConfig};
use glam::Vec2;
use input::InputEvent;
use winit::keyboard::KeyCode;

use super::test_support::{editor_game, spawn_at};

const STEP: f32 = 1.0 / 60.0;
/// Longer than a rename outlives its undrawn field.
const PAST_THE_GRACE: usize = 40;

#[test]
fn test_f2_shows_a_hidden_hierarchy_and_hiding_it_mid_rename_says_the_rename_is_cancelled() {
    let mut harness = GameHarness::new(editor_game(), GameConfig { width: 1280, height: 800, ..Default::default() });
    harness.step(STEP, &[]);
    let entity = spawn_at(harness.world_mut(), Vec2::ZERO);
    harness.game_mut().editor.selection.select(entity);
    harness.game_mut().editor.dock_area.set_panel_visible(PanelId::HIERARCHY, false);
    harness.step(STEP, &[]);

    harness.step(STEP, &[InputEvent::KeyPressed(KeyCode::F2)]);
    harness.step(STEP, &[InputEvent::KeyReleased(KeyCode::F2)]);
    harness.steps(PAST_THE_GRACE, STEP);
    assert!(harness.game().editor.dock_area.is_active(PanelId::HIERARCHY));
    assert_eq!(harness.game().editor.hierarchy.renaming(), Some(entity), "its field is drawn, so the rename stays");

    harness.game_mut().editor.dock_area.set_panel_visible(PanelId::HIERARCHY, false);
    harness.steps(PAST_THE_GRACE, STEP);
    assert_eq!(harness.game().editor.hierarchy.renaming(), None);
    let message = harness.game().editor.status_bar.message().unwrap_or_default();
    assert!(message.starts_with("Rename cancelled"), "{message:?}");
}

#[test]
fn test_escape_ends_a_rename_without_a_word_about_a_hidden_panel() {
    let mut harness = GameHarness::new(editor_game(), GameConfig { width: 1280, height: 800, ..Default::default() });
    harness.step(STEP, &[]);
    let entity = spawn_at(harness.world_mut(), Vec2::ZERO);
    harness.game_mut().editor.selection.select(entity);
    harness.step(STEP, &[InputEvent::KeyPressed(KeyCode::F2)]);
    harness.step(STEP, &[InputEvent::KeyReleased(KeyCode::F2), InputEvent::KeyPressed(KeyCode::Escape)]);
    harness.game_mut().editor.dock_area.set_panel_visible(PanelId::HIERARCHY, false);
    harness.steps(PAST_THE_GRACE, STEP);
    assert_eq!(harness.game().editor.hierarchy.renaming(), None);
    let message = harness.game().editor.status_bar.message().unwrap_or_default();
    assert!(!message.starts_with("Rename cancelled"), "{message:?}");
}
