//! WGPU renderer for the insiculous_2d game engine.
//!
//! This crate provides a simple renderer using WGPU.

use std::sync::Arc;
use winit::window::Window;

pub mod bloom;
pub mod camera_binding;
pub mod device_status;
mod error;
pub mod line_pipeline;
pub(crate) mod pipeline_builder;
pub mod render_targets;
mod renderer;
pub mod scissor;
pub mod sprite;
pub mod sprite_data;
pub mod texture;
pub mod texture_filter;
pub mod tonemap;
mod unfinished_frames;
mod white_texture;
mod window;
pub mod world_passes;

#[cfg(test)]
mod test_support;

pub mod prelude;

// Re-export wgpu for use by dependent crates
pub use wgpu;

// Re-export for convenience
pub use camera_binding::CameraBinding;
pub use device_status::DeviceLossLatch;
pub use error::*;
pub use renderer::*;
pub use scissor::PassScissor;
pub use sprite_data::*;
pub use window::*;

// Selective re-exports to avoid conflicts
// TextureHandle is the canonical definition in texture.rs
pub use sprite::{Sprite, SpriteBatch, SpriteBatcher, SpritePipeline, SpriteShape};
pub use texture::{TextureManager, TextureLoadConfig, SamplerConfig, TextureError, TextureHandle};
pub use texture_filter::TextureFilter;

/// Simplified renderer initialization - no tokio required
pub async fn init(window: Arc<Window>) -> Result<Renderer, RendererError> {
    init_with_config(window, RendererConfig::default()).await
}

/// Renderer initialization with explicit configuration (vsync, etc.)
pub async fn init_with_config(window: Arc<Window>, config: RendererConfig) -> Result<Renderer, RendererError> {
    log::info!("Initializing renderer (vsync: {})", config.vsync);
    Renderer::with_config(window, config).await
}
#[cfg(test)]
mod shader_tests {
    use wgpu::naga;

    /// Every shader parses and validates, which otherwise only a device would say.
    #[test]
    fn test_every_shader_is_valid_wgsl() {
        for (name, source) in [
            ("bloom_blur", include_str!("shaders/bloom_blur.wgsl")),
            ("bloom_composite", include_str!("shaders/bloom_composite.wgsl")),
            ("bloom_extract", include_str!("shaders/bloom_extract.wgsl")),
            ("line", include_str!("shaders/line.wgsl")),
            ("sprite_instanced", include_str!("shaders/sprite_instanced.wgsl")),
        ] {
            let module = naga::front::wgsl::parse_str(source)
                .unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(source)));
            naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
                .validate(&module)
                .unwrap_or_else(|error| panic!("{name}: {error:?}"));
        }
    }
}
