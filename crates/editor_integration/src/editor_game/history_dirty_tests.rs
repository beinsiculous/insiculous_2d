//! The history-only dirty mirror: the signal the playground's save indicator
//! reads, as opposed to the combined flag the window title renders.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use ecs::World;

use super::hot_reload_tests::Session;
use super::test_support::{api_line, assert_ok, dirty_editor};

fn flag() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}

fn reads(flag: &AtomicBool) -> bool {
    flag.load(Ordering::Relaxed)
}

#[test]
fn test_history_dirty_flag_tracks_command_history_alone_not_the_combined_signal() {
    let mut world = World::new();
    let mut editor = dirty_editor(&mut world);

    let combined = flag();
    let history_only = flag();
    let persist_pending = flag();
    editor.dirty_flag = Some(combined.clone());
    editor.history_dirty_flag = Some(history_only.clone());
    editor.persist_pending = Some(persist_pending.clone());

    editor.sync_dirty_mirror();
    assert!(reads(&combined), "a recorded command reads dirty on the combined flag");
    assert!(reads(&history_only), "and on the history-only flag");

    // The save marks the history clean and issues its put; the put is still in
    // flight when that frame's mirror runs, so the combined flag reports it.
    persist_pending.store(true, Ordering::Relaxed);
    editor.command_history.mark_saved();
    editor.sync_dirty_mirror();
    assert!(reads(&combined), "the in-flight put keeps the combined flag dirty");
    assert!(!reads(&history_only), "but the history itself is saved");

    // The put finishes on its own future, between frames — nothing re-runs the
    // mirror until the next one. This window is where a reader may land.
    persist_pending.store(false, Ordering::Relaxed);
    assert!(reads(&combined), "the combined flag still reports the finished put");
    assert!(!reads(&history_only), "the history-only flag never saw it");

    // The next frame settles both.
    editor.sync_dirty_mirror();
    assert!(!reads(&combined), "the combined flag catches up with the put");
    assert!(!reads(&history_only));
}

#[test]
fn test_history_dirty_flag_carries_the_songs_edits_so_the_playground_sees_them() {
    let mut editor = super::test_support::editor_game();
    let combined = flag();
    let history_only = flag();
    editor.dirty_flag = Some(combined.clone());
    editor.history_dirty_flag = Some(history_only.clone());

    editor.sync_dirty_mirror();
    assert!(!reads(&history_only), "a clean scene with no song");

    editor.song = Some(super::test_support::melody_song());
    editor.sync_dirty_mirror();
    assert!(reads(&history_only), "a never-saved song is unsaved work beside a clean scene");
    assert!(reads(&combined));
    assert!(!editor.editor.is_dirty(), "the scene's own mark stays clean");
    assert!(editor.editor.is_song_dirty(), "the song carries its own");

    editor.song = None;
    editor.sync_dirty_mirror();
    assert!(!reads(&history_only), "a closed song leaves nothing unsaved");
}

#[test]
fn test_an_open_api_batch_holding_an_edit_reads_dirty_and_an_empty_one_does_not() {
    let mut world = World::new();
    let mut editor = super::test_support::editor_game();
    let combined = flag();
    let history_only = flag();
    editor.dirty_flag = Some(combined.clone());
    editor.history_dirty_flag = Some(history_only.clone());

    super::test_support::assert_ok(&super::test_support::api_line(&mut editor, &mut world, "batch begin moves"));
    editor.sync_dirty_mirror();
    assert!(!reads(&history_only), "an empty open batch changed nothing");
    assert!(!reads(&combined));

    super::test_support::assert_ok(&super::test_support::api_line(&mut editor, &mut world, "create empty Marker"));
    assert!(!editor.command_history.is_dirty(), "the batch keeps its edit out of the history until it ends");
    editor.sync_dirty_mirror();
    assert!(reads(&history_only), "the edit is in the world, so the page's unsaved-work check must see it");
    assert!(reads(&combined), "and the title and beforeunload with it");
    assert!(editor.editor.is_dirty());

    super::test_support::assert_ok(&super::test_support::api_line(&mut editor, &mut world, "batch abort"));
    editor.sync_dirty_mirror();
    assert!(!reads(&history_only), "an aborted batch undid its edit");
}

#[test]
fn test_open_api_batch_guards_confirm_hot_reload_and_reference_scan() {
    use crate::panel_renderer::asset_browser::rename::RenameRequest;
    use super::scene_confirm::PendingSceneAction;
    let mut session = Session::new();
    session.save_scene("scenes/level.scene.ron");
    session.watch_now();
    session.write("scripts/mover.rhai", "fn update(me, view, params, cmd, dt) {}");
    assert_ok(&api_line(&mut session.editor, &mut session.world, "batch begin empty"));
    assert!(session.editor.request_document_action(PendingSceneAction::NewScene));
    assert!(session.editor.unsaved_document_texts(&session.world, &engine_core::test_support::test_texture_path).is_empty());
    assert_ok(&api_line(&mut session.editor, &mut session.world, "create empty Marker"));
    let mut script = ecs::script::ScriptRef::new("mover");
    script.source_path = "scripts/mover.rhai".into();
    session.world.add_component(&session.world.entities()[0], ecs::script::Scripts(vec![script])).ok();
    assert!(!session.editor.request_document_action(PendingSceneAction::NewScene));
    assert_eq!(session.editor.scene_confirm.pending_action, Some(PendingSceneAction::NewScene));
    session.editor.scene_confirm.pending_action = None;
    assert!(!session.editor.request_document_action(PendingSceneAction::OpenScene(session.path("scenes/other.scene.ron"))));
    let live = session.editor.unsaved_document_texts(&session.world, &engine_core::test_support::test_texture_path);
    assert!(live.iter().any(|(_, text)| text.as_deref().is_some_and(|ron| ron.contains("scripts/mover.rhai"))));
    session.editor.scene_confirm.pending_action = None;
    session.editor.request_asset_rename(RenameRequest { tile: editor::TileId::file("scripts/mover.rhai"), name: "player".into(), kind: editor::AssetKind::Script }, false, live);
    assert!(matches!(session.editor.scene_confirm.pending_action, Some(PendingSceneAction::RenameAsset(..))));
    session.editor.scene_confirm.pending_action = None;
    session.changed("scenes/level.scene.ron");
    assert_eq!(session.editor.scene_confirm.pending_action, Some(PendingSceneAction::ReloadFromDisk(session.path("scenes/level.scene.ron"))));
}

#[test]
fn test_gui_save_refuses_open_batch_and_abort_stays_consistent() {
    let mut session = Session::new();
    let target = session.path("scenes/batched.scene.ron");
    session.editor.editor.set_scene_path(Some(target.clone()));
    assert_ok(&api_line(&mut session.editor, &mut session.world, "batch begin draft"));
    assert_ok(&api_line(&mut session.editor, &mut session.world, "create empty Marker"));
    let result = session.editor.save_scene(&mut session.world, &session.assets);
    assert!(matches!(result, Err(super::scene_io::SceneIoError::OpenBatch)));
    session.editor.report_save_result(result);
    assert!(session.editor.editor.status_bar.message().is_some_and(|message| message.contains("batch")));
    assert!(!target.exists());
    assert_ok(&api_line(&mut session.editor, &mut session.world, "batch abort"));
    session.editor.sync_dirty_mirror();
    assert!(session.world.entities().is_empty() && !target.exists() && !session.editor.editor.is_dirty());
}
