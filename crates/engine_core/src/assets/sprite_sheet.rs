//! Loading sprite sheets from Aseprite masters or PNGs with `.sheet.ron` sidecars.
//!
//! Two paths reach a sidecar, and they fail differently on purpose:
//!
//! - [`AssetManager::load_sprite_sheet`] is the explicit API a game calls. It
//!   is **fail-loud** — a malformed sidecar is a `Result::Err` naming the file
//!   and the clip, because the caller asked for this sheet by name and can act
//!   on the answer.
//! - The implicit path, where a scene's `Sprite` happens to reference a PNG
//!   that has a sidecar, is **warn-and-carry-on**: a half-saved sidecar during
//!   authoring must not kill a scene load. That path goes through
//!   [`SidecarCache`], which reads each path at most once per scene load.
//!
//! Child module of `assets` so it can reach `AssetManager`'s private fields,
//! the same arrangement `game/render.rs` uses.

use std::collections::HashMap;
use std::path::Path;

use common::asset_path::is_aseprite_path;
use ecs::sprite_components::{Sprite, SpriteAnimation};
use renderer::{TextureFilter, TextureHandle, TextureLoadConfig};

use crate::aseprite::{decode_aseprite, AsepriteSheet, MAX_ENCODED_BYTES};
use crate::sheet_file::{parse_sheet_file, sidecar_path_for};
use crate::texture_ref::SheetData;

use super::{AssetError, AssetManager};

/// A loaded sheet: its texture, how it is cut into cells, and its clips.
///
/// Turn it into components with [`animation`](Self::animation) and
/// [`sprite`](Self::sprite) — sheet to entity in two lines.
#[derive(Debug, Clone)]
pub struct SpriteSheet {
    /// Handle of the composed sheet or PNG.
    pub texture: TextureHandle,
    /// How the sheet is cut into cells.
    pub grid: common::SheetGrid,
    /// Named clips over those cells, in source order.
    pub clips: Vec<(String, ecs::sprite_components::AnimationClip)>,
    /// The source path exactly as it was passed to
    /// [`AssetManager::load_sprite_sheet`]. Stamped onto every
    /// [`SpriteAnimation`] this sheet builds so a scene reload can find the
    /// sheet again. Empty for a sheet that no file holds as it is, such as a dyed one.
    pub path: String,
}

impl SpriteSheet {
    /// A sheet with no texture, one cell and no clips: what a game holds in a field
    /// until its `init` loads the real one. Nothing drawn from it can exist before
    /// then — the engine builds a game with `Default` and runs `init` on the first
    /// frame.
    pub fn placeholder() -> Self {
        Self {
            texture: TextureHandle { id: 0 },
            grid: common::SheetGrid::new(1, 1),
            clips: Vec::new(),
            path: String::new(),
        }
    }

    /// A [`SpriteAnimation`] carrying this sheet's grid, clips, and path.
    /// Nothing is playing yet — call `play("walk")` or set `autoplay` in the
    /// scene file.
    pub fn animation(&self) -> SpriteAnimation {
        SpriteAnimation {
            grid: self.grid,
            clips: self.clips.clone(),
            sheet: (!self.path.is_empty()).then(|| self.path.clone()),
            ..SpriteAnimation::default()
        }
    }

    /// A [`Sprite`] bound to this sheet's texture, showing the first cell.
    pub fn sprite(&self) -> Sprite {
        let mut sprite = Sprite::new(self.texture.id);
        sprite.use_master_first_cell(self.grid.uv_rect(0));
        sprite
    }
}

/// Validated sheet data, including composed pixels for a master awaiting upload.
#[derive(Debug, Clone, PartialEq)]
pub struct PreparedSheet {
    /// Grid and clips, in the shape the scene loader consumes.
    pub sheet: SheetData,
    /// How the texture should be sampled.
    pub filter: TextureFilter,
    pub(super) cell_count: u32,
    pub(super) pixels: Option<ComposedPixels>,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct ComposedPixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Read and validate a sheet, resolving its source against `base_path`.
///
/// This is everything [`AssetManager::load_sprite_sheet`] does before it
/// touches the GPU, split out so the whole validation chain is testable
/// without a device — and so a failure provably happens before any texture
/// handle is allocated.
pub fn prepare_sheet(base_path: &Path, texture_ref: &str) -> Result<PreparedSheet, AssetError> {
    if is_aseprite_path(Path::new(texture_ref)) {
        return prepare_master(base_path, texture_ref, renderer::wgpu::Limits::default().max_texture_dimension_2d);
    }
    let (label, sheet) = read_sidecar(base_path, texture_ref)?;

    // A header probe, not a decode: the grid needs the PNG's pixel size and
    // nothing else, so validation stays cheap and GPU-free.
    let full_png = resolve_against(base_path, Path::new(texture_ref));
    let (width, height) = png_dimensions(&full_png).map_err(|e| {
        AssetError::InvalidData(format!(
            "{}: cannot read image dimensions: {e}",
            full_png.to_string_lossy()
        ))
    })?;

    let (grid, clips, filter) = sheet.into_parts(&label, width, height)?;
    Ok(PreparedSheet {
        sheet: SheetData { grid, clips },
        filter,
        cell_count: grid.cell_count(),
        pixels: None,
    })
}

pub(super) fn read_sidecar(base_path: &Path, texture_ref: &str) -> Result<(String, crate::sheet_file::SheetFile), AssetError> {
    let sidecar = sidecar_path_for(texture_ref);
    let label = sidecar.to_string_lossy().into_owned();
    let full_path = resolve_against(base_path, &sidecar);
    let text = common::vfs::read_to_string(&full_path)
        .map_err(|error| AssetError::NotFound(format!("{}: {error}", full_path.display())))?;
    let sheet = parse_sheet_file(&label, &text)?;
    Ok((label, sheet))
}

pub(super) fn prepare_master(base_path: &Path, texture_ref: &str, max_dimension: u32) -> Result<PreparedSheet, AssetError> {
    let path = resolve_against(base_path, Path::new(texture_ref));
    let unreadable = |error| AssetError::NotFound(format!("{}: {error}", path.display()));
    let length = common::vfs::file_size(&path).map_err(unreadable)?;
    if length > MAX_ENCODED_BYTES as u64 {
        return Err(AssetError::InvalidData(format!(
            "{texture_ref}: encoded file is {length} bytes, which exceeds the {MAX_ENCODED_BYTES}-byte limit"
        )));
    }
    let bytes = read_master_bytes(&path, length).map_err(unreadable)?;
    let AsepriteSheet { width, height, rgba, grid, frame_count, clips } =
        decode_aseprite(texture_ref, &bytes, max_dimension)
            .map_err(|error| AssetError::InvalidData(error.to_string()))?;
    Ok(PreparedSheet {
        sheet: SheetData { grid, clips },
        filter: TextureFilter::Nearest,
        cell_count: frame_count,
        pixels: Some(ComposedPixels { width, height, rgba }),
    })
}

fn read_master_bytes(path: &Path, length: u64) -> std::io::Result<Vec<u8>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::io::Read;
        // A native save can replace the file between the size check and open.
        let mut bytes = Vec::with_capacity(length as usize);
        std::fs::File::open(path)?.take(MAX_ENCODED_BYTES as u64 + 1).read_to_end(&mut bytes)?;
        Ok(bytes)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = length;
        common::vfs::read(path)
    }
}

/// Read an image's pixel size through the VFS seam, decoding only its header.
///
/// The `image` crate's own `image_dimensions` goes straight to `std::fs`, which
/// has no meaning on wasm; reading the bytes first keeps the probe target-neutral
/// and still stops at the header.
fn png_dimensions(path: &Path) -> Result<(u32, u32), image::ImageError> {
    let bytes = common::vfs::read(path).map_err(image::ImageError::IoError)?;
    image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(image::ImageError::IoError)?
        .into_dimensions()
}

pub(super) fn resolve_against(base_path: &Path, path: &Path) -> std::path::PathBuf {
    if path.is_relative() {
        base_path.join(path)
    } else {
        path.to_path_buf()
    }
}

/// Per-path sheet reads. Live sheets retain metadata until their pixels reload.
/// Other lookups are cached through the current scene load, including failures.
#[derive(Debug, Default)]
pub struct SidecarCache {
    entries: HashMap<String, Result<Option<PreparedSheet>, AssetError>>,
}

impl SidecarCache {
    pub(super) fn replace(&mut self, path: &str, prepared: Option<PreparedSheet>) {
        self.entries.insert(path.to_string(), Ok(prepared));
    }
    /// The sidecar for `texture_ref`, reading it on first ask.
    pub fn get(&mut self, base_path: &Path, texture_ref: &str) -> Option<&PreparedSheet> {
        self.entry(base_path, texture_ref, renderer::wgpu::Limits::default().max_texture_dimension_2d)
            .as_ref().ok().and_then(Option::as_ref)
    }

    fn entry(
        &mut self,
        base_path: &Path,
        texture_ref: &str,
        max_dimension: u32,
    ) -> &mut Result<Option<PreparedSheet>, AssetError> {
        self.entries.entry(texture_ref.to_string()).or_insert_with(|| {
            if is_aseprite_path(Path::new(texture_ref)) {
                prepare_master(base_path, texture_ref, max_dimension)
                    .inspect_err(|error| log::warn!("Cannot read Aseprite master '{texture_ref}': {error}"))
                    .map(Some)
            } else {
                Ok(Self::read(base_path, texture_ref))
            }
        })
    }

    /// Forget cached reads that do not belong to a loaded master.
    pub fn clear(&mut self) {
        self.entries.retain(|path, prepared| {
            is_aseprite_path(Path::new(path))
                && matches!(prepared, Ok(Some(sheet)) if sheet.pixels.is_none())
        });
    }

    pub(super) fn retain_loaded(&mut self, mut is_loaded: impl FnMut(&str, TextureFilter) -> bool) {
        self.entries.retain(|path, prepared| {
            matches!(prepared, Ok(Some(sheet)) if is_loaded(path, sheet.filter))
        });
    }

    pub(super) fn remove(&mut self, path: &str) {
        self.entries.remove(path);
    }

    fn read(base_path: &Path, texture_ref: &str) -> Option<PreparedSheet> {
        // Generated-texture references (`#white`, `#solid:...`) are not files
        // and never have sidecars.
        if texture_ref.starts_with('#') {
            return None;
        }
        // No sidecar is the ordinary case for a plain image — not worth a
        // warning, and not worth a parse attempt. A NotFound read is what
        // "absent" looks like on every target (`Path::exists` is meaningless
        // against the wasm map); any OTHER read failure means a sidecar
        // exists but can't be reached (permissions, manifest gap) — warn.
        let sidecar = resolve_against(base_path, &sidecar_path_for(texture_ref));
        if let Err(e) = common::vfs::read(&sidecar) {
            if e.kind() != std::io::ErrorKind::NotFound {
                log::warn!(
                    "Sheet sidecar {:?} exists but is unreadable ({}); \
                     using the default filter and baked values.",
                    sidecar, e
                );
            }
            return None;
        }

        match prepare_sheet(base_path, texture_ref) {
            Ok(prepared) => Some(prepared),
            Err(e) => {
                log::warn!(
                    "Ignoring the sheet sidecar for '{texture_ref}': {e}. \
                     Sampling with the default filter and the scene's baked values instead."
                );
                None
            }
        }
    }
}

impl AssetManager {
    /// Load a sprite sheet from an Aseprite master or a PNG with a sidecar.
    ///
    /// `path` is relative to the asset base path. A master supplies its clips
    /// from frame tags. A PNG reads its same-stem `.sheet.ron` file.
    ///
    /// The sidecar must validate against the PNG before its texture loads.
    /// Errors name the file and, where applicable, the clip.
    ///
    /// ```no_run
    /// # use engine_core::prelude::*;
    /// # fn load(assets: &mut AssetManager, world: &mut ecs::World) -> Result<(), AssetError> {
    /// let sheet = assets.load_sprite_sheet("sprites/deion_16.png")?;
    /// let hero = world.create_entity();
    /// world.add_component(&hero, sheet.sprite()).ok();
    /// let mut animation = sheet.animation();
    /// animation.play("walk");
    /// world.add_component(&hero, animation).ok();
    /// # Ok(())
    /// # }
    /// ```
    pub fn load_sprite_sheet<P: AsRef<Path>>(
        &mut self,
        path: P,
    ) -> Result<SpriteSheet, AssetError> {
        let path = path.as_ref();
        let texture_ref = path.to_string_lossy().to_string();

        if is_aseprite_path(path) {
            let (texture, sheet) = self.load_master(&texture_ref)?;
            return Ok(SpriteSheet {
                texture,
                grid: sheet.grid,
                clips: sheet.clips.clone(),
                path: texture_ref,
            });
        }
        self.refresh_loaded_png_sheet(&texture_ref)?;
        let cached = self.sidecar_cache.entries.get(&texture_ref)
            .filter(|_| self.texture_is_sheet(&texture_ref))
            .and_then(|entry| entry.as_ref().ok()?.as_ref())
            .filter(|prepared| self.loaded_by_path.contains_key(&(texture_ref.clone(), prepared.filter)));
        let prepared = match cached {
            Some(prepared) => prepared.clone(),
            None => {
                let prepared = prepare_sheet(Path::new(&self.config.base_path), &texture_ref);
                self.note_sheet_load(&texture_ref, prepared.as_ref().ok().map(|prepared| (prepared.sheet.grid, prepared.filter)));
                prepared?
            }
        };
        let texture = self.load_texture_filtered(path, prepared.filter)?;
        self.sidecar_cache.replace(&texture_ref, Some(prepared.clone()));

        Ok(SpriteSheet {
            texture,
            grid: prepared.sheet.grid,
            clips: prepared.sheet.clips,
            path: texture_ref,
        })
    }

    /// Load a PNG sheet with some of its colours exchanged, so that art which differs only in colour
    /// is one file. Each pair is the RGB drawn in the file and the RGB it becomes; transparency and
    /// every other colour stay.
    ///
    /// Every call makes a texture of its own, for the caller to unload. The sheet has no path, so a
    /// scene cannot save it and hot reload leaves its picture and its animations as they are.
    pub fn load_dyed_sheet(&mut self, path: &str, dyes: &[([u8; 3], [u8; 3])]) -> Result<SpriteSheet, AssetError> {
        let base = Path::new(&self.config.base_path);
        if is_aseprite_path(Path::new(path)) {
            return Err(AssetError::InvalidData(format!("{path}: only a PNG sheet can be dyed")));
        }
        let (label, sidecar) = read_sidecar(base, path)?;
        let mut pixels = super::texture_reload::read_image(base, path)?;
        let (grid, clips, filter) = sidecar.into_parts(&label, pixels.width, pixels.height)?;
        dye(&mut pixels.rgba, dyes);
        let config = TextureLoadConfig { sampler_config: filter.into(), ..TextureLoadConfig::default() };
        let texture = self.texture_manager.load_texture_from_rgba(pixels.width, pixels.height, &pixels.rgba, config)?;
        self.handle_to_path.insert(texture.id, crate::texture_ref::RUNTIME_RGBA_TEXTURE_REF.to_string());
        Ok(SpriteSheet { texture, grid, clips, path: String::new() })
    }

    /// Upload validated RGBA8 under a file path, with the same cache and
    /// serialization identity as an image loaded from disk.
    pub(super) fn load_texture_rgba_at_path(
        &mut self,
        path: &str,
        filter: TextureFilter,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Result<TextureHandle, AssetError> {
        let key = (path.to_string(), filter);
        if let Some(&handle) = self.loaded_by_path.get(&key) {
            return Ok(handle);
        }
        let config = TextureLoadConfig {
            sampler_config: filter.into(),
            ..TextureLoadConfig::default()
        };
        let handle = self.texture_manager.load_texture_from_rgba(width, height, rgba, config)?;
        self.handle_to_path.insert(handle.id, path.to_string());
        self.loaded_by_path.insert(key, handle);
        Ok(handle)
    }

    pub(crate) fn load_master(&mut self, path: &str) -> Result<(TextureHandle, &SheetData), AssetError> {
        self.note_new_master(path);
        let max_dimension = self.texture_manager.max_texture_dimension();
        let cache_entry = self.sidecar_cache.entry(Path::new(&self.config.base_path), path, max_dimension);
        let prepared = cached_master(cache_entry, path)?;
        let filter = prepared.filter;
        let handle = if let Some(pixels) = prepared.pixels.take() {
            let result = self.load_texture_rgba_at_path(path, filter, pixels.width, pixels.height, &pixels.rgba);
            if result.is_err() {
                self.sidecar_cache.remove(path);
            }
            result?
        } else {
            self.loaded_by_path.get(&(path.to_string(), filter)).copied()
                .ok_or_else(|| AssetError::NotFound(path.to_string()))?
        };
        let cache_entry = self.sidecar_cache.entry(Path::new(&self.config.base_path), path, max_dimension);
        if let Ok(Some(prepared)) = cache_entry {
            if let Some(source) = self.texture_sources.get_mut(path) {
                source.note_master_loaded(prepared.sheet.grid);
            }
        }
        Ok((handle, &cached_master(cache_entry, path)?.sheet))
    }

    /// The sampling filter a PNG sheet declares, if usable.
    pub(crate) fn sidecar_filter(&mut self, texture_ref: &str) -> Option<TextureFilter> {
        self.png_sheet(texture_ref).map(|prepared| prepared.filter)
    }

    /// Check that a PNG has a sidecar that fits it. Unlike [`Self::load_sprite_sheet`], asking does
    /// not make the PNG a sheet whose every reload needs that sidecar to be valid.
    pub fn check_sheet(&self, path: &str) -> Result<(), AssetError> {
        prepare_sheet(Path::new(&self.config.base_path), path).map(|_| ())
    }

    /// The grid and clips for a usable sheet.
    pub(crate) fn sidecar_sheet(&mut self, texture_ref: &str) -> Option<SheetData> {
        if !is_aseprite_path(Path::new(texture_ref)) {
            return self.png_sheet(texture_ref).map(|prepared| prepared.sheet.clone());
        }
        let max_dimension = self.texture_manager.max_texture_dimension();
        self.sidecar_cache.entry(Path::new(&self.config.base_path), texture_ref, max_dimension)
            .as_ref().ok()?.as_ref().map(|prepared| prepared.sheet.clone())
    }

    fn png_sheet(&mut self, path: &str) -> Option<&PreparedSheet> {
        let base = self.config.base_path.clone();
        if !self.scene_preflight && !self.texture_is_sheet(path) {
            let prepared = self.sidecar_cache.get(Path::new(&base), path)?;
            let (grid, filter) = (prepared.sheet.grid, prepared.filter);
            if let Err(error) = self.refresh_loaded_png_sheet(path) {
                log::warn!("Ignoring the new sheet for '{path}': {error}");
                self.sidecar_cache.replace(path, None);
                return None;
            }
            self.note_sheet_load(path, Some((grid, filter)));
        }
        self.sidecar_cache.get(Path::new(&base), path)
    }
}

/// Exchange each RGB drawn in RGBA8 `pixels` for the one it becomes.
pub(super) fn dye(pixels: &mut [u8], dyes: &[([u8; 3], [u8; 3])]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        if let Some((_, dyed)) = dyes.iter().find(|(drawn, _)| pixel.starts_with(drawn)) {
            pixel[..3].copy_from_slice(dyed);
        }
    }
}

fn cached_master<'cache>(
    entry: &'cache mut Result<Option<PreparedSheet>, AssetError>,
    path: &str,
) -> Result<&'cache mut PreparedSheet, AssetError> {
    match entry {
        Ok(Some(sheet)) => Ok(sheet),
        Ok(None) => Err(AssetError::NotFound(path.to_string())),
        Err(error) => Err(error.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const SIDECAR: &str = r#"SheetFile(
    version: 1,
    cell: (16, 16),
    clips: [("walk", (frames: [0, 1, 2, 3], fps: 8.0))],
)"#;

    /// A temp asset root holding a 64x32 PNG (unless `png` is false) and,
    /// optionally, a sidecar.
    fn asset_root(png: bool, sidecar: Option<&str>) -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        if png {
            image::RgbaImage::new(64, 32).save(dir.path().join("deion.png")).expect("write png");
        }
        if let Some(text) = sidecar {
            fs::write(dir.path().join("deion.sheet.ron"), text).expect("write sidecar");
        }
        dir
    }

    #[test]
    fn prepare_sheet_resolves_the_grid_filter_and_clips_from_the_sidecar_and_png() {
        let dir = asset_root(true, Some(SIDECAR));

        let prepared = prepare_sheet(dir.path(), "deion.png").expect("a valid sheet prepares");

        // 64x32 PNG over 16px cells → 4x2; the sidecar's omitted filter is
        // the pixel-art default; the clip comes through by name.
        assert_eq!((prepared.sheet.grid.cols, prepared.sheet.grid.rows), (4, 2));
        assert_eq!(prepared.filter, TextureFilter::Nearest);
        assert_eq!(prepared.sheet.clips.len(), 1);
        assert_eq!(prepared.sheet.clips[0].0, "walk");
        assert_eq!(prepared.sheet.clips[0].1.frame_indices, vec![0, 1, 2, 3]);
        assert_eq!(prepared.sheet.clips[0].1.fps, 8.0);
    }

    #[test]
    fn prepare_sheet_fails_before_any_texture_is_loaded() {
        // `load_sprite_sheet` allocates a handle only after `prepare_sheet`
        // succeeds, so every failure here is a load that leaves nothing
        // behind: a clip past the 8-cell sheet, no sidecar, no PNG to size
        // the grid.
        let past_the_grid = r#"SheetFile(version: 1, cell: (16, 16), clips: [("walk", (frames: [99], fps: 8.0))])"#;
        let cases = [
            (true, Some(past_the_grid), vec!["'walk'", "99"]),
            (true, None, vec!["deion.sheet.ron"]),
            (false, Some(SIDECAR), vec!["dimensions"]),
        ];

        for (png, sidecar, expected) in cases {
            let dir = asset_root(png, sidecar);

            let err = prepare_sheet(dir.path(), "deion.png").expect_err("a bad sheet fails validation");

            let message = err.to_string();
            for needle in expected {
                assert!(message.contains(needle), "png {png}, sidecar {sidecar:?}: expected {needle:?} in {message}");
            }
        }
    }

    #[test]
    fn dyeing_exchanges_colours_once_each_and_leaves_the_rest() {
        let (red, blue, green) = ([200, 0, 0], [0, 0, 200], [0, 200, 0]);
        let mut pixels = vec![200, 0, 0, 255, 0, 0, 200, 128, 200, 0, 1, 255, 200, 0, 0, 0];

        // Red becomes blue and blue green: a pixel already dyed is not dyed again.
        dye(&mut pixels, &[(red, blue), (blue, green)]);

        assert_eq!(pixels, vec![0, 0, 200, 255, 0, 200, 0, 128, 200, 0, 1, 255, 0, 0, 200, 0]);
    }

    #[test]
    fn clearing_the_cache_picks_up_an_edited_sidecar() {
        let dir = asset_root(true, Some(SIDECAR));
        let mut cache = SidecarCache::default();
        assert_eq!(cache.get(dir.path(), "deion.png").map(|p| p.sheet.grid.cols), Some(4));

        // One read per path per load: with the file gone the cached answer
        // survives, which a re-read could not.
        fs::remove_file(dir.path().join("deion.sheet.ron")).expect("remove sidecar");
        assert_eq!(cache.get(dir.path(), "deion.png").map(|p| p.sheet.grid.cols), Some(4));

        // The artist re-cut the sheet into 8px cells; the next load sees it.
        fs::write(
            dir.path().join("deion.sheet.ron"),
            r#"SheetFile(version: 1, cell: (8, 8), clips: [("walk", (frames: [0], fps: 8.0))])"#,
        )
        .expect("rewrite sidecar");
        cache.clear();

        let prepared = cache.get(dir.path(), "deion.png").expect("re-read");
        assert_eq!((prepared.sheet.grid.cols, prepared.sheet.grid.rows), (8, 4));
    }

    #[test]
    fn cache_falls_back_quietly_on_a_malformed_or_absent_sidecar() {
        // A half-saved file must not fail a scene load: warned once, cached
        // as absent. No sidecar is the ordinary case for a plain image, and
        // generated references (`#white`, `#solid:`) are never probed.
        let malformed = asset_root(true, Some("this is not RON at all"));
        let plain = asset_root(true, None);
        let mut cache = SidecarCache::default();

        assert!(cache.get(malformed.path(), "deion.png").is_none());
        assert!(cache.get(malformed.path(), "deion.png").is_none(), "cached as absent");
        assert!(cache.get(plain.path(), "deion.png").is_none());
        assert!(cache.get(plain.path(), "#white").is_none());
        assert!(cache.get(plain.path(), "#solid:FF00FF").is_none());
    }

    #[test]
    fn unreadable_sidecar_falls_back_and_is_cached_as_absent() {
        // A sidecar that exists but cannot be read (permissions, a directory
        // squatting on the path) is the warn-not-quiet branch: the read
        // fails with something other than NotFound. The warning itself is
        // not observable headless; what is, is that the load carries on
        // with the baked values and does not re-probe the path.
        let dir = asset_root(true, None);
        fs::create_dir(dir.path().join("deion.sheet.ron")).expect("directory at the sidecar path");
        let mut cache = SidecarCache::default();

        assert!(cache.get(dir.path(), "deion.png").is_none());

        // Cached as absent: a sidecar appearing afterwards is not seen until
        // the next scene load clears the cache.
        fs::remove_dir(dir.path().join("deion.sheet.ron")).expect("remove squatter");
        fs::write(dir.path().join("deion.sheet.ron"), SIDECAR).expect("write sidecar");
        assert!(cache.get(dir.path(), "deion.png").is_none());
        cache.clear();
        assert_eq!(cache.get(dir.path(), "deion.png").map(|p| p.sheet.grid.cols), Some(4));
    }

    #[test]
    fn sheet_components_bind_to_its_texture_grid_and_clips_without_playing() {
        // The documented Sprite Sheet Pattern's entry point: `sprite()` shows
        // the first cell of THIS texture, `animation()` carries the grid,
        // clips and sheet path, and nothing plays until the game or the
        // scene says so.
        let sheet = SpriteSheet {
            texture: TextureHandle { id: 7 },
            grid: common::SheetGrid::new(4, 2),
            clips: vec![("walk".to_string(), ecs::sprite_components::AnimationClip::new(vec![0, 1], 8.0))],
            path: "sprites/deion.png".to_string(),
        };

        let animation = sheet.animation();
        let sprite = sheet.sprite();

        assert_eq!(animation.sheet.as_deref(), Some("sprites/deion.png"));
        assert_eq!((animation.grid.cols, animation.grid.rows), (4, 2));
        assert!(animation.has_clip("walk"));
        assert!(!animation.playing);
        assert_eq!(sprite.texture_handle, 7);
        assert_eq!(sprite.tex_region, [0.0, 0.0, 0.25, 0.5]);
    }
}
