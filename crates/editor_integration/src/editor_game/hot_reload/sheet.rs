//! Reconcile the world's sheet components after a file texture reload.

use std::collections::HashMap;

use common::SheetGrid;
use ecs::{Sprite, SpriteAnimation, World};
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
    fn apply_animation_data(&self, animation: &mut SpriteAnimation) {
        animation.grid = self.sheet.grid;
        animation.clips.clone_from(&self.sheet.clips);
    }
}

fn apply_sheet(world: &mut World, path: &str, update: &ReloadedSheet, apply_clips: bool) -> Vec<String> {
    let mut messages = Vec::new();
    for entity in world.entities() {
        let animation = world.get_mut::<SpriteAnimation>(entity)
            .filter(|animation| animation.sheet.as_deref() == Some(path));
        let has_clip = animation.as_ref().is_some_and(|animation| animation.current_clip.is_some());
        let animation_region = animation.filter(|_| apply_clips)
            .and_then(|animation| {
                update.apply_animation_data(animation);
                if let Some(message) = reconcile_clip(animation) {
                    messages.push(message);
                }
                animation.current_uv().or_else(|| animation.current_clip.as_ref().map(|_| update.sheet.grid.uv_rect(0)))
            });
        let Some(sprite) = world.get_mut::<Sprite>(entity) else { continue };
        if !update.handles.iter().any(|handle| handle.id == sprite.texture_handle) {
            continue;
        }
        if let Some((old_handle, new_handle)) = update.filter_change {
            if sprite.texture_handle == old_handle.id {
                sprite.texture_handle = new_handle.id;
            }
        }
        if let Some(region) = animation_region {
            if sprite.master_first_cell.is_some() {
                sprite.master_first_cell = Some(update.sheet.grid.uv_rect(0));
            }
            sprite.tex_region = region;
            continue;
        }
        if has_clip {
            continue;
        }
        if sprite.master_first_cell == Some(sprite.tex_region) {
            sprite.use_master_first_cell(update.sheet.grid.uv_rect(0));
        } else if let Some(index) = update.previous_grid.and_then(|grid| cell_at_region(grid, sprite.tex_region)) {
            sprite.tex_region = if index < update.cell_count {
                update.sheet.grid.uv_rect(index)
            } else {
                messages.push(format!("cell {index} disappeared; the sprite now shows the first cell"));
                update.sheet.grid.uv_rect(0)
            };
        }
    }
    messages
}

fn cell_at_region(grid: SheetGrid, region: [f32; 4]) -> Option<u32> {
    let size = grid.cell_uv_size();
    let column = (region[0] / size.x).round() as u32;
    let row = (region[1] / size.y).round() as u32;
    if column >= grid.cols || row >= grid.rows {
        return None;
    }
    let index = row.checked_mul(grid.cols)?.checked_add(column)?;
    (grid.uv_rect(index) == region).then_some(index)
}

fn reconcile_clip(animation: &mut SpriteAnimation) -> Option<String> {
    let clip_name = animation.current_clip.as_deref()?;
    let last_frame = animation.clips.iter()
        .find(|(name, _)| name == clip_name)
        .and_then(|(_, clip)| clip.frame_indices.len().checked_sub(1));
    let Some(last_frame) = last_frame else {
        animation.playing = false;
        animation.finished = false;
        animation.current_frame = 0;
        animation.time_accumulator = 0.0;
        return Some(format!("clip '{clip_name}' is no longer in the sheet; the sprite shows the first cell"));
    };
    if animation.current_frame <= last_frame {
        return None;
    }
    let was = animation.current_frame;
    animation.current_frame = last_frame;
    animation.time_accumulator = 0.0;
    Some(format!("clip '{clip_name}' now has {} frame(s); its frame {was} clamped to {last_frame}", last_frame + 1))
}

impl HotReload {
    /// Reconcile the snapshot's original animations before paused edits choose new clips.
    pub(in crate::editor_game) fn apply_session_clip_history(&self, world: &mut World) {
        for (path, sheet) in &self.session_sheets {
            for entity in world.entities() {
                let Some(animation) = world.get_mut::<SpriteAnimation>(entity) else { continue };
                if animation.sheet.as_deref() == Some(path) {
                    sheet.apply_animation_data(animation);
                    reconcile_clip(animation);
                }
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
            for message in apply_sheet(world, path, &update, true) {
                self.report(Severity::Info, format!("{path}: {message}"), None);
            }
            if self.editor.in_play_session() {
                self.hot_reload.session_sheets.push((path.to_string(), update));
            }
        }
        self.report(Severity::Info, format!("{path} reloaded"), None);
    }

    /// Replay successful sheet changes onto the world restored when Play stops.
    pub(in crate::editor_game) fn reapply_session_sheets(&mut self, world: &mut World, kept_edits: bool) {
        let updates = std::mem::take(&mut self.hot_reload.session_sheets);
        let latest: HashMap<_, _> = updates.iter().enumerate()
            .map(|(index, (path, _))| (path.as_str(), index)).collect();
        for (index, (path, sheet)) in updates.iter().enumerate() {
            // Earlier updates still migrate cells and sampler handles. A paused edit
            // chose its clip against the current sheet and only sees that clip list.
            let apply_clips = !kept_edits || latest.get(path.as_str()) == Some(&index);
            for message in apply_sheet(world, path, sheet, apply_clips) {
                log::warn!("{path}: {message}");
            }
        }
    }
}
