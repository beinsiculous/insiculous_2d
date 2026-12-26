//! Reconcile the world's sheet components after a file texture reload.

use std::collections::HashMap;

use common::SheetGrid;
use ecs::{Sprite, SpriteAnimation, World};
use editor::commands::SheetReloadPatch;
use editor::console::Severity;
use engine_core::assets::{AssetManager, TextureReload};
use engine_core::{Game, SheetData};
use renderer::TextureHandle;

use super::{super::EditorGame, HotReload};

pub(super) struct ReloadedSheet {
    sheet: SheetData,
    previous_grid: Option<SheetGrid>,
    handles: Vec<TextureHandle>,
    cell_count: u32,
    filter_change: Option<(TextureHandle, TextureHandle)>,
}

impl ReloadedSheet {
    fn handle_ids(&self) -> Vec<u32> {
        self.handles.iter().map(|handle| handle.id).collect()
    }

    fn as_patch<'a>(&'a self, path: &'a str, handle_ids: &'a [u32]) -> SheetReloadPatch<'a> {
        SheetReloadPatch {
            path,
            handles: handle_ids,
            filter_change: self.filter_change.map(|(old_handle, new_handle)| (old_handle.id, new_handle.id)),
            grid: self.sheet.grid,
            previous_grid: self.previous_grid,
            cell_count: self.cell_count,
            clips: &self.sheet.clips,
        }
    }
}

fn apply_sheet(world: &mut World, path: &str, update: &ReloadedSheet) -> Vec<String> {
    let mut messages = Vec::new();
    let handle_ids = update.handle_ids();
    let patch = update.as_patch(path, &handle_ids);
    for entity in world.entities() {
        if let Some(animation) = world.get_mut::<SpriteAnimation>(entity) {
            if let Some(message) = patch.patch_animation(animation) {
                messages.push(message);
            }
        }
        let (has_clip, region) = patch.animation_state_for(world, entity);
        let Some(sprite) = world.get_mut::<Sprite>(entity) else { continue };
        if let Some(message) = patch.patch_sprite(sprite, has_clip, region) {
            messages.push(message);
        }
    }
    messages
}

fn sync_sprite_regions(world: &mut World, path: &str, update: &ReloadedSheet) {
    let mut handle_ids = update.handle_ids();
    if let Some((_, new_handle)) = update.filter_change {
        if !handle_ids.contains(&new_handle.id) {
            handle_ids.push(new_handle.id);
        }
    }
    let patch = update.as_patch(path, &handle_ids);
    for entity in world.entities() {
        let Some(region) = world
            .get::<SpriteAnimation>(entity)
            .filter(|animation| animation.sheet.as_deref() == Some(path))
            .and_then(SpriteAnimation::current_uv)
        else {
            continue;
        };
        if let Some(sprite) = world.get_mut::<Sprite>(entity) {
            patch.patch_sprite(sprite, true, Some(region));
        }
    }
}

impl HotReload {
    /// Replay session sheet reloads onto the restored snapshot before paused edits rebase.
    pub(in crate::editor_game) fn apply_session_sheets_for_rebase(&self, world: &mut World) {
        for (path, sheet) in &self.session_sheets {
            for message in apply_sheet(world, path, sheet) {
                log::warn!("{path}: {message}");
            }
        }
    }
}

impl<G: Game> EditorGame<G> {
    /// Update a file's live textures and their users after the replacement validates.
    pub(in crate::editor_game) fn reload_texture_source(
        &mut self, world: &mut World, assets: &mut AssetManager, path: &str, as_sheet: bool,
    ) {
        match assets.reload_texture(path, as_sheet) {
            Ok(reloaded) => self.apply_texture_reload(world, path, reloaded),
            Err(error) => {
                let kind = if as_sheet || assets.texture_is_sheet(path) { "sheet" } else { "texture" };
                self.report(Severity::Error, format!("{path}: the {kind} did not reload, the old one is kept — {error}"), None);
            }
        }
    }

    /// Apply the display changes from a validated file replacement.
    pub(in crate::editor_game) fn apply_texture_reload(&mut self, world: &mut World, path: &str, reload: TextureReload) {
        let TextureReload { handles, width, height, previous_grid, sheet, cell_count, sheet_filter_change } = reload;
        if let Some(entry) = self.editor.asset_browser.entries.iter_mut().find(|entry| entry.relative_path == path) {
            entry.load_failed = false;
            if entry.kind == editor::AssetKind::Aseprite {
                if let Some(sheet) = &sheet {
                    entry.first_cell = Some(sheet.grid.uv_rect(0));
                    entry.image_size = Some((width / sheet.grid.cols, height / sheet.grid.rows));
                }
            } else {
                entry.image_size = Some((width, height));
            }
        }

        if let (Some(sheet), Some(cell_count)) = (sheet, cell_count) {
            let update = ReloadedSheet { previous_grid, handles, sheet, cell_count, filter_change: sheet_filter_change };
            for message in apply_sheet(world, path, &update) {
                self.report(Severity::Info, format!("{path}: {message}"), None);
            }
            let handle_ids = update.handle_ids();
            let patch = update.as_patch(path, &handle_ids);
            self.command_history.patch_sheet_reload(&patch);
            if let Some(batch) = &mut self.api.batch {
                for command in &mut batch.commands {
                    command.patch_sheet_reload(&patch);
                }
            }
            for tree in &mut self.clipboard {
                editor::patch_clipboard_tree(tree, &patch);
            }
            self.editor.inspector_state.patch_sheet_reload(&patch);
            if self.editor.in_play_session() {
                self.hot_reload.session_sheets.push((path.to_string(), update));
            }
        }
        self.report(Severity::Info, format!("{path} reloaded"), None);
    }

    /// Replay successful sheet changes onto the world restored when Play stops.
    pub(in crate::editor_game) fn reapply_session_sheets(&mut self, world: &mut World, kept_edits: bool) {
        let updates = std::mem::take(&mut self.hot_reload.session_sheets);
        if !kept_edits {
            for (path, sheet) in &updates {
                for message in apply_sheet(world, path, sheet) {
                    log::warn!("{path}: {message}");
                }
            }
            return;
        }
        let latest: HashMap<_, _> = updates.iter().enumerate()
            .map(|(index, (path, _))| (path.as_str(), index)).collect();
        for (index, (path, sheet)) in updates.iter().enumerate() {
            if latest.get(path.as_str()) == Some(&index) {
                sync_sprite_regions(world, path, sheet);
            }
        }
    }
}
