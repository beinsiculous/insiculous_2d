//! Scene save/load/new operations for the editor.

use std::path::{Path, PathBuf};

use ecs::World;
use engine_core::scene_data::SceneLoadError;
use engine_core::Game;

use super::EditorGame;

/// Errors that can occur during scene save or load operations.
#[derive(Debug)]
pub enum SceneIoError {
    MidSimulation,
    OpenBatch,
    Write(String),
    Load(SceneLoadError),
    /// The scene sits outside the project's asset base, so it has no archive
    /// entry to name.
    OutsideProject(PathBuf),
}

impl std::fmt::Display for SceneIoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SceneIoError::MidSimulation => write!(f, "scene is mid-simulation — stop Play first"),
            SceneIoError::OpenBatch => write!(f, "a batch is open — `batch end` or `batch abort` before saving"),
            SceneIoError::Write(err) => write!(f, "{err}"),
            SceneIoError::Load(err) => write!(f, "Failed to load scene: {err}"),
            SceneIoError::OutsideProject(path) => {
                write!(f, "scene {} is outside the project", path.display())
            }
        }
    }
}

impl std::error::Error for SceneIoError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SceneIoError::Load(err) => Some(err),
            _ => None,
        }
    }
}

/// The texture reference a scene file records for `handle`: the resolver's
/// recorded string, `#white` for the built-in handle 0, else a `#texture_N`
/// placeholder that fails loud on the next load. Shared by the GUI save and
/// the API's hosted save — one rule, one place.
pub(crate) fn texture_ref_for_save(handle: u32, recorded: Option<impl Into<String>>) -> String {
    match recorded {
        Some(reference) => reference.into(),
        None if handle == 0 => "#white".to_string(),
        None => format!("#texture_{handle}"),
    }
}

impl<G: Game> EditorGame<G> {
    /// Save the current scene to the existing scene path (or default if none set).
    pub(super) fn save_scene(
        &mut self,
        world: &mut World,
        assets: &engine_core::assets::AssetManager,
    ) -> Result<(), SceneIoError> {
        let path = self.editor.scene_path()
            .map(|scene_path| scene_path.to_path_buf())
            .unwrap_or_else(|| self.default_scene_path());
        self.save_scene_as(world, assets, path)
    }

    /// Save the current scene to a specific path.
    pub(super) fn save_scene_as(
        &mut self,
        world: &mut World,
        assets: &engine_core::assets::AssetManager,
        path: PathBuf,
    ) -> Result<(), SceneIoError> {
        let texture_path_fn =
            |handle: u32| -> String { texture_ref_for_save(handle, assets.texture_path(handle)) };
        self.save_scene_with(world, &texture_path_fn, path)
    }

    /// Serialize the world and write the scene file — the MANDATORY save
    /// choke point: every save path (menu, shortcuts, future command API)
    /// must route through here; never call `world_to_scene_data` /
    /// `save_scene_to_file` directly from new code.
    ///
    /// Refuses while a play session is active (Playing or Paused): the world
    /// is mid-simulation, and saving it would overwrite the authored scene
    /// with runtime state. Also refuses while an API batch is open: its edits
    /// are applied to the world without entering history yet.
    pub(super) fn save_scene_with(
        &mut self,
        world: &mut World,
        texture_path_fn: &dyn Fn(u32) -> String,
        path: PathBuf,
    ) -> Result<(), SceneIoError> {
        if self.editor.in_play_session() {
            return Err(SceneIoError::MidSimulation);
        }
        if self.api.batch.is_some() {
            return Err(SceneIoError::OpenBatch);
        }

        // Scripts persist Entity params by NAME: give referenced unnamed
        // targets one now (auto-name) instead of silently
        // dropping the binding on save. Executed THROUGH CommandHistory so
        // the naming is undoable and dirty-tracked like every other editor
        // mutation, and a failed write leaves an undoable entry rather than
        // a silent one.
        let planned = engine_core::script_data::plan_script_target_names(world);
        if !planned.is_empty() {
            use editor::commands::{EditorCommand, RenameEntityCommand};
            let commands: Vec<Box<dyn EditorCommand>> = planned
                .iter()
                .map(|(entity, name)| {
                    Box::new(RenameEntityCommand::new(world, *entity, ecs::Name::new(name.clone())))
                        as Box<dyn EditorCommand>
                })
                .collect();
            self.command_history
                .execute_as_one("Name script targets", commands, world);
            let names: Vec<String> = planned.iter().map(|(_, n)| n.clone()).collect();
            self.editor.status_bar.show_message(format!(
                "Named {} script target(s): {} (undoable)",
                names.len(),
                names.join(", ")
            ));
        }

        let scene_name = path.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Untitled")
            .to_string();

        let scene_data = engine_core::scene_serializer::world_to_scene_data(
            world, &scene_name, self.physics_settings.clone(), texture_path_fn,
        );

        engine_core::scene_serializer::save_scene_to_file(&scene_data, &path)
            .map_err(SceneIoError::Write)?;
        self.note_scene_written(&path);

        self.editor.set_scene_path(Some(path.clone()));
        // The history is the dirty source of truth; the mirror is set too so
        // the same frame's title/status already read clean.
        self.command_history.mark_saved();
        self.sync_dirty_mirror();
        self.editor.status_bar.show_message("Scene saved");
        log::info!("Scene saved to: {:?}", path);
        Ok(())
    }

    /// Load a scene from disk, replacing the current world.
    ///
    /// The current world is only touched once the file is known-good: the
    /// scene is parsed and checked in a scratch world first. The second pass
    /// refreshes sheets and builds the replacement before the live world changes.
    pub(super) fn load_scene(
        &mut self,
        world: &mut World,
        assets: &mut impl engine_core::TextureResolver,
        path: &Path,
    ) -> Result<(), SceneIoError> {
        if self.scene_replace_refusal().is_some() {
            return Err(SceneIoError::MidSimulation);
        }

        if self.is_scene_dirty() {
            log::warn!("Current scene has unsaved changes. Save first to avoid losing work.");
        }

        // Parse and dry-run BEFORE touching the world.
        let data = engine_core::scene_loader::SceneLoader::load_from_file(path)
            .map_err(SceneIoError::Load)?;
        let mut scratch = World::with_config(world.config().clone());
        assets.set_scene_preflight(true);
        let preflight = engine_core::scene_loader::SceneLoader::instantiate(&data, &mut scratch, assets);
        assets.set_scene_preflight(false);
        preflight.map_err(SceneIoError::Load)?;

        scratch.clear();
        let scene_instance = engine_core::scene_loader::SceneLoader::instantiate(&data, &mut scratch, assets)
            .map_err(SceneIoError::Load)?;
        world.replace_entities_from(scratch);
        world.insert_resource(engine_core::scene_data::ScenePrefabs(scene_instance.prefabs.clone()));

        // Store physics settings from loaded scene, and publish them as a
        // world resource so the host game (ProjectHost's lazy physics preview)
        // can build its PhysicsSystem without reaching into EditorGame.
        // Resources deliberately survive the play snapshot restore — so if
        // physics settings ever become EDITABLE, route edits through
        // `self.physics_settings` (reset on load/new), NOT this resource: a
        // runtime write to it would outlive Stop and get saved.
        self.physics_settings = scene_instance.physics.clone();
        match scene_instance.physics.clone() {
            Some(settings) => world.insert_resource(settings),
            None => {
                world.remove_resource::<engine_core::scene_data::PhysicsSettings>();
            }
        }

        log::info!("Scene loaded from: {:?} ({} entities)", path, scene_instance.entity_count);

        self.editor.set_scene_path(Some(path.to_path_buf()));
        self.record_document_stamp(path);
        self.reset_session(world);
        if let Some(first) = scene_instance.load_warnings.first() {
            // Non-fatal load diagnostics reach the user, not just the log.
            self.editor.status_bar.show_error(format!(
                "Loaded with {} warning(s): {}",
                scene_instance.load_warnings.len(),
                first
            ));
        } else {
            self.editor.status_bar.show_message("Scene loaded");
        }

        Ok(())
    }

    /// Everything a scene replacement starts over, the world's transform
    /// propagation included.
    fn reset_session(&mut self, world: &mut World) {
        ecs::request_transform_hierarchy_reset(world);
        self.command_history = editor::CommandHistory::new();
        // A stale API batch would hold commands referencing the replaced
        // world — drop it before mirroring so the frame reads clean.
        self.api.batch = None;
        #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
        {
            self.api.pending_rename = None;
            self.api.scene_epoch += 1;
        }
        self.sync_dirty_mirror();
        self.editor.selection.clear();
        self.gizmo_drag = None;
        self.editor.gizmo.cancel();
    }

    /// Guard shared by every scene-replacing operation (New Scene, Open
    /// Scene): `Some(message)` while a play session is active (Playing or
    /// Paused). Replacing the world under a pending play snapshot would make
    /// the next Stop resurrect the old scene's entities into the new one.
    pub(super) fn scene_replace_refusal(&self) -> Option<&'static str> {
        self.editor
            .in_play_session()
            .then_some("scene is mid-simulation — stop Play first")
    }

    /// Load a scene and surface any failure on the status bar.
    pub(super) fn load_scene_with_feedback(
        &mut self,
        world: &mut World,
        assets: &mut impl engine_core::TextureResolver,
        path: &Path,
    ) {
        if let Err(e) = self.load_scene(world, assets, path) {
            self.editor.status_bar.show_error(format!("Load failed: {}", e));
            log::error!("Failed to load scene: {}", e);
        }
    }

    /// Where "Open Scene…" defaults to: `untitled.scene.ron` next to the currently open
    /// scene, else `scenes/untitled.scene.ron` under `asset_base`.
    pub(super) fn base_default_scene_path(&self) -> PathBuf {
        self.editor
            .scene_path()
            .and_then(|scene_path| scene_path.parent().map(|parent_directory| parent_directory.join("untitled.scene.ron")))
            .unwrap_or_else(|| self.resolve_asset_path(Path::new(crate::constants::DEFAULT_SCENE_PATH)))
    }

    /// Where a never-saved scene or "Save As…" saves: `untitled.scene.ron` beside the open
    /// scene (or under `scenes/`), numbered (`untitled_2.scene.ron`, …) while taken.
    pub(super) fn default_scene_path(&self) -> PathBuf {
        let base = self.base_default_scene_path();
        let mut number = 1;
        loop {
            let candidate = match number {
                1 => base.clone(),
                _ => {
                    let numbered_name = format!("untitled_{number}.scene.ron");
                    match base.parent() {
                        Some(parent_directory) if !parent_directory.as_os_str().is_empty() => {
                            parent_directory.join(numbered_name)
                        }
                        _ => PathBuf::from(numbered_name),
                    }
                }
            };
            if common::vfs::file_size(&candidate).is_err() {
                return candidate;
            }
            number += 1;
        }
    }

    /// Where a never-saved song saves when no path is given: `music/untitled.mid`
    /// under the asset base, numbered (`untitled_2.mid`, …) while that name's `.mid` or its
    /// `.mid.ron` is taken — an orphan sidecar is another song's too, so the default never
    /// replaces anything. The `default_scene_path` precedent, since no file picker exists.
    pub(super) fn default_song_path(&self) -> PathBuf {
        let mut number = 1;
        loop {
            let relative = match number {
                1 => crate::constants::DEFAULT_SONG_PATH.to_string(),
                _ => crate::constants::DEFAULT_SONG_PATH.replace(".mid", &format!("_{number}.mid")),
            };
            let candidate = self.resolve_asset_path(Path::new(&relative));
            if !super::song_io::song_files_exist(&candidate) {
                return candidate;
            }
            number += 1;
        }
    }

    /// Resolve a scene/asset path: an absolute path or one already prefixed
    /// with `asset_base` passes through unchanged; a relative path joins `asset_base`.
    pub(super) fn resolve_asset_path(&self, path: &std::path::Path) -> PathBuf {
        if path.is_absolute() || self.asset_base.as_os_str().is_empty() || path.starts_with(&self.asset_base) {
            path.to_path_buf()
        } else {
            self.asset_base.join(path)
        }
    }

    /// Create a new empty scene, clearing the world.
    ///
    /// Refused during a play session (Playing or Paused): clearing the world
    /// under a pending play snapshot would make the next Stop resurrect the
    /// old scene's entities into the new one.
    pub(super) fn new_scene(&mut self, world: &mut World) {
        if let Some(msg) = self.scene_replace_refusal() {
            self.editor.status_bar.show_error(msg);
            log::warn!("{}", msg);
            return;
        }

        if self.is_scene_dirty() {
            log::warn!("Current scene has unsaved changes. Save first to avoid losing work.");
        }

        world.clear();
        world.remove_resource::<engine_core::scene_data::ScenePrefabs>();

        self.editor.set_scene_path(None);
        self.reset_session(world);
        self.entity_counter = 0;
        self.physics_settings = None;
        world.remove_resource::<engine_core::scene_data::PhysicsSettings>();
        log::info!("New scene created");
    }
}
