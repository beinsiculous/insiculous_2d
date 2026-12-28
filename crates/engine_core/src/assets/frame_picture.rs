//! One frame of a sheet as pixels, for a picture made without a renderer.

use std::path::Path;

use image::{imageops, RgbaImage};
use renderer::TextureFilter;

use super::sprite_sheet::{prepare_sheet, resolve_against};
use super::AssetError;
use crate::texture_ref::SheetData;

/// What two sheets must share for a game to swap one for the other.
#[derive(Clone, PartialEq)]
pub(crate) struct SheetLayout {
    sheet: SheetData,
    filter: TextureFilter,
    size: (u32, u32),
}

/// Cut out the first frame of `clip` from the sheet at `path`, whole cell and all, so pictures of
/// different looks line up. The layout says whether the sheet can stand in for another.
pub(crate) fn frame_picture(base_path: &Path, path: &str, clip: &str) -> Result<(RgbaImage, SheetLayout), AssetError> {
    let invalid = |reason: String| AssetError::InvalidData(format!("{path}: {reason}"));
    let prepared = prepare_sheet(base_path, path)?;
    let frame = *prepared
        .sheet
        .clips
        .iter()
        .find(|(name, _)| name == clip)
        .and_then(|(_, clip)| clip.frame_indices.first())
        .ok_or_else(|| invalid(format!("no clip named {clip}")))?;
    let pixels = match prepared.pixels {
        Some(master) => RgbaImage::from_raw(master.width, master.height, master.rgba)
            .ok_or_else(|| invalid("missing image pixels".to_owned()))?,
        None => {
            let bytes = common::vfs::read(&resolve_against(base_path, Path::new(path)))
                .map_err(|error| invalid(error.to_string()))?;
            image::load_from_memory(&bytes).map_err(|error| invalid(error.to_string()))?.into_rgba8()
        }
    };
    let region = prepared.sheet.grid.uv_rect(frame);
    let on_width = |fraction: f32| (fraction * pixels.width() as f32).round() as u32;
    let on_height = |fraction: f32| (fraction * pixels.height() as f32).round() as u32;
    let [left, top, width, height] = [on_width(region[0]), on_height(region[1]), on_width(region[2]), on_height(region[3])];
    let picture = imageops::crop_imm(&pixels, left, top, width, height).to_image();
    Ok((picture, SheetLayout { sheet: prepared.sheet, filter: prepared.filter, size: pixels.dimensions() }))
}

/// [`frame_picture`] for art that is laid over another sheet, with some of its colours exchanged as
/// `AssetManager::load_dyed_sheet` does.
pub(crate) fn dyed_frame(base_path: &Path, path: &str, clip: &str, dyes: &[([u8; 3], [u8; 3])]) -> Result<RgbaImage, AssetError> {
    let (mut picture, _) = frame_picture(base_path, path, clip)?;
    super::sprite_sheet::dye(&mut picture, dyes);
    Ok(picture)
}
