//! WGPU renderer implementation managing surface configuration, passes, and device lifecycle.

#[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
mod capture;
#[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
pub use capture::CapturedFrame;

use std::sync::Arc;
use wgpu::{
    Adapter, CurrentSurfaceTexture, Device, Queue, Surface, SurfaceConfiguration, TextureFormat, TextureUsages,
};
use winit::window::Window;

use crate::bloom::{BloomConfig, BloomPipeline};
use crate::error::RendererError;
use crate::camera_binding::CameraBinding;
use crate::line_pipeline::{LinePipeline, LineVertex};
use crate::render_targets::RenderTargets;
use crate::scissor::PassScissor;
use crate::world_passes::{plan_world_passes, WorldPass};

/// Configuration for creating a [`Renderer`].
///
/// Games normally set these through `GameConfig` in `engine_core`; this
/// struct is the renderer-level surface for embedders that drive the
/// renderer directly.
#[derive(Debug, Clone)]
pub struct RendererConfig {
    /// Present frames with vsync (`PresentMode::Fifo` — never tears, capped
    /// at the display refresh rate). `false` selects `AutoNoVsync` for the
    /// lowest latency the platform offers.
    pub vsync: bool,
}

impl Default for RendererConfig {
    fn default() -> Self {
        Self { vsync: true }
    }
}

/// The main renderer struct - now with proper lifetime management
pub struct Renderer {
    window: Arc<Window>,
    /// Kept alive for the surface's whole life: on the WebGPU backend
    /// (Chromium's Dawn) dropping the instance invalidates presentation
    /// silently — frames submit without errors but never reach the canvas.
    _instance: wgpu::Instance,
    surface: Surface<'static>, // 'static is safe because we control the lifetime
    adapter: Adapter,
    device: Arc<Device>,
    queue: Arc<Queue>,
    #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
    capture: Option<std::sync::mpsc::Sender<CapturedFrame>>,
    config: SurfaceConfiguration,
    clear_color: wgpu::Color,
    /// White texture resource for colored sprites (multiply by white instead of transparent black)
    white_texture: Option<crate::sprite_data::TextureResource>,
    /// HDR color + depth + bloom ping-pong textures.
    render_targets: RenderTargets,
    /// Bloom post-processing pipeline (extract -> blur -> composite).
    bloom_pipeline: BloomPipeline,
    /// Runtime-tunable bloom knobs.
    bloom_config: BloomConfig,
    /// Pipeline + buffers for line-list geometry (e.g. the spring-mass grid).
    line_pipeline: LinePipeline,
    /// The one camera uniform, bound by every pipeline and uploaded once a frame.
    camera_binding: CameraBinding,
    /// Number of over-sprites line vertices uploaded by the most recent
    /// `set_lines` call. Reset to 0 when no lines are drawn this frame.
    line_vertex_count: u32,
    /// Number of behind-sprites line vertices (a grid drawn under the art).
    behind_line_vertex_count: u32,
    /// Per-frame scissor bounding the game-world passes (sprites, lines,
    /// bloom composite) in physical surface pixels. `None` = full surface
    /// (the default; shipped games never set it). A zero-size rect draws no
    /// game world at all (the editor's "scene panel hidden" case). Set every
    /// frame via [`set_viewport_scissor`](Self::set_viewport_scissor);
    /// the UI pass is never affected.
    viewport_scissor: Option<[u32; 4]>,
    /// One-way flag set by wgpu's device-lost callback. Every queue/surface
    /// touchpoint checks it first — submitting to a dead queue is what
    /// crashed Firefox's parent-process WebGPU (its wgpu-core panics on the
    /// reclaimed queue id).
    device_lost: crate::device_status::DeviceLossLatch,
    /// Holds the web loop to a GPU slower than the frame rate; stays empty natively.
    unfinished_frames: crate::unfinished_frames::UnfinishedFrames,
    presented_last_frame: bool,
    /// Set when a zero-size resize request was skipped: the next non-zero
    /// resize must reconfigure even at an unchanged size (hidden-canvas
    /// round trip on the web).
    pending_reconfigure: bool,
}

impl Renderer {
    /// Create a new renderer with an existing window and default configuration
    pub async fn new(window: Arc<Window>) -> Result<Self, RendererError> {
        Self::with_config(window, RendererConfig::default()).await
    }

    /// Create a new renderer with an existing window
    ///
    /// This method properly manages the surface lifetime by:
    /// 1. Creating the instance and surface first
    /// 2. The surface gets `'static` lifetime because `Arc<Window>` is `'static`
    /// 3. wgpu supports `Arc<Window>` -> `Surface<'static>` conversion
    pub async fn with_config(window: Arc<Window>, renderer_config: RendererConfig) -> Result<Self, RendererError> {
        // The instance needs the window's display: without it, a Wayland machine that has
        // OpenGL but no Vulkan finds no adapter that can present to the window.
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(Box::new(window.clone())));

        // Create a surface with 'static lifetime
        // Arc<Window> implements Into<SurfaceTarget<'static>> because Arc<T> is 'static when T: 'static
        // This is safe and doesn't require unsafe code
        let surface: Surface<'static> = instance
            .create_surface(window.clone())
            .map_err(|e| RendererError::SurfaceCreationError(e.to_string()))?;

        // Get adapter
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::default(),
                force_fallback_adapter: false,
                compatible_surface: Some(&surface),
                apply_limit_buckets: false,
            })
            .await
            .map_err(|_e| RendererError::AdapterCreationError("No suitable adapter found".to_string()))?;

        // Create device and queue
        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("Primary device"),
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::default(),
                    default_queue: Default::default(),
                    experimental_features: Default::default(),
                    memory_hints: Default::default(),
                    trace: Default::default(),
                },
            )
            .await
            .map_err(|e| RendererError::DeviceCreationError(e.to_string()))?;

        // Device-loss fail-stop: the callback (real on both the native
        // wgpu-core and browser webgpu backends — on the web it hooks the JS
        // `device.lost` promise) sets a one-way latch that every render-path
        // entry point checks before touching the queue or surface. Paths
        // outside the render loop (glyph-cache uploads, asset loads) stay
        // unguarded on purpose: the frame loop halts one frame after the
        // latch sets, so they can run at most once against a dead device —
        // accepted over threading the latch through AssetManager.
        let device_lost = crate::device_status::DeviceLossLatch::new();
        let loss_latch = device_lost.clone();
        device.set_device_lost_callback(move |reason, message| {
            log::error!("GPU device lost ({reason:?}): {message}");
            loss_latch.mark_lost();
        });
        // Log uncaptured errors instead of wgpu's native panic-by-default: a
        // dying device emits a storm of errors between loss and fail-stop,
        // and panicking on the first would preempt the clean shutdown path.
        // Validation errors are NOT device loss — never set the latch here.
        // Debug native builds keep the fail-fast signal for real bugs.
        device.on_uncaptured_error(std::sync::Arc::new(|e: wgpu::Error| {
            log::error!("Uncaptured wgpu error: {e}");
            #[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
            if matches!(e, wgpu::Error::Validation { .. }) {
                panic!("wgpu validation error (debug build): {e}");
            }
        }));

        // Configure surface. The bloom composite pass writes the final tonemapped
        // color and relies on the GPU's automatic linear -> sRGB conversion when
        // writing to an sRGB swapchain, so we prefer an sRGB surface format.
        // Clamp to 1x1: a zero-size surface is a wgpu validation error. On
        // the web the adopted canvas can report 0 until its first layout —
        // the real size arrives via resize() right after adoption.
        let mut size = window.inner_size();
        size.width = size.width.max(1);
        size.height = size.height.max(1);
        let surface_caps = surface.get_capabilities(&adapter);
        let format = surface_caps
            .formats
            .iter()
            .copied()
            .find(|f| f.has_srgb_suffix())
            .unwrap_or(surface_caps.formats[0]);

        let usage = TextureUsages::RENDER_ATTACHMENT;
        #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
        let usage = usage | (surface_caps.usages & TextureUsages::COPY_SRC);
        let config = SurfaceConfiguration {
            usage,
            format,
            width: size.width,
            height: size.height,
            present_mode: if renderer_config.vsync {
                wgpu::PresentMode::Fifo
            } else {
                wgpu::PresentMode::AutoNoVsync
            },
            // Prefer an opaque surface: on the web, `Auto` can resolve to
            // premultiplied alpha and any pass writing alpha < 1 turns the
            // canvas transparent (a "black" page with zero errors). Native
            // swapchains ignore alpha, so this changes nothing there.
            alpha_mode: if surface_caps
                .alpha_modes
                .contains(&wgpu::CompositeAlphaMode::Opaque)
            {
                wgpu::CompositeAlphaMode::Opaque
            } else {
                wgpu::CompositeAlphaMode::Auto
            },
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
            color_space: wgpu::SurfaceColorSpace::Auto,
        };

        log::info!(
            "surface config: {}x{} format {:?} alpha {:?} (caps: formats {:?}, alpha {:?})",
            config.width, config.height, config.format, config.alpha_mode,
            surface_caps.formats, surface_caps.alpha_modes
        );

        // Configure the surface before moving it
        surface.configure(&device, &config);

        // Now we can safely create the renderer with 'static surface
        // This is safe because:
        // 1. The surface is tied to the window (Arc<Window>)
        // 2. The window outlives the renderer
        // 3. We control the renderer's lifetime through the game runner
        
        // Wrap device and queue in Arc for sharing. On wasm `Device` is not
        // `Send`, which trips `arc_with_non_send_sync` — but these Arcs are
        // public API (`device()`/`queue()` feed engine_core's RenderManager
        // and AssetManager across 4+ signatures), the web build is
        // single-threaded, and unwinding the Arc there isn't worth one
        // wasm-only lint.
        #[allow(clippy::arc_with_non_send_sync)]
        let device = Arc::new(device);
        let queue = Arc::new(queue);

        // Create white texture for colored sprites
        let white_texture = crate::white_texture::create_white_texture_resource(&device, &queue);

        // Build offscreen targets + post-processing pipelines sized to the initial window.
        let render_targets = RenderTargets::new(&device, size.width, size.height);
        let bloom_pipeline = BloomPipeline::new(&device, format);
        let bloom_config = BloomConfig::default();
        let camera_binding = CameraBinding::new(&device);
        let line_pipeline = LinePipeline::new(&device, &camera_binding, LinePipeline::DEFAULT_CAPACITY);

        Ok(Self {
            window,
            _instance: instance,
            surface,
            adapter,
            device,
            queue,
            #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
            capture: None,
            config,
            clear_color: wgpu::Color {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            white_texture: Some(white_texture),
            render_targets,
            bloom_pipeline,
            bloom_config,
            line_pipeline,
            camera_binding,
            line_vertex_count: 0,
            behind_line_vertex_count: 0,
            viewport_scissor: None,
            device_lost,
            unfinished_frames: Default::default(),
            presented_last_frame: false,
            pending_reconfigure: false,
        })
    }

    /// Read-only view of the bloom tunables.
    pub fn bloom_config(&self) -> &BloomConfig {
        &self.bloom_config
    }

    /// Mutable access to the bloom tunables (threshold, intensity, etc.).
    pub fn bloom_config_mut(&mut self) -> &mut BloomConfig {
        &mut self.bloom_config
    }

    /// Upload line vertices for the next render, in two layers. Pairs of
    /// vertices form line segments. Everything draws into the HDR target
    /// before bloom, so emissive lines bloom; `over` draws after the sprites
    /// (the game's own lines and the collider overlay), `behind` before them
    /// (a grid under opaque art).
    ///
    /// Call every frame — vertices are not retained across frames; an empty
    /// slice (or no call at all) means that layer renders nothing.
    pub fn set_lines(&mut self, over: &[LineVertex], behind: &[LineVertex]) {
        // A frame that will be left out must not queue its lines either.
        if self.device_lost.is_lost() || self.unfinished_frames.at_limit() {
            self.line_vertex_count = 0;
            self.behind_line_vertex_count = 0;
            return;
        }
        self.line_vertex_count = over.len() as u32;
        self.behind_line_vertex_count = behind.len() as u32;
        self.line_pipeline.upload_vertices(&self.queue, over);
        self.line_pipeline.upload_behind_vertices(&self.queue, behind);
    }

    /// The camera uniform a sprite pipeline is built to bind.
    pub fn camera_binding(&self) -> &CameraBinding {
        &self.camera_binding
    }

    /// Set the clear color
    pub fn set_clear_color(&mut self, r: f64, g: f64, b: f64, a: f64) {
        self.clear_color = wgpu::Color { r, g, b, a };
    }

    /// Bound the game-world passes (sprites, lines, bloom composite) to a
    /// scissor rect in physical surface pixels. `None` restores full-surface
    /// rendering; a zero-size rect draws no game world. Call every frame —
    /// like [`set_lines`](Self::set_lines), the value is per-frame state.
    pub fn set_viewport_scissor(&mut self, scissor: Option<[u32; 4]>) {
        self.viewport_scissor = scissor;
    }

    /// Acquire the current surface texture for rendering.
    ///
    /// Returns:
    /// - `Ok(Some(frame))` - Successfully acquired frame, proceed with rendering
    /// - `Ok(None)` - Transient error, skip this frame
    /// - `Err(_)` - Fatal or recoverable error that needs handling
    fn acquire_frame(&self) -> Result<Option<wgpu::SurfaceTexture>, RendererError> {
        if self.device_lost.is_lost() {
            return Err(RendererError::DeviceLost);
        }
        match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(frame) | CurrentSurfaceTexture::Suboptimal(frame) => Ok(Some(frame)),
            CurrentSurfaceTexture::Lost => {
                // Surface was lost, return error so caller can recreate it
                Err(RendererError::SurfaceError("Surface lost".to_string()))
            }
            // A covered or minimized window stays that way for many frames; it is not a fault.
            CurrentSurfaceTexture::Occluded => Ok(None),
            // A validation error has already gone to the uncaptured-error handler.
            skipped @ (CurrentSurfaceTexture::Timeout
            | CurrentSurfaceTexture::Outdated
            | CurrentSurfaceTexture::Validation) => {
                log::warn!("Surface error: {:?}, skipping frame", skipped);
                Ok(None)
            }
        }
    }

    /// Whether the last sprite render actually presented a frame. A skipped
    /// frame can succeed while the previously drawn pixels remain on screen.
    pub fn presented_last_frame(&self) -> bool {
        self.presented_last_frame
    }

    /// Render a frame with a sprite pipeline
    pub fn render_with_sprites(
        &mut self,
        sprite_pipeline: &mut crate::sprite::SpritePipeline,
        ui_pipeline: &mut crate::sprite::SpritePipeline,
        camera: &crate::sprite_data::Camera,
        texture_resources: &std::collections::HashMap<crate::texture::TextureHandle, crate::sprite_data::TextureResource>,
        sprite_batches: &[&crate::sprite::SpriteBatch],
        ui_batches: &[&crate::sprite::SpriteBatch],
    ) -> Result<(), RendererError> {
        self.presented_last_frame = false;
        #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
        let capture = self.capture.take();
        // A lost device must fail before prepare_sprites' write_buffer calls
        // — those are exactly the queue traffic that panics Firefox's
        // parent-process wgpu once its queue id is reclaimed.
        if self.device_lost.is_lost() {
            return Err(RendererError::DeviceLost);
        }
        // The game has already run this frame: only its picture is left out.
        if self.unfinished_frames.at_limit() {
            return Ok(());
        }

        // Make sure the built-in white texture (for flat-colored sprites) has
        // a cached bind group. Cheap no-op after the first frame — no need to
        // clone the caller's texture map just to splice it in.
        if let Some(white_texture) = &self.white_texture {
            sprite_pipeline.cache_texture_bind_group(crate::texture::TextureHandle::WHITE, white_texture);
            ui_pipeline.cache_texture_bind_group(crate::texture::TextureHandle::WHITE, white_texture);
        }

        sprite_pipeline.prepare_sprites(&self.queue, sprite_batches);
        ui_pipeline.prepare_sprites(&self.queue, ui_batches);

        let frame = match self.acquire_frame()? {
            Some(frame) => frame,
            None => return Ok(()),
        };

        let swapchain_view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Render Encoder"),
            });

        self.camera_binding.update(&self.queue, camera);

        // Viewport scissor bounds every game-world pass; the UI pass is
        // exempt (its chrome must fill the window) but honors per-batch
        // clip rects.
        let viewport_scissor = self.viewport_scissor;

        let scissor = PassScissor::resolve(viewport_scissor, (self.render_targets.width(), self.render_targets.height()));
        let plan = plan_world_passes(scissor, self.line_vertex_count);

        // Pass 1: behind-sprites lines, which own this frame's clear of the
        // HDR color and depth. Encoded even when empty — see the plan.
        if plan.runs(WorldPass::BehindLines) {
            self.line_pipeline.draw_behind(
                &mut encoder,
                &self.render_targets,
                self.behind_line_vertex_count,
                viewport_scissor,
                self.clear_color,
            );
        }

        // Pass 2: sprites -> the cleared HDR color (+ depth).
        if plan.runs(WorldPass::Sprites) {
            sprite_pipeline.draw(
                &mut encoder,
                texture_resources,
                sprite_batches,
                &self.render_targets,
                viewport_scissor,
            );
        }

        // Pass 3: over-sprites lines (the game's own lines, the collider
        // overlay) on top of the sprites. Skipped with no vertices to draw.
        if plan.runs(WorldPass::OverLines) {
            self.line_pipeline.draw(
                &mut encoder,
                &self.render_targets,
                self.line_vertex_count,
                viewport_scissor,
            );
        }

        // Pass 3..N: bloom (extract -> blur -> composite to swapchain).
        self.bloom_pipeline.run(
            &self.device,
            &self.queue,
            &mut encoder,
            &self.render_targets,
            crate::bloom::SwapchainTarget {
                view: &swapchain_view,
                is_srgb: self.config.format.has_srgb_suffix(),
                composite_scissor: viewport_scissor,
            },
            &self.bloom_config,
        );

        // Final pass: UI straight to the swapchain, after (and exempt from)
        // the tonemap — authored UI colors display exactly.
        ui_pipeline.draw_ui(
            &mut encoder,
            texture_resources,
            ui_batches,
            &swapchain_view,
            &self.render_targets.depth_view,
            (self.config.width, self.config.height),
        );

        #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
        if let Some(sender) = capture {
            self.copy_frame(&mut encoder, &frame.texture, sender);
        }
        self.queue.submit(std::iter::once(encoder.finish()));
        #[cfg(target_arch = "wasm32")]
        self.queue
            .on_submitted_work_done(self.unfinished_frames.submitted());
        self.queue.present(frame);
        self.presented_last_frame = true;

        Ok(())
    }

    /// Get a reference to the window
    pub fn window(&self) -> &Window {
        &self.window
    }

    /// Get a reference to the GPU device.
    pub fn device(&self) -> &Arc<Device> {
        &self.device
    }

    /// Get a reference to the GPU queue.
    pub fn queue(&self) -> &Arc<Queue> {
        &self.queue
    }

    /// Get adapter information
    pub fn adapter_info(&self) -> String {
        self.adapter.get_info().name
    }

    /// Get surface format
    pub fn surface_format(&self) -> TextureFormat {
        self.config.format
    }

    /// Get surface width
    pub fn surface_width(&self) -> u32 {
        self.config.width
    }

    /// Get surface height
    pub fn surface_height(&self) -> u32 {
        self.config.height
    }

    /// Get a reference to the surface (for diagnostic purposes)
    pub fn surface(&self) -> &Surface<'_> {
        &self.surface
    }

    /// Resize the surface and recreate the offscreen HDR / depth / bloom targets.
    ///
    /// Same-size requests are skipped — `surface.configure` tears down and
    /// recreates the swapchain, and on the web ResizeObserver echoes arrive
    /// every frame. Zero-size requests are skipped too (wgpu validation
    /// error) but arm a forced reconfigure for the next non-zero size, so a
    /// hidden canvas coming back at its old size still gets a fresh surface.
    pub fn resize(&mut self, width: u32, height: u32) {
        if self.device_lost.is_lost() {
            return;
        }
        if width == 0 || height == 0 {
            self.pending_reconfigure = true;
            return;
        }
        let current = (self.config.width, self.config.height);
        let Some((w, h)) = crate::device_status::resize_action(
            current,
            (width, height),
            self.pending_reconfigure,
        ) else {
            return;
        };
        self.pending_reconfigure = false;
        self.config.width = w;
        self.config.height = h;
        self.surface.configure(&self.device, &self.config);
        self.render_targets.resize(&self.device, w, h);
    }

    /// Reconfigure surface presentation mode when `vsync` differs from the
    /// active setting, updating `self.config.present_mode` so later resizes and
    /// surface recreations preserve the choice. No-op if unchanged or device lost.
    pub fn set_vsync(&mut self, vsync: bool) {
        if self.device_lost.is_lost() {
            return;
        }
        let target = if vsync {
            wgpu::PresentMode::Fifo
        } else {
            wgpu::PresentMode::AutoNoVsync
        };
        if self.config.present_mode == target {
            return;
        }
        self.config.present_mode = target;
        self.surface.configure(&self.device, &self.config);
    }

    /// Whether the surface is currently configured for vsync (`PresentMode::Fifo`).
    pub fn vsync(&self) -> bool {
        self.config.present_mode == wgpu::PresentMode::Fifo
    }

    /// Handle surface lost error by recreating the surface
    pub fn recreate_surface(&mut self) -> Result<(), RendererError> {
        // A lost device turns "recreate" into an immediate fatal error —
        // reconfiguring a dead device is more traffic at a dead queue.
        if self.device_lost.is_lost() {
            return Err(RendererError::DeviceLost);
        }
        // Reconfigure the surface
        self.surface.configure(&self.device, &self.config);
        log::debug!("Surface recreated after loss");
        Ok(())
    }

    /// Has wgpu reported the GPU device lost? Once true, every render-path
    /// method fails fast and the frame loop should stop.
    pub fn is_device_lost(&self) -> bool {
        self.device_lost.is_lost()
    }

    /// Get the white texture resource for colored sprites
    pub fn white_texture(&self) -> Option<&crate::sprite_data::TextureResource> {
        self.white_texture.as_ref()
    }
}
