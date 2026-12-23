//! The unsaved-changes confirm flow for actions that would lose a document's
//! edits: New Scene / Open Scene on a dirty world, and New / Open / Close Song
//! and Play on a dirty song, raise a real modal instead of a
//! status-bar warning.
//!
//! State machine: [`request_document_action`] either proceeds immediately
//! (the document the action names is clean), refuses (a play session — the
//! standing refusal), or parks the action in `scene_confirm.pending_action`;
//! the dialog renders EARLY in the frame (the drag-ghost pattern — its
//! full-window blocking rect must land before the widgets it protects) and
//! routes the choice. Exit can prompt for both documents, in scene-then-song order.
//!
//! [`request_document_action`]: EditorGame::request_document_action

use std::path::PathBuf;

use editor::song::SaveIntent;
use editor::{ConfirmChoice, ConfirmDialog};
use engine_core::contexts::GameContext;
use engine_core::Game;

use super::EditorGame;

/// An action awaiting the user's choice about the edits it would lose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum PendingSceneAction {
    DeleteAsset(crate::panel_renderer::asset_browser::remove::DeletePlan),
    RenameAsset(crate::panel_renderer::asset_browser::rename::RenameRequest, Vec<String>),
    SaveAndRenameAsset(crate::panel_renderer::asset_browser::rename::RenameRequest, Vec<String>),
    NewScene,
    OpenScene(PathBuf),
    OpenSong(PathBuf),
    CloseSong,
    Exit(Document),
    /// Play over a dirty song: the game must not start against a song it lacks.
    StartPlay,
    /// A save waiting for Overwrite or Cancel: onto another song's file, or over the song's
    /// own sidecar changed on disk since it was read.
    OverwriteSong(PathBuf, OverwriteCause),
    /// The open scene changed on disk under unsaved edits: Reload or Keep mine.
    ReloadFromDisk(PathBuf),
    /// The open song's sidecar changed on disk under unsaved edits, the song named by its
    /// `.mid`: Reload or Keep mine.
    ReloadSongMap(PathBuf),
}

/// Why a save asks before it overwrites.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OverwriteCause {
    /// A Save As onto another song's files.
    AnotherSong,
    /// The song's own sidecar changed on disk since the song read it.
    MapChanged,
    /// Exit's Save needs to overwrite the changed sidecar before it can close.
    MapChangedOnExit,
}

/// The document whose edits an action would lose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Document {
    Scene,
    Song,
}

impl PendingSceneAction {
    /// The "…before X?" phrase for the dialog message.
    fn phrase(&self) -> &'static str {
        match self {
            PendingSceneAction::DeleteAsset(_) => "deleting the asset",
            PendingSceneAction::RenameAsset(..) | PendingSceneAction::SaveAndRenameAsset(..) => "renaming the asset",
            PendingSceneAction::NewScene => "creating a new scene",
            PendingSceneAction::OpenScene(_) => "opening another scene",
            PendingSceneAction::OpenSong(_) => "opening another song",
            PendingSceneAction::CloseSong => "closing it",
            PendingSceneAction::Exit(_) | PendingSceneAction::OverwriteSong(_, OverwriteCause::MapChangedOnExit) => "exiting the editor",
            PendingSceneAction::StartPlay => "Play",
            PendingSceneAction::OverwriteSong(_, OverwriteCause::AnotherSong) => "replacing another song",
            PendingSceneAction::OverwriteSong(_, OverwriteCause::MapChanged) => "replacing the map on disk",
            PendingSceneAction::ReloadFromDisk(_) => "reloading it from disk",
            PendingSceneAction::ReloadSongMap(_) => "reloading its map from disk",
        }
    }

    pub(super) fn document(&self) -> Document {
        match self {
            PendingSceneAction::Exit(document) => *document,
            PendingSceneAction::DeleteAsset(_) | PendingSceneAction::RenameAsset(..)
            | PendingSceneAction::SaveAndRenameAsset(..) => Document::Scene,
            PendingSceneAction::NewScene
            | PendingSceneAction::OpenScene(_)
            | PendingSceneAction::ReloadFromDisk(_) => Document::Scene,
            PendingSceneAction::OpenSong(_)
            | PendingSceneAction::CloseSong
            | PendingSceneAction::StartPlay
            | PendingSceneAction::OverwriteSong(..)
            | PendingSceneAction::ReloadSongMap(_) => Document::Song,
        }
    }
}

/// The unsaved-changes dialog's state machine; a `Some` action blocks the frame's input.
#[derive(Default)]
pub(super) struct SceneConfirm {
    /// A scene-replacing action (New/Open) awaiting the unsaved-changes
    /// confirm dialog. While set, a modal blocks the frame's input.
    pub pending_action: Option<PendingSceneAction>,
    /// Enter pressed while the dialog is up — consumed by the next dialog
    /// render as the primary (Save) action.
    pub pending_choice: Option<editor::ConfirmChoice>,
    /// The running exit flow began with the game's own `request_exit`, so the game has already
    /// agreed: asking its close policy again would reopen a prompt the player just answered.
    inner_agreed_to_exit: bool,
}

impl<G: Game> EditorGame<G> {
    pub(super) fn exit_from_menu(&mut self, ctx: &mut GameContext) {
        if cfg!(target_arch = "wasm32") || self.on_close_requested() {
            ctx.request_exit();
        }
    }

    pub(super) fn exit_confirmation_up(&self) -> bool {
        matches!(
            self.scene_confirm.pending_action,
            Some(PendingSceneAction::Exit(_) | PendingSceneAction::OverwriteSong(_, OverwriteCause::MapChangedOnExit))
        )
    }

    /// Start the native exit flow. A close request while a modal owns the
    /// editor leaves that modal in charge, including repeated OS requests.
    pub(super) fn request_editor_exit(&mut self) -> bool {
        if self.dialog_up() {
            return false;
        }
        self.scene_confirm.inner_agreed_to_exit = false;
        self.cancel_armed_play();
        self.confirm_exit_for(&[Document::Scene, Document::Song])
    }

    fn confirm_exit_for(&mut self, documents: &[Document]) -> bool {
        let Some(document) = documents.iter().copied().find(|&document| self.is_document_dirty(document)) else {
            return true;
        };
        self.scene_confirm.pending_choice = None;
        self.scene_confirm.pending_action = Some(PendingSceneAction::Exit(document));
        false
    }

    /// Run one of the game's callbacks, holding an exit it requests until the editor's unsaved
    /// documents are settled. An exit already pending from the editor itself is kept.
    pub(super) fn call_inner(
        &mut self,
        ctx: &mut GameContext,
        callback: impl FnOnce(&mut G, &mut GameContext),
    ) {
        let exit_already_pending = ctx.take_exit_request();
        callback(&mut self.inner, ctx);
        let inner_requested = ctx.take_exit_request();
        if exit_already_pending || (inner_requested && self.inner_exit_may_proceed()) {
            ctx.request_exit();
        }
    }

    fn inner_exit_may_proceed(&mut self) -> bool {
        if cfg!(target_arch = "wasm32") {
            return true;
        }
        if self.dialog_up() {
            return false;
        }
        let documents_are_settled = self.request_editor_exit();
        self.scene_confirm.inner_agreed_to_exit = true;
        documents_are_settled
    }

    fn finish_editor_exit(&mut self, ctx: &mut GameContext) {
        if self.scene_confirm.inner_agreed_to_exit || self.inner.on_close_requested() {
            ctx.request_exit();
        }
    }

    /// Gate an action behind the dirty check of the document it names: `true`
    /// means proceed NOW (that document is clean). A dirty one parks the action
    /// for the confirm dialog; a play session refuses outright (unchanged —
    /// the dialog is Editing-only, so it never needs to hide Save). Play itself
    /// is only requested while Editing.
    pub(super) fn request_document_action(&mut self, action: PendingSceneAction) -> bool {
        let refusal = match action.document() {
            Document::Scene => self.scene_replace_refusal(),
            Document::Song => self.song_change_refusal(),
        };
        if let Some(msg) = refusal.filter(|_| action != PendingSceneAction::StartPlay) {
            self.editor.status_bar.show_error(msg.to_string());
            return false;
        }
        if self.is_document_dirty(action.document()) {
            self.scene_confirm.pending_action = Some(action);
            return false;
        }
        true
    }

    fn is_document_dirty(&self, document: Document) -> bool {
        match document {
            Document::Scene => self.is_scene_dirty(),
            Document::Song => self.song.as_ref().is_some_and(editor::SongDocument::is_dirty),
        }
    }

    /// Render the pending confirm dialog and route its outcome. Called
    /// right after the drag ghost (frame step 2c): the modal's full-window
    /// blocking rect makes every later widget this frame inert.
    pub(super) fn render_scene_confirm_dialog(&mut self, ctx: &mut GameContext) {
        let Some(mut action) = self.scene_confirm.pending_action.clone() else {
            return;
        };
        let texture_path_fn = |handle: u32| -> String { super::scene_io::texture_ref_for_save(handle, ctx.assets.texture_path(handle)) };
        if let PendingSceneAction::DeleteAsset(plan) = &action {
            if !plan.live_scanned {
                let live = self.unsaved_document_texts(ctx.world, &texture_path_fn);
                let Some(rescanned) = self.scan_delete_plan_live(plan.clone(), &live) else {
                    self.scene_confirm.pending_action = None;
                    return;
                };
                action = PendingSceneAction::DeleteAsset(rescanned);
                self.scene_confirm.pending_action = Some(action.clone());
            }
        }
        // A modal is keyboard-modal: whatever text field held focus loses
        // it, so it neither swallows the dialog's keys nor keeps receiving
        // typed characters underneath.
        ctx.ui.clear_text_focus();
        let dialog = match (&action, action.document()) {
            (PendingSceneAction::DeleteAsset(plan), _) => ConfirmDialog::delete_asset(&plan.label(), &plan.files, &plan.references),
            (PendingSceneAction::RenameAsset(_, names), _) => ConfirmDialog::rename_despite_references(names.len(), &names[..names.len().min(3)]),
            (PendingSceneAction::SaveAndRenameAsset(request, family), _) => ConfirmDialog::save_and_rename(&self.affected_document_label(&request.tile, family)),
            (PendingSceneAction::StartPlay, _) => ConfirmDialog::play_with_unsaved_song(self.song_saved_exists()),
            (PendingSceneAction::OverwriteSong(path, OverwriteCause::AnotherSong), _) => {
                ConfirmDialog::overwrite_song(path)
            }
            (PendingSceneAction::OverwriteSong(path, OverwriteCause::MapChanged | OverwriteCause::MapChangedOnExit), _) => {
                ConfirmDialog::map_changed_on_disk(&editor::external_tools::midi_sidecar_path(path))
            }
            (PendingSceneAction::ReloadFromDisk(path), _) => ConfirmDialog::scene_changed_on_disk(path),
            (PendingSceneAction::ReloadSongMap(path), _) => song_map_changed_on_disk(path),
            (_, Document::Song) => ConfirmDialog::unsaved_song(action.phrase()),
            (_, Document::Scene) => ConfirmDialog::unsaved_changes(action.phrase()),
        };
        // Enter pressed since last frame = the primary action;
        // mouse clicks come from the rendered buttons.
        let key_choice = self.scene_confirm.pending_choice.take();
        let choice = dialog.render(ctx.ui, self.points_window_size(ctx.window_size), &self.editor.theme).or(key_choice);
        if matches!(&action, PendingSceneAction::DeleteAsset(_) | PendingSceneAction::RenameAsset(..) | PendingSceneAction::SaveAndRenameAsset(..)) {
            if let Some(choice) = choice {
                self.scene_confirm.pending_action = None;
                if choice == ConfirmChoice::Confirm {
                    match action {
                        PendingSceneAction::DeleteAsset(plan) => {
                            let live = self.unsaved_document_texts(ctx.world, &texture_path_fn);
                            self.perform_asset_delete(plan, &live)
                        }
                        PendingSceneAction::RenameAsset(request, _) => self.request_asset_rename(request, true, Vec::new()),
                        PendingSceneAction::SaveAndRenameAsset(request, _) => {
                            self.save_before_asset_rename(request, ctx.world, ctx.assets, &texture_path_fn)
                        }
                        _ => log::error!("A document confirm was routed as an asset operation"),
                    }
                } else {
                    self.editor.asset_creation = None;
                    self.editor.status_bar.show_message("Cancelled");
                }
            }
            return;
        }
        if matches!(action, PendingSceneAction::Exit(_))
            && choice == Some(ConfirmChoice::Confirm)
            && self.editor.in_play_session()
        {
            // The user needs access to Stop, which restores the authored world
            // and lets them settle any paused edits before attempting the save.
            self.scene_confirm.pending_action = None;
            self.editor.status_bar.show_error("Stop Play before saving and exiting");
            return;
        }
        if action.document() == Document::Song {
            if choice.is_some_and(|choice| self.resolve_song_choice(action, choice)) {
                self.finish_editor_exit(ctx);
            }
            return;
        }
        if let (PendingSceneAction::ReloadFromDisk(path), Some(choice)) = (&action, choice) {
            self.resolve_scene_reload_choice(ctx.world, ctx.assets, path, choice);
            return;
        }
        match choice {
            Some(ConfirmChoice::Confirm) => {
                // Save, then proceed — but a FAILED save keeps the dialog
                // open: closing it would silently drop the user's decision
                // while their work is still unsaved.
                match self.save_scene(ctx.world, ctx.assets) {
                    Ok(()) => {
                        self.scene_confirm.pending_action = None;
                        self.perform_scene_action(ctx, action);
                    }
                    Err(e) => {
                        self.editor.status_bar.show_error(format!("Save failed: {e}"));
                        log::error!("Scene save before {} failed: {e}", action.phrase());
                    }
                }
            }
            Some(ConfirmChoice::Alt) => {
                self.scene_confirm.pending_action = None;
                self.perform_scene_action(ctx, action);
            }
            Some(ConfirmChoice::Cancel) => {
                self.scene_confirm.pending_action = None;
                self.editor.status_bar.show_message("Cancelled");
            }
            None => {}
        }
    }

    /// Route the choice made on a song's prompt: Save saves the song (a failed
    /// save keeps the dialog, as the scene's does) and proceeds; Discard — or,
    /// on Play, "Play saved" — proceeds keeping nothing but the saved file;
    /// Cancel leaves everything as it was. The overwrite prompt's Overwrite is
    /// the save it parked, completed in one click past the check that parked
    /// it. Returns whether the editor is ready to exit.
    pub(super) fn resolve_song_choice(
        &mut self,
        action: PendingSceneAction,
        choice: ConfirmChoice,
    ) -> bool {
        if let PendingSceneAction::ReloadSongMap(path) = &action {
            self.resolve_song_map_reload_choice(path, choice);
            return false;
        }
        if let (PendingSceneAction::OverwriteSong(path, cause), ConfirmChoice::Confirm) = (&action, choice) {
            match self.save_song_to(path.clone(), SaveIntent::OVERWRITE) {
                Ok(Some(_)) => {
                    self.scene_confirm.pending_action = None;
                    return *cause == OverwriteCause::MapChangedOnExit;
                }
                Ok(None) => {},
                Err(error) => self.editor.status_bar.show_error(format!("Song save failed: {error}")),
            }
            return false;
        }
        let exiting = action == PendingSceneAction::Exit(Document::Song);
        match choice {
            ConfirmChoice::Confirm => match self.save_song(None) {
                Ok(Some(_)) => {
                    self.scene_confirm.pending_action = None;
                    if exiting {
                        return true;
                    }
                    self.perform_song_action(action);
                }
                // The save parked the sidecar's Overwrite / Cancel prompt in its place:
                // nothing was written, so the action it was to clear the way for waits.
                Ok(None) if exiting => {
                    if let Some(PendingSceneAction::OverwriteSong(_, cause)) = &mut self.scene_confirm.pending_action {
                        *cause = OverwriteCause::MapChangedOnExit;
                    }
                }
                Ok(None) => self.editor.status_bar.show_notice(format!("The map changed on disk; answer the prompt, then {} again", action.phrase())),
                Err(error) => {
                    self.editor.status_bar.show_error(format!("Song save failed: {error}"));
                    log::error!("Song save before {} failed: {error}", action.phrase());
                    if self.song_lacks_provenance() {
                        // The way out is two fields the dialog would cover.
                        self.scene_confirm.pending_action = None;
                        self.reveal_missing_song_provenance();
                    }
                }
            },
            ConfirmChoice::Alt => {
                // The overwrite prompt and a never-saved song's Play prompt draw no
                // alternative; this guards a choice arriving some other way.
                let no_such_arm = matches!(action, PendingSceneAction::OverwriteSong(..))
                    || (action == PendingSceneAction::StartPlay && !self.song_saved_exists());
                if no_such_arm {
                    return false;
                }
                self.scene_confirm.pending_action = None;
                if exiting {
                    return true;
                }
                self.perform_song_action(action);
            }
            ConfirmChoice::Cancel => {
                self.scene_confirm.pending_action = None;
                self.editor.status_bar.show_message("Cancelled");
            }
        }
        false
    }

    /// Route the choice on the changed-on-disk prompt: Reload replaces the edited scene with
    /// the file; Keep mine — Escape and Enter included — closes the prompt and leaves the scene, its
    /// edits and the watch as they are.
    pub(super) fn resolve_scene_reload_choice(
        &mut self,
        world: &mut ecs::World,
        assets: &mut engine_core::assets::AssetManager,
        path: &std::path::Path,
        choice: ConfirmChoice,
    ) {
        self.scene_confirm.pending_action = None;
        match choice {
            ConfirmChoice::Confirm => self.reload_scene_from_disk(world, assets, path),
            ConfirmChoice::Alt | ConfirmChoice::Cancel => {
                self.editor.status_bar.show_message("Kept your edits; the scene on disk differs");
            }
        }
    }

    /// Route the choice on the song map's changed-on-disk prompt as the scene's is routed:
    /// Reload reads the sidecar anew, dropping the map's unsaved edits and keeping the
    /// score's; Keep mine — Escape and Enter included — leaves the song as it is.
    pub(super) fn resolve_song_map_reload_choice(&mut self, midi: &std::path::Path, choice: ConfirmChoice) {
        self.scene_confirm.pending_action = None;
        match choice {
            ConfirmChoice::Confirm => self.reload_song_map(midi),
            ConfirmChoice::Alt | ConfirmChoice::Cancel => {
                self.editor.status_bar.show_message("Kept your edits; the song's map on disk differs");
            }
        }
    }

    /// Execute a (now confirmed) song action, or Play.
    pub(super) fn perform_song_action(&mut self, action: PendingSceneAction) {
        match action {
            PendingSceneAction::OpenSong(path) => {
                // The open song's own file reads both files anew: the reload of a score or a
                // map another program rewrote.
                let result = self.open_song(&path).map(drop);
                self.report_song_failure("Song open", result);
            }
            PendingSceneAction::CloseSong => self.close_song(),
            PendingSceneAction::StartPlay => self.begin_play(),
            PendingSceneAction::OverwriteSong(path, _) => {
                let result = self.save_song_to(path, SaveIntent::OVERWRITE).map(drop);
                self.report_song_failure("Song save", result);
            }
            PendingSceneAction::ReloadSongMap(path) => self.reload_song_map(&path),
            PendingSceneAction::NewScene | PendingSceneAction::OpenScene(_) | PendingSceneAction::ReloadFromDisk(_)
            | PendingSceneAction::Exit(_)
            | PendingSceneAction::DeleteAsset(_) | PendingSceneAction::RenameAsset(..) | PendingSceneAction::SaveAndRenameAsset(..) => {
                log::error!("{action:?} is a scene action, routed by the scene's Save branch");
            }
        }
    }

    /// Execute a (now confirmed) scene-replacing action.
    pub(super) fn perform_scene_action(&mut self, ctx: &mut GameContext, action: PendingSceneAction) {
        match action {
            PendingSceneAction::Exit(Document::Scene) => {
                if self.confirm_exit_for(&[Document::Song]) {
                    self.finish_editor_exit(ctx);
                }
            }
            PendingSceneAction::NewScene => self.new_scene(ctx.world),
            PendingSceneAction::OpenScene(path) => {
                self.load_scene_with_feedback(ctx.world, ctx.assets, &path);
            }
            PendingSceneAction::ReloadFromDisk(path) => self.reload_scene_from_disk(ctx.world, ctx.assets, &path),
            song_action => self.perform_song_action(song_action),
        }
    }

    /// Keyboard policy while the dialog shows: Escape cancels it (ahead of
    /// the normal cancel cascade), Enter activates the primary action
    /// (Save — routed through the next render, which owns the GameContext),
    /// and EVERY other key is swallowed — Ctrl+S or Delete acting under a
    /// modal would mutate state the user is being asked about. Tab cycling
    /// is deliberately out of scope for now (mouse-first).
    /// The changed-on-disk prompts, the scene's and the song map's, are the exception: it appears unasked, so an
    /// Enter meant for something else lands on it, and both keys keep the
    /// edits — Reload, which discards them past undo, is a click.
    /// Returns whether the key was consumed.
    pub(super) fn confirm_dialog_consumes_key(&mut self, key: winit::keyboard::KeyCode) -> bool {
        if self.stop_dialog_consumes_key(key) {
            return true;
        }
        let Some(action) = &self.scene_confirm.pending_action else {
            return false;
        };
        let reload_prompt = matches!(action, PendingSceneAction::ReloadFromDisk(_) | PendingSceneAction::ReloadSongMap(_));
        match key {
            winit::keyboard::KeyCode::Escape | winit::keyboard::KeyCode::Enter | winit::keyboard::KeyCode::NumpadEnter
                if reload_prompt =>
            {
                self.scene_confirm.pending_choice = Some(ConfirmChoice::Cancel);
            }
            winit::keyboard::KeyCode::Escape => {
                self.scene_confirm.pending_action = None;
                self.scene_confirm.pending_choice = None;
                self.editor.asset_creation = None;
                self.editor.status_bar.show_message("Cancelled");
            }
            winit::keyboard::KeyCode::Enter | winit::keyboard::KeyCode::NumpadEnter => {
                self.scene_confirm.pending_choice = Some(ConfirmChoice::Confirm);
            }
            _ => {}
        }
        true
    }
}

/// The prompt when another program rewrote the open song's sidecar while the song had unsaved
/// edits; `midi` names the song.
fn song_map_changed_on_disk(midi: &std::path::Path) -> ConfirmDialog {
    let sidecar = editor::external_tools::midi_sidecar_path(midi);
    let name = sidecar
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| sidecar.display().to_string());
    ConfirmDialog {
        title: "Song map changed on disk".to_string(),
        message: format!("The map changed on disk: {name}. Reload it and discard your edits to the map?"),
        confirm_label: "Reload".to_string(),
        alt_label: None,
        cancel_label: "Keep mine".to_string(),
    }
}
