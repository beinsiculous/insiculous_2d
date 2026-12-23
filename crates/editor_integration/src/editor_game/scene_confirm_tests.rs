//! The unsaved-changes confirm state machine: a clean world proceeds,
//! a dirty world parks the action for the modal, a play session refuses
//! outright, and while the dialog shows it owns the keyboard.

use ecs::World;
use editor::{ConfirmChoice, EditorAction, PlayControlAction, SongDocument};
use engine_core::{test_support::GameHarness, Game, GameConfig};
use winit::keyboard::KeyCode;

use super::scene_confirm::{Document, OverwriteCause, PendingSceneAction};
use super::test_support::{dirty_editor, editor_game, hold_song, signed_song, stock_sound_font, DummyGame};
use super::EditorGame;
use super::test_support::press_play;

#[test]
fn test_scene_replace_proceeds_when_clean_parks_when_dirty_and_refuses_mid_session() {
    // Clean: no dialog, proceed now.
    let mut editor = editor_game();
    assert!(editor.request_document_action(PendingSceneAction::NewScene));
    assert_eq!(editor.scene_confirm.pending_action, None);

    // Dirty: park the action until the user decides.
    let mut world = World::new();
    let mut editor = dirty_editor(&mut world);
    assert!(!editor.request_document_action(PendingSceneAction::NewScene));
    assert_eq!(editor.scene_confirm.pending_action, Some(PendingSceneAction::NewScene));

    // Entering Play drops the pending dialog (defensive — the blocked UI
    // cannot reach Play, but a stale action must never fire after Stop).
    press_play(&mut editor, &mut world);
    assert_eq!(editor.scene_confirm.pending_action, None);

    // Mid-session (Paused too): the play-session refusal wins — no dialog.
    editor.handle_play_action(PlayControlAction::Pause, &mut world);
    assert!(!editor.request_document_action(PendingSceneAction::NewScene));
    assert_eq!(editor.scene_confirm.pending_action, None);
    assert!(
        editor.editor.status_bar.message().is_some_and(|m| m.contains("stop Play")),
        "the refusal reaches the status bar"
    );
}

#[test]
fn test_dialog_swallows_keys_enter_queues_save_and_escape_cancels() {
    let mut world = World::new();
    let mut editor = dirty_editor(&mut world);
    editor.request_document_action(PendingSceneAction::NewScene);

    // Every other editor key is swallowed while the dialog shows — Delete
    // or Ctrl+S acting under a modal would mutate state the user is being
    // asked about.
    assert!(editor.confirm_dialog_consumes_key(KeyCode::Delete));
    assert!(editor.confirm_dialog_consumes_key(KeyCode::KeyS));
    assert_eq!(editor.scene_confirm.pending_action, Some(PendingSceneAction::NewScene));
    assert_eq!(editor.scene_confirm.pending_choice, None, "swallowed keys choose nothing");

    // Enter = the primary (Save) action, queued for the next render, which
    // owns the GameContext.
    assert!(editor.confirm_dialog_consumes_key(KeyCode::Enter));
    assert_eq!(editor.scene_confirm.pending_choice, Some(editor::ConfirmChoice::Confirm));

    // Escape cancels the dialog (ahead of the normal cancel cascade) and
    // drops the queued choice — no ghost Save after a cancel.
    assert!(editor.confirm_dialog_consumes_key(KeyCode::Escape));
    assert_eq!(editor.scene_confirm.pending_action, None);
    assert_eq!(editor.scene_confirm.pending_choice, None);

    // With no dialog, keys pass through untouched.
    assert!(!editor.confirm_dialog_consumes_key(KeyCode::Delete));
}

fn exit_session(folder: &std::path::Path) -> GameHarness<EditorGame<DummyGame>> {
    stock_sound_font(folder);
    GameHarness::new(
        editor_game(),
        GameConfig::new("Editor exit").with_asset_base_path(folder.display().to_string()),
    )
}

fn dirty_scene<G: Game>(harness: &mut GameHarness<EditorGame<G>>) {
    harness.context(|game, context| {
        let entity = context.world.create_entity();
        game.command_history.execute(
            Box::new(editor::commands::CreateEntityCommand::already_created(context.world, entity)),
            context.world,
        );
    });
}

fn choose<G: Game>(harness: &mut GameHarness<EditorGame<G>>, choice: ConfirmChoice) {
    harness.game_mut().scene_confirm.pending_choice = Some(choice);
    harness.steps(1, 1.0 / 60.0);
}

#[test]
fn exit_menu_skips_clean_documents_and_waits_for_the_dirty_song() {
    let folder = tempfile::tempdir().unwrap();
    let mut harness = exit_session(folder.path());
    assert!(harness.game_mut().on_close_requested());
    hold_song(harness.game_mut(), signed_song());

    harness.context(|game, context| game.dispatch_editor_action(EditorAction::Exit, false, context));
    assert_eq!(harness.game().scene_confirm.pending_action, Some(PendingSceneAction::Exit(Document::Song)));
    assert!(!harness.exit_requested());
    choose(&mut harness, ConfirmChoice::Confirm);
    assert!(harness.exit_requested());
    assert!(folder.path().join("music/untitled.mid.ron").is_file());
}

#[test]
fn window_close_prompts_scene_first_and_cancel_keeps_both_documents() {
    let folder = tempfile::tempdir().unwrap();
    let mut harness = exit_session(folder.path());
    dirty_scene(&mut harness);
    hold_song(harness.game_mut(), signed_song());

    assert!(!harness.game_mut().on_close_requested());
    assert_eq!(harness.game().scene_confirm.pending_action, Some(PendingSceneAction::Exit(Document::Scene)));
    choose(&mut harness, ConfirmChoice::Cancel);
    assert_eq!(harness.game().scene_confirm.pending_action, None);
    assert!(!harness.exit_requested());

    assert!(!harness.game_mut().on_close_requested());
    choose(&mut harness, ConfirmChoice::Alt);
    assert_eq!(harness.game().scene_confirm.pending_action, Some(PendingSceneAction::Exit(Document::Song)));
    assert!(!harness.game_mut().on_close_requested(), "repeated window close cannot bypass the song prompt");
    assert_eq!(harness.game().scene_confirm.pending_action, Some(PendingSceneAction::Exit(Document::Song)));
    choose(&mut harness, ConfirmChoice::Cancel);
    assert!(!harness.exit_requested());
    assert!(harness.game().is_scene_dirty());
    assert!(harness.game().song.as_ref().is_some_and(SongDocument::is_dirty));

    assert!(!harness.game_mut().on_close_requested());
    choose(&mut harness, ConfirmChoice::Confirm);
    assert!(folder.path().join("scenes/untitled.scene.ron").is_file());
    assert!(!harness.exit_requested());
    choose(&mut harness, ConfirmChoice::Alt);
    assert!(harness.exit_requested());
    assert!(!folder.path().join("music/untitled.mid").exists());
}

#[test]
fn failed_scene_save_leaves_the_exit_prompt_open() {
    let folder = tempfile::tempdir().unwrap();
    let mut harness = exit_session(folder.path());
    dirty_scene(&mut harness);
    let blocked = folder.path().join("blocked");
    std::fs::write(&blocked, "existing file").unwrap();
    harness.game_mut().editor.set_scene_path(Some(blocked.join("scene.ron")));

    assert!(!harness.game_mut().on_close_requested());
    choose(&mut harness, ConfirmChoice::Confirm);
    assert!(!harness.exit_requested());
    assert!(harness.game().is_scene_dirty());
    assert_eq!(harness.game().scene_confirm.pending_action, Some(PendingSceneAction::Exit(Document::Scene)));
}

#[test]
fn saving_while_playing_preserves_the_game_until_an_explicit_stop() {
    let folder = tempfile::tempdir().unwrap();
    let mut harness = exit_session(folder.path());
    dirty_scene(&mut harness);
    harness.context(|game, context| {
        press_play(game, context.world);
        assert!(game.editor.is_playing());
        let runtime_entity = context.world.create_entity();
        context.world.add_component(&runtime_entity, ecs::Name::new("Runtime only")).unwrap();
    });

    assert!(!harness.game_mut().on_close_requested());
    choose(&mut harness, ConfirmChoice::Confirm);
    assert!(!harness.exit_requested());
    assert!(harness.game().editor.is_playing());
    assert_eq!(harness.game().scene_confirm.pending_action, None);
    assert!(harness.game().editor.status_bar.message().is_some_and(|message| message.contains("Stop Play")));
    assert!(!folder.path().join("scenes/untitled.scene.ron").exists());
    harness.context(|game, context| {
        assert!(game.handle_play_action(PlayControlAction::Stop, context.world));
    });
    assert!(!harness.game_mut().on_close_requested());
    choose(&mut harness, ConfirmChoice::Confirm);
    assert!(harness.exit_requested());
    let scene = std::fs::read_to_string(folder.path().join("scenes/untitled.scene.ron")).unwrap();
    assert!(!scene.contains("Runtime only"));
}

#[derive(Default)]
struct GameWithClosePolicy {
    requests_exit_in_update: bool,
    updates: usize,
    window_close_requests: usize,
}

impl Game for GameWithClosePolicy {
    fn update(&mut self, context: &mut engine_core::contexts::GameContext) {
        self.updates += 1;
        if self.requests_exit_in_update {
            context.request_exit();
        }
    }

    fn on_close_requested(&mut self) -> bool {
        self.window_close_requests += 1;
        false
    }
}

fn game_with_close_policy(folder: &std::path::Path) -> GameHarness<EditorGame<GameWithClosePolicy>> {
    let mut game = EditorGame::new(GameWithClosePolicy::default());
    game.prefs_slot = folder.join("test_editor_prefs.json");
    GameHarness::new(
        game,
        GameConfig::new("Editor exit with game policy").with_asset_base_path(folder.display().to_string()),
    )
}

#[test]
fn an_exit_prompt_holds_the_game_until_cancel_has_returned_to_play() {
    let folder = tempfile::tempdir().unwrap();
    let mut harness = game_with_close_policy(folder.path());
    dirty_scene(&mut harness);
    harness.context(|game, context| press_play(game, context.world));
    harness.game_mut().inner.requests_exit_in_update = true;

    assert!(!harness.game_mut().on_close_requested());
    harness.steps(1, 1.0 / 60.0);
    assert!(!harness.exit_requested());
    assert_eq!(harness.game().inner.updates, 0);
    choose(&mut harness, ConfirmChoice::Cancel);
    assert!(!harness.exit_requested());
    assert!(harness.game().editor.is_playing());
    assert!(harness.game().is_scene_dirty());
    harness.game_mut().inner.requests_exit_in_update = false;
    harness.steps(1, 1.0 / 60.0);
    assert_eq!(harness.game().inner.updates, 1);
}

#[test]
fn a_games_own_exit_request_waits_for_the_editors_unsaved_documents() {
    let folder = tempfile::tempdir().unwrap();
    let mut harness = game_with_close_policy(folder.path());
    dirty_scene(&mut harness);
    harness.context(|game, context| press_play(game, context.world));
    harness.game_mut().inner.requests_exit_in_update = true;

    harness.steps(1, 1.0 / 60.0);
    assert!(!harness.exit_requested());
    assert_eq!(harness.game().scene_confirm.pending_action, Some(PendingSceneAction::Exit(Document::Scene)));
    choose(&mut harness, ConfirmChoice::Alt);
    assert!(harness.exit_requested());
    assert_eq!(harness.game().inner.window_close_requests, 0, "the game already agreed to exit");
}

#[test]
fn a_games_own_exit_request_is_immediate_when_nothing_is_unsaved() {
    let folder = tempfile::tempdir().unwrap();
    let mut harness = game_with_close_policy(folder.path());
    harness.context(|game, context| press_play(game, context.world));
    harness.game_mut().inner.requests_exit_in_update = true;

    harness.steps(1, 1.0 / 60.0);
    assert!(harness.exit_requested());
}

#[test]
fn the_games_close_veto_applies_after_the_editors_documents_are_settled() {
    let folder = tempfile::tempdir().unwrap();
    let mut harness = game_with_close_policy(folder.path());
    assert!(!harness.game_mut().on_close_requested());
    assert_eq!(harness.game().inner.window_close_requests, 1);

    dirty_scene(&mut harness);
    hold_song(harness.game_mut(), signed_song());
    assert!(!harness.game_mut().on_close_requested());
    choose(&mut harness, ConfirmChoice::Alt);
    assert_eq!(harness.game().inner.window_close_requests, 1);
    choose(&mut harness, ConfirmChoice::Alt);
    assert_eq!(harness.game().inner.window_close_requests, 2);
    assert!(!harness.exit_requested());
    assert!(harness.game().is_scene_dirty());
    assert!(harness.game().song.as_ref().is_some_and(SongDocument::is_dirty));
}

#[test]
fn an_exit_song_save_with_a_changed_sidecar_waits_for_overwrite() {
    let folder = tempfile::tempdir().unwrap();
    let mut harness = exit_session(folder.path());
    let song_path = folder.path().join("music/theme.mid");
    let sidecar = editor::external_tools::midi_sidecar_path(&song_path);
    harness.context(|game, _| {
        hold_song(game, signed_song());
        assert!(game.save_song(Some(song_path.clone())).unwrap().is_some());
        game.song.as_mut().unwrap().apply(editor::SongEdit::SetLoop { looping: false }, editor::Gesture::Discrete).unwrap();
    });
    let edited_file = std::fs::read_to_string(&sidecar).unwrap() + "\n// another editor changed the map\n";
    std::fs::write(&sidecar, &edited_file).unwrap();

    assert!(!harness.game_mut().on_close_requested());
    choose(&mut harness, ConfirmChoice::Confirm);
    assert!(!harness.exit_requested());
    assert_eq!(harness.game().scene_confirm.pending_action, Some(PendingSceneAction::OverwriteSong(song_path, OverwriteCause::MapChangedOnExit)));
    choose(&mut harness, ConfirmChoice::Cancel);
    assert!(!harness.exit_requested());
    assert_eq!(std::fs::read_to_string(&sidecar).unwrap(), edited_file);
    assert!(!harness.game_mut().on_close_requested());
    choose(&mut harness, ConfirmChoice::Confirm);
    choose(&mut harness, ConfirmChoice::Confirm);
    assert!(harness.exit_requested());
    assert!(std::fs::read_to_string(sidecar).unwrap().contains("looping: false"));
}
