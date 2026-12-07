//! Decode the single-frame images used for startup cards, title art, and window icons.

use std::path::Path;

use common::{asset_path::is_aseprite_path, vfs, Color};
use image::RgbaImage;
use renderer::TextureFilter;

use super::sprite_sheet::{prepare_master, resolve_against};
use super::{AssetError, AssetManager, ImageBackdrop};

pub(crate) fn read_presentation_image(path: &Path) -> Result<RgbaImage, AssetError> {
    if is_aseprite_path(path) {
        let label = path.to_string_lossy();
        let limit = renderer::wgpu::Limits::default().max_texture_dimension_2d;
        let prepared = prepare_master(Path::new(""), &label, limit)?;
        if prepared.cell_count != 1 {
            return Err(AssetError::InvalidData(format!("{label}: presentation art requires a single frame")));
        }
        return prepared.pixels
            .and_then(|pixels| RgbaImage::from_raw(pixels.width, pixels.height, pixels.rgba))
            .ok_or_else(|| AssetError::InvalidData(format!("{label}: missing image pixels")));
    }

    let bytes = vfs::read(path).map_err(|error| AssetError::NotFound(format!("{}: {error}", path.display())))?;
    image::load_from_memory(&bytes).map(image::DynamicImage::into_rgba8)
        .map_err(|error| AssetError::InvalidData(format!("{}: {error}", path.display())))
}

impl AssetManager {
    /// Read the size, corner colour, and last content row of a single-frame image.
    /// A loaded texture keeps no CPU pixels, so the source is decoded through the VFS.
    pub fn image_backdrop<P: AsRef<Path>>(&self, path: P) -> Option<ImageBackdrop> {
        let full_path = resolve_against(Path::new(&self.config.base_path), path.as_ref());
        let rgba = read_presentation_image(&full_path)
            .inspect_err(|error| log::warn!("Cannot read the image at {full_path:?}: {error}")).ok()?;
        let corner = rgba.get_pixel_checked(0, 0)?;
        let content_bottom = (0..rgba.height()).rev()
            .find(|&row| (0..rgba.width()).any(|column| rgba.get_pixel(column, row) != corner));
        let [red, green, blue, alpha] = corner.0;
        Some(ImageBackdrop {
            size: glam::UVec2::new(rgba.width(), rgba.height()),
            corner: Color::from_rgba8(red, green, blue, alpha),
            content_bottom,
        })
    }

    /// Load the texture for presentation art after its single-frame backdrop has validated.
    pub(crate) fn load_presentation_texture(&mut self, path: &str) -> Result<renderer::TextureHandle, AssetError> {
        if is_aseprite_path(Path::new(path)) {
            self.load_master(path).map(|(texture, _)| texture)
        } else {
            self.load_texture_filtered(path, TextureFilter::Nearest)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presentation_images_decode_a_single_master_frame_and_refuse_an_atlas() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/aseprite");
        let master = fixtures.join("ref_rgba_blend.aseprite");
        let png = fixtures.join("ref_rgba_blend.png");
        assert_eq!(read_presentation_image(&master).unwrap(), read_presentation_image(&png).unwrap());
        let error = read_presentation_image(&fixtures.join("two_layers.aseprite")).unwrap_err();
        assert!(error.to_string().contains("requires a single frame"));
    }
}
