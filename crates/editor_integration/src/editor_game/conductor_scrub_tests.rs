//! Integration tests for Conductor edit commits, scene isolation, and scrub retention.

use editor::conductor::{
    drop_action, ConductorAction, ConductorFocus, ConductorKeyAction, SidebarSection,
};
use editor::{DragPayload, PanelId};
use engine_core::{test_support::GameHarness, GameConfig};
use glam::Vec2;
use input::{prelude::MouseButton, InputEvent};
use winit::keyboard::KeyCode;

use super::test_support::{api_line, assert_ok, editor_game, melody_song, position, spawn_at, DummyGame};
use super::EditorGame;

const STEP: f32 = 1.0 / 60.0;

fn gain_value(game: &EditorGame<DummyGame>) -> f64 {
    let instrument = &game.song.as_ref().expect("song open").file().instruments[0];
    serde_json::to_value(instrument).expect("instrument serializes")["source"]["Sample"]["gain"]
        .as_f64()
        .expect("sample gain present")
}

fn conductor_gain_box_center(harness: &GameHarness<EditorGame<DummyGame>>) -> Option<Vec2> {
    let scale = harness.game().resolved_ui_scale;
    let content = harness
        .game()
        .editor
        .dock_area
        .get_panel(PanelId::CONDUCTOR)?
        .content_bounds();
    let sidebar = editor::conductor::layout::compute(content).sidebar;
    let sidebar_physical = ui::Rect::new(
        sidebar.x * scale,
        sidebar.y * scale,
        sidebar.width * scale,
        sidebar.height * scale,
    );
    let gain_pos = harness.ui_commands().iter().find_map(|command| match command {
        ui::DrawCommand::Text { data, .. }
            if data.text == "Gain" && sidebar_physical.contains(data.position) =>
        {
            Some(data.position)
        }
        ui::DrawCommand::TextPlaceholder { text, position, .. }
            if text == "Gain" && sidebar_physical.contains(*position) =>
        {
            Some(*position)
        }
        _ => None,
    })?;
    let row_band = ui::Rect::new(
        sidebar_physical.x,
        gain_pos.y - 24.0 * scale,
        sidebar_physical.width,
        36.0 * scale,
    );
    let value_pos = harness.ui_commands().iter().find_map(|command| match command {
        ui::DrawCommand::Text { data, .. }
            if data.text.contains('.') && row_band.contains(data.position) =>
        {
            Some(data.position)
        }
        ui::DrawCommand::TextPlaceholder { text, position, .. }
            if text.contains('.') && row_band.contains(*position) =>
        {
            Some(*position)
        }
        _ => None,
    })?;
    Some(value_pos + Vec2::new(8.0, -4.0))
}

fn scroll_until_gain_visible(
    harness: &mut GameHarness<EditorGame<DummyGame>>,
    sidebar_center: Vec2,
) -> Vec2 {
    for _ in 0..20 {
        if let Some(center) = conductor_gain_box_center(harness) {
            return center;
        }
        harness.step(
            STEP,
            &[
                InputEvent::MouseMoved(sidebar_center.x, sidebar_center.y),
                InputEvent::MouseWheelScrolled(-1.0),
            ],
        );
    }
    panic!("Gain field did not scroll into view");
}

fn scroll_until_gain_hidden(harness: &mut GameHarness<EditorGame<DummyGame>>) {
    for _ in 0..20 {
        harness.step(STEP, &[InputEvent::MouseWheelScrolled(1.0)]);
        if conductor_gain_box_center(harness).is_none() {
            return;
        }
    }
    panic!("Gain field did not scroll out of view");
}

fn setup_bottom_conductor_with_sample() -> (GameHarness<EditorGame<DummyGame>>, Vec2) {
    let mut harness = GameHarness::new(
        editor_game(),
        GameConfig { width: 1600, height: 1000, ..Default::default() },
    );
    harness.step(STEP, &[]);
    {
        let game = harness.game_mut();
        game.song = Some(melody_song());
        game.follow_song();
        let wav = DragPayload::Sound { path: "sounds/kick.wav".to_string() };
        let add = drop_action(game.song.as_ref(), &wav);
        game.run_conductor_actions(vec![add]);
        game.editor.dock_area.show_panel(PanelId::CONDUCTOR);
    }
    harness.step(STEP, &[]);

    let scale = harness.game().resolved_ui_scale;
    let content = harness
        .game()
        .editor
        .dock_area
        .get_panel(PanelId::CONDUCTOR)
        .expect("conductor open")
        .content_bounds();
    let sidebar_center = editor::conductor::layout::compute(content).sidebar.center() * scale;
    let gain_center = scroll_until_gain_visible(&mut harness, sidebar_center);
    assert!((gain_value(harness.game()) - 1.0).abs() < 0.001);
    (harness, gain_center)
}

#[test]
fn conductor_field_commit_does_not_seal_the_scene_history() {
    let mut harness = GameHarness::new(
        editor_game(),
        GameConfig { width: 1600, height: 1000, ..Default::default() },
    );
    harness.step(STEP, &[]);

    let entity = spawn_at(harness.world_mut(), Vec2::ZERO);
    {
        let game = harness.game_mut();
        game.editor.selection.select(entity);
        game.song = Some(melody_song());
        game.follow_song();
        let wav = DragPayload::Sound { path: "sounds/kick.wav".to_string() };
        let add = drop_action(game.song.as_ref(), &wav);
        game.run_conductor_actions(vec![add]);
        game.editor
            .dock_area
            .move_panel_to_edge(PanelId::CONDUCTOR, editor::DockPosition::Left);
        game.editor.dock_area.show_panel(PanelId::CONDUCTOR);
        game.editor.conductor.sidebar_section = SidebarSection::Instruments;
    }
    harness.step(STEP, &[]);

    harness.context(|editor, context| {
        editor.nudge_selection(context.world, Vec2::new(1.0, 0.0), false);
    });
    assert_eq!(position(harness.world(), entity), Vec2::new(1.0, 0.0));

    let gain_center = conductor_gain_box_center(&harness).expect("Gain field visible");
    harness.step(
        STEP,
        &[
            InputEvent::MouseMoved(gain_center.x, gain_center.y),
            InputEvent::MouseButtonPressed(MouseButton::Left),
        ],
    );
    harness.step(STEP, &[InputEvent::MouseButtonReleased(MouseButton::Left)]);
    harness.step(
        STEP,
        &[InputEvent::KeyPressed(KeyCode::Digit2), InputEvent::KeyReleased(KeyCode::Digit2)],
    );
    harness.step(
        STEP,
        &[InputEvent::KeyPressed(KeyCode::Enter), InputEvent::KeyReleased(KeyCode::Enter)],
    );
    assert!((gain_value(harness.game()) - 2.0).abs() < 0.001);

    harness.context(|editor, context| {
        editor.nudge_selection(context.world, Vec2::new(1.0, 0.0), false);
    });
    assert_eq!(position(harness.world(), entity), Vec2::new(2.0, 0.0));

    harness.context(|editor, context| {
        editor.leave_conductor();
        editor.undo_with_feedback(context.world);
    });
    assert_eq!(
        position(harness.world(), entity),
        Vec2::ZERO,
        "Conductor commit must not seal the scene's open nudge entry"
    );
}

#[test]
fn conductor_scrub_across_scroll_out_and_back_stays_one_song_undo_entry() {
    let (mut harness, gain_center) = setup_bottom_conductor_with_sample();
    let scale = harness.game().resolved_ui_scale;
    let sidebar_center = {
        let content = harness
            .game()
            .editor
            .dock_area
            .get_panel(PanelId::CONDUCTOR)
            .expect("conductor open")
            .content_bounds();
        editor::conductor::layout::compute(content).sidebar.center() * scale
    };

    harness.step(
        STEP,
        &[
            InputEvent::MouseMoved(gain_center.x, gain_center.y),
            InputEvent::MouseButtonPressed(MouseButton::Left),
        ],
    );
    harness.step(
        STEP,
        &[InputEvent::MouseMoved(gain_center.x + 20.0 * scale, gain_center.y)],
    );
    let mid_gain = gain_value(harness.game());
    assert!(mid_gain > 1.5);

    scroll_until_gain_hidden(&mut harness);
    harness.step(STEP, &[]);
    scroll_until_gain_visible(&mut harness, sidebar_center);

    harness.step(
        STEP,
        &[InputEvent::MouseMoved(gain_center.x + 40.0 * scale, gain_center.y)],
    );
    let end_gain = gain_value(harness.game());
    assert!(end_gain > mid_gain);
    harness.step(STEP, &[InputEvent::MouseButtonReleased(MouseButton::Left)]);

    harness.game_mut().run_conductor_key(ConductorKeyAction::Undo);
    assert!(
        (gain_value(harness.game()) - 1.0).abs() < 0.001,
        "scrub across scroll-out/in must undo as one entry back to 1.0, got {}",
        gain_value(harness.game())
    );
}

#[test]
fn replacing_the_song_while_an_active_scrub_is_scrolled_out_does_not_edit_the_new_song() {
    let folder = tempfile::tempdir().expect("asset folder");
    super::test_support::stock_sound_font(folder.path());
    common::vfs::write(&folder.path().join("sounds/kick.wav"), b"RIFF").expect("wav stub written");
    let mut song_b = melody_song();
    let wav = DragPayload::Sound { path: "sounds/kick.wav".to_string() };
    let ConductorAction::Edit(editor::SongEdit::AddInstrument { mut instrument }) =
        drop_action(Some(&song_b), &wav)
    else {
        panic!("sample drop creates AddInstrument");
    };
    instrument.provenance = Some(super::test_support::fixture_provenance());
    song_b
        .apply(editor::SongEdit::AddInstrument { instrument }, editor::Gesture::Discrete)
        .expect("instrument added");
    let song_b_path = folder.path().join("music/second.mid");
    song_b
        .save_with(&song_b_path, folder.path(), editor::song::SaveIntent::default())
        .expect("song B saved");

    let mut harness = GameHarness::new(
        editor_game(),
        GameConfig { width: 1600, height: 1000, ..Default::default() },
    );
    harness.step(STEP, &[]);
    {
        let game = harness.game_mut();
        game.asset_base = folder.path().to_path_buf();
        game.song = Some(melody_song());
        game.follow_song();
        let add = drop_action(game.song.as_ref(), &wav);
        game.run_conductor_actions(vec![add]);
        game.editor.dock_area.show_panel(PanelId::CONDUCTOR);
    }
    harness.step(STEP, &[]);
    let scale = harness.game().resolved_ui_scale;
    let sidebar_center = {
        let content = harness
            .game()
            .editor
            .dock_area
            .get_panel(PanelId::CONDUCTOR)
            .expect("conductor open")
            .content_bounds();
        editor::conductor::layout::compute(content).sidebar.center() * scale
    };
    let gain_center = scroll_until_gain_visible(&mut harness, sidebar_center);

    // Start scrubbing song A's Gain, then scroll Gain out of view while Left stays held.
    harness.step(
        STEP,
        &[
            InputEvent::MouseMoved(gain_center.x, gain_center.y),
            InputEvent::MouseButtonPressed(MouseButton::Left),
        ],
    );
    harness.step(
        STEP,
        &[InputEvent::MouseMoved(gain_center.x + 20.0 * scale, gain_center.y)],
    );
    assert!(gain_value(harness.game()) > 1.5);
    scroll_until_gain_hidden(&mut harness);

    // Replace song A with song B via command API while Left remains held.
    harness.context(|editor, context| {
        assert_ok(&api_line(editor, context.world, "song open music/second.mid discard"));
    });
    harness.step(STEP, &[]);
    assert!((gain_value(harness.game()) - 1.0).abs() < 0.001);

    // Scroll song B's Gain into view while still holding Left and moving the pointer.
    let sidebar_center = {
        let content = harness
            .game()
            .editor
            .dock_area
            .get_panel(PanelId::CONDUCTOR)
            .expect("conductor open")
            .content_bounds();
        editor::conductor::layout::compute(content).sidebar.center() * scale
    };
    scroll_until_gain_visible(&mut harness, sidebar_center);
    harness.step(
        STEP,
        &[InputEvent::MouseMoved(gain_center.x + 35.0 * scale, gain_center.y)],
    );
    assert!(
        (gain_value(harness.game()) - 1.0).abs() < 0.001,
        "retained scrub from song A must never modify replaced song B, got {}",
        gain_value(harness.game())
    );
}

#[test]
fn escape_while_a_scrubbed_conductor_row_is_scrolled_out_restores_gain_and_blocks_resume() {
    let (mut harness, gain_center) = setup_bottom_conductor_with_sample();
    let scale = harness.game().resolved_ui_scale;
    let sidebar_center = {
        let content = harness
            .game()
            .editor
            .dock_area
            .get_panel(PanelId::CONDUCTOR)
            .expect("conductor open")
            .content_bounds();
        editor::conductor::layout::compute(content).sidebar.center() * scale
    };

    harness.step(
        STEP,
        &[
            InputEvent::MouseMoved(gain_center.x, gain_center.y),
            InputEvent::MouseButtonPressed(MouseButton::Left),
        ],
    );
    harness.step(
        STEP,
        &[InputEvent::MouseMoved(gain_center.x + 20.0 * scale, gain_center.y)],
    );
    assert!(gain_value(harness.game()) > 1.5);
    assert_eq!(harness.game().editor.conductor.focus, ConductorFocus::Sidebar);

    scroll_until_gain_hidden(&mut harness);
    harness.step(
        STEP,
        &[InputEvent::KeyPressed(KeyCode::Escape), InputEvent::KeyReleased(KeyCode::Escape)],
    );
    assert!(
        (gain_value(harness.game()) - 1.0).abs() < 0.001,
        "Escape on scrolled-out row must restore gain to 1.0, got {}",
        gain_value(harness.game())
    );
    assert_eq!(harness.game().editor.conductor.field_gesture, None);

    // Scrolling Gain back into view while still holding Left must not resume scrubbing.
    scroll_until_gain_visible(&mut harness, sidebar_center);
    harness.step(
        STEP,
        &[InputEvent::MouseMoved(gain_center.x + 40.0 * scale, gain_center.y)],
    );
    assert!(
        (gain_value(harness.game()) - 1.0).abs() < 0.001,
        "scrolled-out Escape must prevent scrub resume on scroll-back, got {}",
        gain_value(harness.game())
    );

    harness.game_mut().run_conductor_key(ConductorKeyAction::Undo);
    assert!((gain_value(harness.game()) - 1.0).abs() < 0.001);
}
