//! The renderer's surface: configured to a size, presented from, and taken away and given
//! back by a platform that suspends its applications.

use std::sync::Arc;

use wgpu::CurrentSurfaceTexture;
use winit::window::Window;

use super::Renderer;
use crate::error::RendererError;

impl Renderer {
    /// Acquire the current surface texture for rendering.
    ///
    /// Returns:
    /// - `Ok(Some(frame))` - Successfully acquired frame, proceed with rendering
    /// - `Ok(None)` - Transient error or no surface, skip this frame
    /// - `Err(_)` - Fatal or recoverable error that needs handling
    pub(super) fn acquire_frame(&self) -> Result<Option<wgpu::SurfaceTexture>, RendererError> {
        if self.device_lost.is_lost() {
            return Err(RendererError::DeviceLost);
        }
        let Some(surface) = &self.surface else {
            return Ok(None);
        };
        match surface.get_current_texture() {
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

    fn configure_surface(&self) {
        if let Some(surface) = &self.surface {
            surface.configure(&self.device, &self.config);
        }
    }

    /// Give the window's surface up. Android destroys the window behind it when the
    /// application leaves the screen, and presenting to it afterwards is an error. Frames
    /// are skipped until [`Self::attach_surface`].
    pub fn release_surface(&mut self) {
        self.surface = None;
    }

    /// Whether there is a surface to present to.
    pub fn has_surface(&self) -> bool {
        self.surface.is_some()
    }

    /// Present to `window` from now on, on the device that is already there, so nothing on
    /// it has to be loaded again.
    pub fn attach_surface(&mut self, window: Arc<Window>) -> Result<(), RendererError> {
        if self.device_lost.is_lost() {
            return Err(RendererError::DeviceLost);
        }
        let surface = self
            .instance
            .create_surface(window.clone())
            .map_err(|error| RendererError::SurfaceCreationError(error.to_string()))?;
        let capabilities = surface.get_capabilities(&self.adapter);
        // Every pipeline that draws to the surface was built for this format.
        if !capabilities.formats.contains(&self.config.format) {
            return Err(RendererError::SurfaceCreationError(format!(
                "the new surface does not take {:?}",
                self.config.format
            )));
        }
        self.surface = Some(surface);
        self.window = window;
        self.configure_surface();
        Ok(())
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
        self.configure_surface();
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
        self.configure_surface();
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
        self.configure_surface();
        log::debug!("Surface recreated after loss");
        Ok(())
    }
}
