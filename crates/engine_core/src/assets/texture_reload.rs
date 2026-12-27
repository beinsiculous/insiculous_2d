//! Refresh live file textures after their replacement pixels and sheet metadata validate.

use std::path::{Path, PathBuf};

use common::{vfs::{self, ChangeStamp}, SheetGrid};
use common::asset_path::is_aseprite_path;
use renderer::{TextureFilter, TextureHandle};

use crate::{sidecar_path_for, SheetData};
use super::{AssetError, AssetManager};
use super::sprite_sheet::{prepare_master, read_sidecar, resolve_against, ComposedPixels, PreparedSheet};

#[derive(Default)]
pub(super) struct TextureSource {
    stamps: SourceStamps,
    as_sheet: bool,
    grid: Option<SheetGrid>,
    filter: Option<TextureFilter>,
    failed: bool,
}

impl TextureSource {
    pub(super) fn note_master_loaded(&mut self, grid: SheetGrid) {
        self.grid = Some(grid);
        self.as_sheet = true;
        self.failed = false;
        self.filter = Some(TextureFilter::Nearest);
    }
}

#[derive(Default, PartialEq, Eq, Clone, Copy)]
struct SourceRevision {
    stamp: Option<ChangeStamp>,
    #[cfg(target_arch = "wasm32")]
    fingerprint: Option<u64>,
}

impl SourceRevision {
    fn read(path: &Path, _include_contents: bool) -> Self {
        Self {
            stamp: vfs::change_stamp(path).ok().flatten(),
            #[cfg(target_arch = "wasm32")]
            fingerprint: _include_contents.then(|| vfs::read(path).ok()).flatten().map(|bytes| {
                use std::collections::hash_map::DefaultHasher;
                use std::hash::Hasher;
                // The browser's in-memory filesystem keeps bytes without mtime.
                let mut hasher = DefaultHasher::new();
                hasher.write(&bytes);
                hasher.finish()
            }),
        }
    }
}

#[derive(Default, PartialEq, Eq)]
struct SourceStamps {
    texture: SourceRevision,
    sidecar: SourceRevision,
}

impl SourceStamps {
    fn read(base: &Path, path: &str, as_sheet: bool) -> Self {
        let source = Path::new(path);
        let master = is_aseprite_path(source);
        let texture = SourceRevision::read(&resolve_against(base, source), !master);
        let sidecar = if as_sheet && !master {
            SourceRevision::read(&resolve_against(base, &sidecar_path_for(path)), true)
        } else {
            SourceRevision::default()
        };
        Self { texture, sidecar }
    }
}

/// A completed file reload. Existing texture handles remain live.
pub struct TextureReload {
    pub handles: Vec<TextureHandle>,
    pub width: u32,
    pub height: u32,
    pub previous_grid: Option<SheetGrid>,
    pub sheet: Option<SheetData>,
    pub cell_count: Option<u32>,
    pub sheet_filter_change: Option<(TextureHandle, TextureHandle)>,
}

impl AssetManager {
    pub(super) fn note_texture_load(&mut self, path: &str, failed: bool) {
        if self.loaded_by_path.keys().any(|(source, _)| source == path) {
            return;
        }
        let source = self.texture_sources.entry(path.to_string()).or_default();
        source.failed = failed;
        source.stamps = SourceStamps::read(Path::new(&self.config.base_path), path, source.as_sheet);
    }

    pub(super) fn note_sheet_load(&mut self, path: &str, layout: Option<(SheetGrid, TextureFilter)>) {
        let source = self.texture_sources.entry(path.to_string()).or_default();
        if source.grid.is_some() && !source.failed {
            return;
        }
        if let Some((grid, filter)) = layout {
            source.grid = Some(grid);
            source.filter = Some(filter);
        }
        let mut stamps = SourceStamps::read(Path::new(&self.config.base_path), path, true);
        if self.loaded_by_path.keys().any(|(candidate, _)| candidate == path) {
            stamps.texture = source.stamps.texture;
        }
        source.stamps = stamps;
        source.as_sheet = true;
        source.failed = layout.is_none();
    }

    pub(super) fn note_new_master(&mut self, path: &str) {
        if !self.texture_sources.contains_key(path) {
            self.note_sheet_load(path, None);
        }
    }

    /// File textures successfully loaded or awaiting a retry.
    pub fn texture_paths(&self) -> impl Iterator<Item = &str> {
        self.texture_sources.keys().map(String::as_str)
    }

    /// Load failures remain registered so a file created or repaired later can be retried.
    pub fn failed_texture_paths(&self) -> impl Iterator<Item = &str> {
        self.texture_sources.iter().filter_map(|(path, source)| source.failed.then_some(path.as_str()))
    }

    /// Whether the source supplies sheet metadata along with its pixels.
    pub fn texture_is_sheet(&self, path: &str) -> bool {
        self.texture_sources.get(path).is_some_and(|source| source.as_sheet)
    }

    /// The source state loaded by the editor, before its file watcher starts polling.
    pub fn texture_watch_stamps(&self) -> impl Iterator<Item = (PathBuf, Option<ChangeStamp>)> + '_ {
        self.texture_sources.iter().flat_map(|(path, source)| {
            let texture = PathBuf::from(path);
            let sidecar = (source.as_sheet && !is_aseprite_path(&texture))
                .then(|| (sidecar_path_for(path), source.stamps.sidecar.stamp));
            std::iter::once((texture, source.stamps.texture.stamp)).chain(sidecar)
        })
    }

    /// Files needing a manual rescan. The wasm filesystem has no change stamps.
    pub fn changed_texture_paths(&self) -> Vec<String> {
        let base = Path::new(&self.config.base_path);
        let mut paths: Vec<_> = self.texture_sources.iter()
            .filter(|(path, source)| cfg!(target_arch = "wasm32") || source.failed
                || source.stamps != SourceStamps::read(base, path, source.as_sheet))
            .map(|(path, _)| path.clone())
            .collect();
        paths.sort();
        paths
    }

    /// Record updates caused by scene and game loads while an editor is attached.
    pub fn observe_sheet_refreshes(&mut self) {
        self.sheet_refreshes.get_or_insert_with(Vec::new);
    }

    /// Drain sheet updates that happened outside the editor's file-event dispatch.
    pub fn take_sheet_refreshes(&mut self) -> Vec<(String, TextureReload)> {
        self.sheet_refreshes.as_mut().map(std::mem::take).unwrap_or_default()
    }

    /// Refresh changed PNG sheets and retry unresolved lookups on a scene load.
    pub fn clear_sidecar_cache(&mut self) {
        self.refresh_changed_png_sheets();
        // A preflight may warm a texture and read its first sidecar. Only
        // metadata committed to a live sheet can carry into the next pass.
        self.sidecar_cache.retain_loaded(|path, filter| {
            self.texture_sources.get(path).is_some_and(|source| source.as_sheet)
                && self.loaded_by_path.contains_key(&(path.to_string(), filter))
        });
    }

    pub(super) fn refresh_loaded_png_sheet(&mut self, path: &str) -> Result<(), AssetError> {
        if !self.scene_preflight && self.loaded_png_sheet_changed(path) {
            let refresh = self.reload_texture(path, true)?;
            if let Some(refreshes) = &mut self.sheet_refreshes {
                refreshes.push((path.to_string(), refresh));
            }
        }
        Ok(())
    }

    pub(super) fn refresh_changed_png_sheets(&mut self) {
        if self.scene_preflight {
            return;
        }
        let paths: Vec<_> = self.texture_sources.iter()
            .filter(|(path, source)| source.as_sheet && !is_aseprite_path(Path::new(path))
                && self.loaded_png_sheet_changed(path))
            .map(|(path, _)| path.clone()).collect();
        for path in paths {
            if let Err(error) = self.refresh_loaded_png_sheet(&path) {
                log::warn!("Keeping the loaded sheet '{path}': {error}");
            }
        }
    }

    fn loaded_png_sheet_changed(&self, path: &str) -> bool {
        let Some(source) = self.texture_sources.get(path) else { return false };
        self.loaded_by_path.keys().any(|(loaded, _)| loaded == path)
            && source.stamps != SourceStamps::read(Path::new(&self.config.base_path), path, source.as_sheet)
    }

    /// Validate the replacement and update all sampler variants of the same file.
    /// A failed read or decode leaves its textures and cached metadata intact.
    pub fn reload_texture(&mut self, path: &str, as_sheet: bool) -> Result<TextureReload, AssetError> {
        let base = Path::new(&self.config.base_path);
        let master = is_aseprite_path(Path::new(path));
        let as_sheet = master || as_sheet || self.texture_is_sheet(path);
        let stamps = SourceStamps::read(base, path, as_sheet);
        let (pixels, mut prepared) = if master {
            let mut sheet = prepare_master(base, path, self.texture_manager.max_texture_dimension())?;
            let pixels = sheet.pixels.take().ok_or_else(|| AssetError::InvalidData(path.to_string()))?;
            (pixels, Some(sheet))
        } else {
            let pixels = read_image(base, path)?;
            let prepared = if as_sheet {
                let (label, sheet) = read_sidecar(base, path)?;
                let (grid, clips, filter) = sheet.into_parts(&label, pixels.width, pixels.height)?;
                Some(PreparedSheet { sheet: SheetData { grid, clips }, filter, cell_count: grid.cell_count(), pixels: None })
            } else {
                None
            };
            (pixels, prepared)
        };
        if SourceStamps::read(base, path, as_sheet) != stamps {
            return Err(AssetError::InvalidData(format!("{path} changed while it was being read")));
        }
        let handles: Vec<_> = self.loaded_by_path.iter()
            .filter_map(|((source, _), handle)| (source == path).then_some(*handle))
            .collect();
        let filter = prepared.as_ref().map(|sheet| sheet.filter);
        let old_filter = self.texture_sources.get(path).and_then(|source| source.filter);
        let mut sheet_filter_change = None;
        if let Some(new_filter) = filter {
            // A PNG already used by an animation may be receiving its first sidecar.
            let old_handle = self.loaded_by_path.iter().find_map(|((source, loaded_filter), handle)| {
                (source == path && *loaded_filter != new_filter && old_filter.is_none_or(|old| old == *loaded_filter))
                    .then_some(*handle)
            });
            if let Some(old_handle) = old_handle {
                let new_handle = self.load_texture_rgba_at_path(path, new_filter, pixels.width, pixels.height, &pixels.rgba)?;
                sheet_filter_change = Some((old_handle, new_handle));
            }
        }
        for &handle in &handles {
            if self.texture_manager.replace_rgba(handle, pixels.width, pixels.height, &pixels.rgba)? {
                self.retired_views.push(handle);
            }
        }
        let sheet = prepared.as_ref().map(|prepared| prepared.sheet.clone());
        let cell_count = prepared.as_ref().map(|prepared| prepared.cell_count);
        let grid = sheet.as_ref().map(|sheet| sheet.grid);
        let previous_grid = self.texture_sources.insert(path.to_string(), TextureSource {
            stamps, as_sheet, grid, filter, failed: false,
        }).and_then(|source| source.grid);
        let (width, height) = (pixels.width, pixels.height);
        if master && handles.is_empty() {
            if let Some(prepared) = &mut prepared {
                prepared.pixels = Some(pixels);
            }
        }
        self.sidecar_cache.replace(path, prepared);
        Ok(TextureReload { handles, width, height, previous_grid, sheet, cell_count, sheet_filter_change })
    }

    pub(crate) fn take_retired_texture_views(&mut self) -> Vec<TextureHandle> {
        std::mem::take(&mut self.retired_views)
    }
}

pub(super) fn read_image(base: &Path, path: &str) -> Result<ComposedPixels, AssetError> {
    let full_path = resolve_against(base, Path::new(path));
    let bytes = vfs::read(&full_path).map_err(|error| AssetError::NotFound(format!("{path}: {error}")))?;
    let image = image::load_from_memory(&bytes)
        .map_err(|error| AssetError::InvalidData(format!("{path}: {error}")))?.into_rgba8();
    let (width, height) = image.dimensions();
    Ok(ComposedPixels { width, height, rgba: image.into_raw() })
}
