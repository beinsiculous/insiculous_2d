//! Editor run options and runner entry points.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};

use crate::constants::clamp_editor_window_size;
use engine_core::{Game, GameConfig};

use super::EditorGame;

/// A synchronous host check before a file mutation, followed by its outcome.
pub type FileMutationGuard = fn(&FileMutation) -> Result<(), String>;

/// When the host must settle its buffer, or follow the completed mutation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MutationPhase {
    Prepare,
    Done,
    Failed,
}

/// Files affected by one asset operation, relative to the editor's asset root, including
/// folder contents. Hosts whose project root contains that root translate at their bridge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileMutation {
    /// Prepare may refuse; Done and Failed release the host's save block.
    pub phase: MutationPhase,
    /// Every deleted file, including a selected folder's contents.
    pub removed: Vec<String>,
    /// Each old/new file pair; directories are expanded to their files.
    pub renamed: Vec<(String, String)>,
}

/// Options for [`run_game_with_editor_opts`].
#[derive(Default)]
pub struct EditorRunOptions {
    /// Settle an external script buffer before moving its file and report the outcome.
    pub file_mutation_guard: Option<FileMutationGuard>,
    /// Command-API request channel.
    pub api_rx: Option<Receiver<String>>,
    /// A scene to open through the editor's load path right after init —
    /// how the standalone binary hands over its project's first scene.
    pub initial_scene: Option<PathBuf>,
    /// Command-API response channel (for web bridge FIFO responses).
    pub api_responses: Option<Sender<String>>,
    /// Path or storage slot key for editor preferences.
    pub prefs_slot: Option<PathBuf>,
    /// Dirty flag written by `sync_dirty_mirror`.
    pub dirty_flag: Option<Arc<AtomicBool>>,
    /// History-only dirty flag, written by `sync_dirty_mirror` alongside the
    /// combined one — the persist layer's own fresh state answers the rest.
    pub history_dirty_flag: Option<Arc<AtomicBool>>,
    /// Persistence-pending flag read by `sync_dirty_mirror`.
    pub persist_pending: Option<Arc<AtomicBool>>,
    /// Web error mirror for script errors.
    pub script_errors: Option<Arc<Mutex<Vec<String>>>>,
    /// Mailbox the web bridge files preview snapshot requests in.
    pub scene_snapshot: Option<Arc<super::SceneSnapshotRequest>>,
    /// Raised while a preview window owns the simulation.
    pub preview_open: Option<Arc<AtomicBool>>,
    /// The open song's `.mid`, written by `sync_dirty_mirror`, so a host's file import knows
    /// when it replaced the song the Conductor panel holds.
    pub open_song: Option<Arc<Mutex<Option<PathBuf>>>>,
    /// The mailbox a host with no file watcher files an import of the open song's `.mid` in;
    /// the frame takes it before the watcher's changes and the document adopts its score.
    pub song_import: Option<Arc<Mutex<Option<SongImport>>>>,
    /// Raised by the web bridge after importing an asset the browser should discover.
    pub asset_imported: Option<Arc<Mutex<std::collections::BTreeSet<String>>>>,
    /// The status bar's current snapshot and pending errors, mirrored after every frame for
    /// the host's live region and Copy control.
    pub status_text: Option<Arc<Mutex<editor::status_bar::StatusMirror>>>,
    /// Latest focused canvas-drawn editor control, mirrored after every frame for web bridge inspection.
    pub focused_control: Option<Arc<Mutex<Option<ui::FocusedControl>>>>,
    /// The host's clipboard. Native runners default to `arboard`; the web page uses the
    /// status mirror for its own DOM Copy button instead.
    pub system_clipboard: Option<Arc<dyn super::TextClipboard>>,
}

/// A `.mid` a host wrote over the open song's own file, as the bytes it wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SongImport {
    /// The song's `.mid`, as the open song names it.
    pub path: PathBuf,
    pub bytes: Vec<u8>,
}

/// Run a game with the full editor UI overlay.
///
/// This wraps the given game in `EditorGame`, which intercepts all `Game` trait
/// methods to add editor chrome (menu bar, toolbar, dock panels, hierarchy,
/// inspector, gizmo, tool shortcuts, play/pause/stop) around the user's game.
///
/// # Minimum window size
/// The editor needs at least 1024x720 to be usable. If the provided config
/// specifies a smaller size, it will be enlarged.
pub fn run_game_with_editor<G: Game>(
    game: G,
    config: GameConfig,
) -> Result<(), engine_core::EngineError> {
    run_game_with_editor_opts(game, config, EditorRunOptions::default())
}

/// [`run_game_with_editor`] with the full option set.
pub fn run_game_with_editor_opts<G: Game>(
    game: G,
    config: GameConfig,
    options: EditorRunOptions,
) -> Result<(), engine_core::EngineError> {
    let raw_frame = glam::Vec2::new(config.width as f32, config.height as f32);
    let config = editor_config(config);
    let mut editor_game = EditorGame::new(game);
    editor_game.editor.game_frame = raw_frame;
    editor_game.api.receiver = options.api_rx;
    editor_game.api.responses = options.api_responses;
    editor_game.initial_scene = options.initial_scene;
    if let Some(slot) = options.prefs_slot {
        editor_game.prefs_slot = slot;
    }
    editor_game.dirty_flag = options.dirty_flag;
    editor_game.history_dirty_flag = options.history_dirty_flag;
    editor_game.persist_pending = options.persist_pending;
    editor_game.script_errors = options.script_errors;
    editor_game.scene_snapshot = options.scene_snapshot;
    editor_game.preview_open = options.preview_open;
    editor_game.open_song_mirror = options.open_song;
    editor_game.song_import = options.song_import;
    editor_game.asset_imported = options.asset_imported;
    editor_game.status_text_mirror = options.status_text;
    editor_game.focused_control_mirror = options.focused_control;
    editor_game.system_clipboard = options.system_clipboard;
    #[cfg(not(target_arch = "wasm32"))]
    if editor_game.system_clipboard.is_none() {
        editor_game.system_clipboard = Some(Arc::new(super::system_clipboard::ArboardClipboard::default()));
    }
    #[cfg(target_arch = "wasm32")]
    if editor_game.system_clipboard.is_none() {
        editor_game.editor.status_bar.set_copy_available(false);
    }
    editor_game.file_mutation_guard = options.file_mutation_guard;
    engine_core::run_game(editor_game, config)
}

/// The config a game runs with inside the editor: the window enlarged to the
/// editor's usable minimum, the web surface following its box (the panels lay
/// out in it), and none of the game's own startup identity — no startup cards,
/// which would hold the editor behind them on every launch, no window icon,
/// the game's rather than the editor's, and no on-screen controls, whose picture the
/// panels do not lay out in.
fn editor_config(config: GameConfig) -> GameConfig {
    let mut config = clamp_editor_window_size(config).with_surface_follows_web_box(true);
    config.startup_splashes.clear();
    config.window_icon = None;
    config.touch_controls = None;
    config.studio_settings_path = None;
    config.game_settings_path = None;
    config.input_settings_path = None;
    config.former_input_settings_path = None;
    config.allow_window_settings = false;
    config.min_size = None;
    config
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_a_game_in_the_editor_starts_without_its_startup_cards_or_icon() {
        let game_config = GameConfig::new("Test")
            .with_startup_splashes(["sprites/studio.png", "sprites/engine.png"])
            .with_window_icon("sprites/icon.png")
            .with_studio_settings_path("studio.json")
            .with_game_settings_path("game.json")
            .with_input_settings_path("input.json")
            .with_former_input_settings_path("former_input.json")
            .with_touch_controls(engine_core::TouchControls::new(engine_core::TouchLayout::DpadAction))
            .with_min_playfield_size();
        let config = editor_config(game_config);
        assert!(
            config.startup_splashes.is_empty(),
            "no card holds the editor"
        );
        assert_eq!(config.window_icon, None);
        assert_eq!(config.touch_controls, None);
        assert!(config.surface_follows_web_box);
        assert_eq!(config.studio_settings_path, None);
        assert_eq!(config.game_settings_path, None);
        assert_eq!(config.input_settings_path, None);
        assert_eq!(config.former_input_settings_path, None);
        assert!(!config.allow_window_settings);
        assert_eq!(config.min_size, None);
    }
}
