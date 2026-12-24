//! Texture loading and management system
//!
//! Provides comprehensive texture loading, caching, and management for the renderer.
//! Supports loading from files (PNG, JPEG, BMP, GIF) and raw RGBA data.

use std::sync::Arc;
use std::path::Path;
use std::collections::HashMap;
use wgpu::{Device, Queue, Sampler, TextureFormat, Extent3d};
use thiserror::Error;
use image::GenericImageView;

use crate::sprite_data::TextureResource;

/// Texture loading errors
#[derive(Debug, Clone, Error)]
pub enum TextureError {
    #[error("Failed to load image: {0}")]
    ImageLoadError(String),
    #[error("Invalid texture format")]
    InvalidFormat,
    #[error("Texture handle {0} is not loaded")]
    NotLoaded(u32),
    #[error("Texture too large: {width}x{height}, max: {max_dimension}")]
    TextureTooLarge { width: u32, height: u32, max_dimension: u32 },
}

/// Handle to a loaded texture
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[derive(Default)]
pub struct TextureHandle {
    pub id: u32,
}

impl TextureHandle {
    /// Reserved handle for the renderer's built-in 1x1 white texture.
    /// Sprites that want a flat color multiply their tint against it.
    /// [`TextureManager`] starts allocating real handles at 1 to keep this free.
    pub const WHITE: Self = Self { id: 0 };
}


/// Texture loading configuration
///
/// Note: mipmap generation is intentionally not offered. An earlier
/// `generate_mipmaps` flag allocated a mip chain but never filled it, so
/// minified sprites sampled uninitialized levels. Add it back only together
/// with actual mip generation.
#[derive(Debug, Clone)]
#[derive(Default)]
pub struct TextureLoadConfig {
    /// Texture format (None to auto-detect)
    pub format: Option<TextureFormat>,
    /// Sampler configuration
    pub sampler_config: SamplerConfig,
}


/// Sampler configuration
#[derive(Debug, Clone)]
pub struct SamplerConfig {
    pub address_mode_u: wgpu::AddressMode,
    pub address_mode_v: wgpu::AddressMode,
    pub address_mode_w: wgpu::AddressMode,
    pub mag_filter: wgpu::FilterMode,
    pub min_filter: wgpu::FilterMode,
    pub mipmap_filter: wgpu::MipmapFilterMode,
    pub lod_min_clamp: f32,
    pub lod_max_clamp: f32,
    pub compare: Option<wgpu::CompareFunction>,
    pub anisotropy_clamp: u16,
}

impl Default for SamplerConfig {
    fn default() -> Self {
        Self {
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            lod_min_clamp: 0.0,
            lod_max_clamp: f32::MAX,
            compare: None,
            anisotropy_clamp: 1,
        }
    }
}

impl SamplerConfig {
    /// Create a WGPU sampler from this configuration.
    ///
    /// This is the single place where samplers are created from config,
    /// eliminating duplicate sampler creation code across the crate.
    pub fn create_sampler(&self, device: &Device, label: Option<&str>) -> Sampler {
        device.create_sampler(&wgpu::SamplerDescriptor {
            label,
            address_mode_u: self.address_mode_u,
            address_mode_v: self.address_mode_v,
            address_mode_w: self.address_mode_w,
            mag_filter: self.mag_filter,
            min_filter: self.min_filter,
            mipmap_filter: self.mipmap_filter,
            lod_min_clamp: self.lod_min_clamp,
            lod_max_clamp: self.lod_max_clamp,
            compare: self.compare,
            anisotropy_clamp: self.anisotropy_clamp,
            ..Default::default()
        })
    }
}

/// The device and queue a texture upload needs. `None` in a headless manager:
/// handles are issued and validated exactly as on a GPU, and no texture is
/// created — a test that drives a game's update loop never renders.
struct GpuUpload {
    device: Arc<Device>,
    queue: Arc<Queue>,
}

/// These properties must survive a headless load as well as an upload.
#[derive(PartialEq)]
struct TextureInfo {
    size: (u32, u32),
    filters: (wgpu::FilterMode, wgpu::FilterMode, wgpu::MipmapFilterMode),
}

/// Texture manager for loading and caching textures
pub struct TextureManager {
    gpu: Option<GpuUpload>,
    textures: HashMap<TextureHandle, TextureResource>,
    live: HashMap<TextureHandle, TextureInfo>,
    next_handle: u32,
    max_texture_dimension: u32,
}

impl TextureManager {
    /// Create a new texture manager
    pub fn new(device: Arc<Device>, queue: Arc<Queue>) -> Self {
        let max_texture_dimension = device.limits().max_texture_dimension_2d;
        
        Self {
            gpu: Some(GpuUpload { device, queue }),
            textures: HashMap::new(),
            live: HashMap::new(),
            next_handle: TextureHandle::WHITE.id + 1, // 0 is reserved for the white texture
            max_texture_dimension,
        }
    }

    /// A texture manager with no GPU: every load decodes and validates its
    /// image and issues a handle, and no texture is created, so
    /// [`get_texture`](Self::get_texture) is `None` while
    /// [`has_texture`](Self::has_texture), [`texture_size`](Self::texture_size),
    /// [`texture_handles`](Self::texture_handles)
    /// and [`texture_count`](Self::texture_count) answer as on a device.
    ///
    /// The size limit is wgpu's default (8192), not an adapter's. A real
    /// adapter may report less, so an image near that limit can load here
    /// and fail on a device; accepted while every shipped sheet is a few
    /// hundred pixels at most.
    #[cfg(any(test, feature = "test-support"))]
    pub fn headless() -> Self {
        Self {
            gpu: None,
            textures: HashMap::new(),
            live: HashMap::new(),
            next_handle: TextureHandle::WHITE.id + 1,
            max_texture_dimension: wgpu::Limits::default().max_texture_dimension_2d,
        }
    }

    /// Load a texture from a file path
    ///
    /// Supports PNG, JPEG, BMP, and GIF formats. The image is automatically
    /// converted to RGBA format for GPU upload.
    ///
    /// # Example
    /// ```no_run
    /// # use renderer::{TextureManager, TextureLoadConfig, TextureError};
    /// # fn load(texture_manager: &mut TextureManager) -> Result<(), TextureError> {
    /// let handle = texture_manager.load_texture("assets/player.png", TextureLoadConfig::default())?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn load_texture<P: AsRef<Path>>(
        &mut self,
        path: P,
        config: TextureLoadConfig,
    ) -> Result<TextureHandle, TextureError> {
        let path = path.as_ref();

        log::info!("Loading texture from path: {:?}", path);

        // Load the image through the VFS seam so wasm can serve it from the
        // boot-populated map with the same synchronous call shape.
        let bytes = common::vfs::read(path).map_err(|e| {
            TextureError::ImageLoadError(format!("Failed to load {:?}: {}", path, e))
        })?;
        let image = image::load_from_memory(&bytes).map_err(|e| {
            TextureError::ImageLoadError(format!("Failed to load {:?}: {}", path, e))
        })?;

        let (width, height) = image.dimensions();
        let rgba = image.to_rgba8();
        let handle = self.insert_rgba(width, height, rgba.as_raw(), config)?;
        log::info!("Loaded texture {:?}: {}x{} (handle {})", path, width, height, handle.id);
        Ok(handle)
    }

    /// Load a texture from raw bytes (file contents)
    ///
    /// Useful for loading textures from embedded assets or network resources.
    pub fn load_texture_from_bytes(
        &mut self,
        bytes: &[u8],
        config: TextureLoadConfig,
    ) -> Result<TextureHandle, TextureError> {
        let image = image::load_from_memory(bytes).map_err(|e| {
            TextureError::ImageLoadError(format!("Failed to decode image: {}", e))
        })?;

        let (width, height) = image.dimensions();
        let rgba = image.to_rgba8();
        let handle = self.insert_rgba(width, height, rgba.as_raw(), config)?;
        log::info!("Loaded texture from bytes: {}x{} (handle {})", width, height, handle.id);
        Ok(handle)
    }

    fn insert_rgba(
        &mut self,
        width: u32,
        height: u32,
        data: &[u8],
        config: TextureLoadConfig,
    ) -> Result<TextureHandle, TextureError> {
        self.validate_rgba(width, height, data)?;
        let handle = TextureHandle { id: self.next_handle };
        self.next_handle += 1;
        if let Some(gpu) = &self.gpu {
            let format = config.format.unwrap_or(TextureFormat::Rgba8UnormSrgb);
            let sampler = config.sampler_config.create_sampler(&gpu.device, Some("Texture Sampler"));
            let texture = Self::create_texture_from_rgba(gpu, width, height, data, format, sampler);
            self.textures.insert(handle, texture);
        }
        let sampling = config.sampler_config;
        self.live.insert(handle, TextureInfo {
            size: (width, height),
            filters: (sampling.mag_filter, sampling.min_filter, sampling.mipmap_filter),
        });
        Ok(handle)
    }

    fn validate_rgba(&self, width: u32, height: u32, data: &[u8]) -> Result<(), TextureError> {
        if width > self.max_texture_dimension || height > self.max_texture_dimension {
            return Err(TextureError::TextureTooLarge {
                width,
                height,
                max_dimension: self.max_texture_dimension,
            });
        }

        // Dimensions first, so an oversized image reports TextureTooLarge even
        // when its buffer is also the wrong length (or would overflow the count).
        let byte_count = checked_rgba_byte_count(width, height)?;
        if width == 0 || height == 0 || data.len() != byte_count {
            return Err(TextureError::InvalidFormat);
        }
        Ok(())
    }

    /// Replace a loaded texture's pixels, preserving the handle, format, and sampler.
    /// Returns whether the texture view changed and needs a new bind group.
    pub fn replace_rgba(
        &mut self,
        handle: TextureHandle,
        width: u32,
        height: u32,
        data: &[u8],
    ) -> Result<bool, TextureError> {
        self.validate_rgba(width, height, data)?;
        let info = self.live.get_mut(&handle).ok_or(TextureError::NotLoaded(handle.id))?;
        info.size = (width, height);
        let Some(gpu) = &self.gpu else { return Ok(false) };
        let resource = self.textures.get_mut(&handle).ok_or(TextureError::NotLoaded(handle.id))?;
        if (width, height) == (resource.width, resource.height) {
            Self::write_rgba(&gpu.queue, &resource.texture, data);
            return Ok(false);
        }
        *resource = Self::create_texture_from_rgba(
            gpu, width, height, data, resource.texture.format(), resource.sampler.clone(),
        );
        Ok(true)
    }
}

/// Validate and compute the expected RGBA byte count for a `width x height` texture,
/// returning `Err(TextureError::InvalidFormat)` on multiplication or `usize` overflow.
fn checked_rgba_byte_count(width: u32, height: u32) -> Result<usize, TextureError> {
    width
        .checked_mul(height)
        .and_then(|p| p.checked_mul(4))
        .and_then(|b| usize::try_from(b).ok())
        .ok_or(TextureError::InvalidFormat)
}

impl TextureManager {
    /// The largest width or height this manager can upload.
    pub fn max_texture_dimension(&self) -> u32 {
        self.max_texture_dimension
    }

    /// Load a texture from raw RGBA data
    pub fn load_texture_from_rgba(
        &mut self,
        width: u32,
        height: u32,
        data: &[u8],
        config: TextureLoadConfig,
    ) -> Result<TextureHandle, TextureError> {
        if width == 0 || height == 0 {
            return Err(TextureError::InvalidFormat);
        }
        self.insert_rgba(width, height, data, config)
    }

    /// Create a solid color texture
    pub fn create_solid_color(
        &mut self,
        width: u32,
        height: u32,
        color: [u8; 4],
    ) -> Result<TextureHandle, TextureError> {
        let byte_count = checked_rgba_byte_count(width, height)?;
        let data = vec![color; byte_count / 4];
        self.load_texture_from_rgba(width, height, bytemuck::cast_slice(&data), TextureLoadConfig::default())
    }

    /// Create a checkerboard pattern texture
    pub fn create_checkerboard(
        &mut self,
        width: u32,
        height: u32,
        color1: [u8; 4],
        color2: [u8; 4],
        check_size: u32,
    ) -> Result<TextureHandle, TextureError> {
        let byte_count = checked_rgba_byte_count(width, height)?;
        let mut data = Vec::with_capacity(byte_count);
        
        for y in 0..height {
            for x in 0..width {
                let check_x = (x / check_size) % 2;
                let check_y = (y / check_size) % 2;
                let color = if (check_x + check_y).is_multiple_of(2) { color1 } else { color2 };
                data.extend_from_slice(&color);
            }
        }

        self.load_texture_from_rgba(width, height, &data, TextureLoadConfig::default())
    }

    /// Get a texture by handle
    pub fn get_texture(&self, handle: TextureHandle) -> Option<&TextureResource> {
        self.textures.get(&handle)
    }

    /// Remove a texture
    pub fn remove_texture(&mut self, handle: TextureHandle) -> bool {
        self.textures.remove(&handle);
        self.live.remove(&handle).is_some()
    }

    /// Check if a texture exists
    pub fn has_texture(&self, handle: TextureHandle) -> bool {
        self.live.contains_key(&handle)
    }

    /// The width and height in pixels of a loaded texture, on a device or without one.
    pub fn texture_size(&self, handle: TextureHandle) -> Option<(u32, u32)> {
        self.live.get(&handle).map(|info| info.size)
    }

    /// Whether two loaded textures have the same dimensions and sampling filters.
    pub fn same_size_and_filters(&self, first: TextureHandle, second: TextureHandle) -> bool {
        self.live.get(&first).is_some_and(|info| self.live.get(&second) == Some(info))
    }

    /// Get all texture handles
    pub fn texture_handles(&self) -> Vec<TextureHandle> {
        self.live.keys().copied().collect()
    }

    /// Get texture count
    pub fn texture_count(&self) -> usize {
        self.live.len()
    }

    /// Get all textures as a reference to the internal HashMap
    ///
    /// Useful for passing texture resources to the renderer for sprite rendering.
    pub fn textures(&self) -> &HashMap<TextureHandle, TextureResource> {
        &self.textures
    }

    /// Create texture from RGBA data using write_texture directly with simplified layout
    fn create_texture_from_rgba(
        gpu: &GpuUpload,
        width: u32,
        height: u32,
        data: &[u8],
        format: TextureFormat,
        sampler: Sampler,
    ) -> TextureResource {
        // Not `Send` on wasm, where the build is single-threaded; `Renderer` has the reason in full.
        #[allow(clippy::arc_with_non_send_sync)]
        let texture = Arc::new(gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Dynamic Texture"),
            size: Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        }));

        Self::write_rgba(&gpu.queue, &texture, data);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        TextureResource { texture, view, sampler, width, height }
    }

    fn write_rgba(queue: &Queue, texture: &wgpu::Texture, data: &[u8]) {
        queue.write_texture(
            texture.as_image_copy(),
            data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(texture.width() * 4),
                rows_per_image: None,
            },
            texture.size(),
        );

    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_comparison_survives_replacement_and_rejects_missing_handles() {
        let mut manager = TextureManager::headless();
        let first = manager.create_solid_color(1, 1, [255; 4]).unwrap();
        let second = manager.create_solid_color(1, 1, [0; 4]).unwrap();
        let config = TextureLoadConfig {
            sampler_config: crate::TextureFilter::Nearest.into(),
            ..Default::default()
        };
        let crisp = manager.load_texture_from_rgba(2, 1, &[0; 8], config).unwrap();
        assert!(manager.same_size_and_filters(first, second));
        manager.replace_rgba(crisp, 1, 1, &[0; 4]).unwrap();
        assert!(!manager.same_size_and_filters(first, crisp));
        manager.remove_texture(first);
        manager.remove_texture(second);
        assert!(!manager.same_size_and_filters(first, second));
    }

    #[test]
    fn headless_dimensions_follow_successful_replacement_and_removal() {
        let mut manager = TextureManager::headless();
        let handle = manager.create_solid_color(1, 2, [255; 4]).unwrap();
        assert_eq!(manager.texture_size(handle), Some((1, 2)));
        assert!(manager.replace_rgba(handle, 2, 1, &[]).is_err());
        assert_eq!(manager.texture_size(handle), Some((1, 2)));
        assert!(!manager.replace_rgba(handle, 2, 1, &[0; 8]).unwrap());
        assert_eq!(manager.texture_size(handle), Some((2, 1)));
        assert!(manager.remove_texture(handle));
        assert_eq!(manager.texture_size(handle), None);
    }

    /// `Sprite::default()` carries `TextureHandle::default()`; it must be the
    /// built-in white so a flat-colour sprite renders its tint instead of
    /// sampling nothing.
    #[test]
    fn test_default_handle_is_the_reserved_white_texture() {
        assert_eq!(TextureHandle::default(), TextureHandle::WHITE);
    }

    /// The error a game author sees names the file, the size and the limit,
    /// not just the variant.
    #[test]
    fn test_texture_errors_carry_their_operands_in_the_message() {
        let load = TextureError::ImageLoadError("Failed to load \"missing.png\": no such file".into());
        let too_large = TextureError::TextureTooLarge { width: 10000, height: 4096, max_dimension: 8192 };

        assert_eq!(
            load.to_string(),
            "Failed to load image: Failed to load \"missing.png\": no such file"
        );
        assert_eq!(too_large.to_string(), "Texture too large: 10000x4096, max: 8192");
        assert_eq!(TextureError::InvalidFormat.to_string(), "Invalid texture format");
    }
}
