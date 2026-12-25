//! Window manager for handling window creation and lifecycle.
//!
//! This module provides a focused manager for window-related concerns,
//! following the Single Responsibility Principle.

use std::sync::Arc;

use winit::{
    dpi::{LogicalSize, PhysicalSize, Size},
    event::InnerSizeWriter,
    event_loop::ActiveEventLoop,
    window::{Window, WindowAttributes},
};

use renderer::RendererError;

/// Configuration for window creation.
#[derive(Debug, Clone)]
pub struct WindowConfig {
    /// Window title
    pub title: String,
    /// Window width in pixels
    pub width: u32,
    /// Window height in pixels
    pub height: u32,
    /// Optional minimum inner size `(width, height)` for native windows.
    pub min_size: Option<(u32, u32)>,
    /// Whether the window is resizable
    pub resizable: bool,
    /// Whether the native window starts in borderless fullscreen. Ignored on wasm.
    pub fullscreen: bool,
    /// A PNG for the window's icon, already resolved against the asset base.
    /// Ignored on the web.
    pub icon_path: Option<std::path::PathBuf>,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            title: "Insiculous 2D".to_string(),
            width: 800,
            height: 600,
            min_size: None,
            resizable: true,
            fullscreen: false,
            icon_path: None,
        }
    }
}

impl WindowConfig {
    /// Create a new window configuration with the given title.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ..Default::default()
        }
    }

    /// Set the window size.
    pub fn with_size(mut self, width: u32, height: u32) -> Self {
        self.width = width;
        self.height = height;
        self
    }

    /// Set whether the window is resizable.
    pub fn with_resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    /// Set whether the native window opens in borderless fullscreen.
    pub fn with_fullscreen(mut self, fullscreen: bool) -> Self {
        self.fullscreen = fullscreen;
        self
    }
}

impl From<&crate::game_config::GameConfig> for WindowConfig {
    fn from(config: &crate::game_config::GameConfig) -> Self {
        Self {
            title: config.title.clone(),
            width: config.width,
            height: config.height,
            min_size: config.min_size,
            resizable: config.resizable,
            fullscreen: false,
            icon_path: config.window_icon.as_deref().map(|path| config.resolve_asset_path(path)),
        }
    }
}

/// Decode the image or single-frame master at `path` into a window icon, or `None` — logged — when it
/// cannot be read or decoded; a window without its icon still opens.
#[cfg(not(target_arch = "wasm32"))]
fn load_window_icon(path: &std::path::Path) -> Option<winit::window::Icon> {
    let icon = crate::assets::presentation_image::read_presentation_image(path)
        .map_err(|error| error.to_string())
        .and_then(|rgba| {
            let (width, height) = rgba.dimensions();
            winit::window::Icon::from_rgba(rgba.into_raw(), width, height).map_err(|error| error.to_string())
        });
    match icon {
        Ok(icon) => Some(icon),
        Err(error) => {
            log::warn!("The window icon at {path:?} was not used: {error}");
            None
        }
    }
}

/// Map the UI's pointer shapes onto winit's. The UI crate carries its own
/// enum so it stays free of a windowing dependency; this is the one place
/// the two vocabularies meet.
fn cursor_icon(cursor: ui::CursorIcon) -> winit::window::CursorIcon {
    use winit::window::CursorIcon as WinitCursor;
    match cursor {
        ui::CursorIcon::Default => WinitCursor::Default,
        ui::CursorIcon::ColResize => WinitCursor::ColResize,
        ui::CursorIcon::RowResize => WinitCursor::RowResize,
        ui::CursorIcon::Pointer => WinitCursor::Pointer,
        ui::CursorIcon::Text => WinitCursor::Text,
        ui::CursorIcon::Grab => WinitCursor::Grab,
        ui::CursorIcon::Grabbing => WinitCursor::Grabbing,
    }
}

/// Manages window creation and lifecycle.
///
/// This struct encapsulates all window-related responsibilities:
/// - Window creation
/// - Window size tracking
/// - DPI scale factor tracking
/// - Window access
pub struct WindowManager {
    /// The window instance
    window: Option<Arc<Window>>,
    /// Current window configuration
    config: WindowConfig,
    physical_inner_size: bool,
    /// DPI scale factor (1.0 = standard, 2.0 = HiDPI/Retina)
    scale_factor: f64,
    /// The pointer shape last handed to the platform, so a shape that is
    /// asked for again every frame costs one call, not one a frame.
    current_cursor: ui::CursorIcon,
}

impl Default for WindowManager {
    fn default() -> Self {
        Self::new(WindowConfig::default())
    }
}

impl WindowManager {
    /// Create a new window manager with the given configuration.
    pub fn new(config: WindowConfig) -> Self {
        Self {
            window: None,
            config,
            physical_inner_size: false,
            scale_factor: 1.0,
            current_cursor: ui::CursorIcon::Default,
        }
    }

    pub(crate) fn with_physical_inner_size(mut self, enabled: bool) -> Self {
        self.physical_inner_size = enabled && cfg!(not(target_arch = "wasm32"));
        self
    }

    fn requested_inner_size(&self) -> Size {
        let (width, height) = self.size();
        match self.physical_size_to_preserve() {
            Some(size) => size.into(),
            None => LogicalSize::new(width, height).into(),
        }
    }

    /// Minimum inner size for a native desktop window, clamped to `monitor_size`
    /// when a constrained display is smaller than the requested board.
    #[cfg(not(target_arch = "wasm32"))]
    fn requested_min_inner_size(&self, monitor_size: Option<PhysicalSize<u32>>) -> Option<Size> {
        let (min_width, min_height) = self.config.min_size?;
        if min_width == 0 || min_height == 0 {
            return None;
        }
        if self.physical_inner_size {
            let (width, height) = match monitor_size {
                Some(monitor) if monitor.width > 0 && monitor.height > 0 => {
                    (min_width.min(monitor.width), min_height.min(monitor.height))
                }
                _ => (min_width, min_height),
            };
            Some(PhysicalSize::new(width, height).into())
        } else {
            let scale = if self.scale_factor > 0.0 { self.scale_factor } else { 1.0 };
            let (width, height) = match monitor_size {
                Some(monitor) if monitor.width > 0 && monitor.height > 0 => {
                    let monitor_logical_width = ((monitor.width as f64) / scale).floor().max(1.0) as u32;
                    let monitor_logical_height = ((monitor.height as f64) / scale).floor().max(1.0) as u32;
                    (min_width.min(monitor_logical_width), min_height.min(monitor_logical_height))
                }
                _ => (min_width, min_height),
            };
            Some(LogicalSize::new(width, height).into())
        }
    }

    fn physical_size_to_preserve(&self) -> Option<PhysicalSize<u32>> {
        let (width, height) = self.size();
        (self.physical_inner_size && width > 0 && height > 0)
            .then_some(PhysicalSize::new(width, height))
    }

    pub(crate) fn handle_scale_change(&mut self, scale: f64, mut size_writer: InnerSizeWriter) {
        self.set_scale_factor(scale);
        if let Some(size) = self.physical_size_to_preserve() {
            if let Err(error) = size_writer.request_inner_size(size) {
                log::warn!("Could not preserve the window's physical size: {error}");
            }
        }
    }

    /// Create the window using the active event loop.
    ///
    /// # Arguments
    /// * `event_loop` - The active event loop from winit
    ///
    /// # Returns
    /// * `Ok(Arc<Window>)` on successful creation
    /// * `Err(RendererError)` if creation fails
    pub fn create(&mut self, event_loop: &ActiveEventLoop) -> Result<Arc<Window>, RendererError> {
        self.create_with_visibility(event_loop, true)
    }

    pub(crate) fn create_with_visibility(&mut self, event_loop: &ActiveEventLoop, visible: bool) -> Result<Arc<Window>, RendererError> {
        let window_attributes = WindowAttributes::default()
            .with_visible(visible)
            .with_title(&self.config.title)
            .with_inner_size(self.requested_inner_size())
            .with_resizable(self.config.resizable);
        #[cfg(not(target_arch = "wasm32"))]
        let window_attributes = {
            let monitor_size = event_loop.primary_monitor().map(|monitor| monitor.size());
            let mut attributes = window_attributes
                .with_window_icon(self.config.icon_path.as_deref().and_then(load_window_icon))
                .with_fullscreen(
                    self.config
                        .fullscreen
                        .then_some(winit::window::Fullscreen::Borderless(None)),
                );
            if let Some(min_size) = self.requested_min_inner_size(monitor_size) {
                attributes = attributes.with_min_inner_size(min_size);
            }
            attributes
        };

        match event_loop.create_window(window_attributes) {
            Ok(window) => {
                let window = Arc::new(window);
                // winit never inserts its canvas into the DOM; a detached
                // canvas renders silently into nothing.
                #[cfg(target_arch = "wasm32")]
                renderer::insert_canvas_into_dom(&window);
                self.scale_factor = window.scale_factor();
                // Use the size the platform actually granted from frame 0.
                // Surfaces and layouts both consume physical pixels.
                // Skip a 0×0 report (web canvas before its first layout —
                // the real size arrives via resize()).
                let physical = window.inner_size();
                if physical.width > 0 && physical.height > 0 {
                    self.config.width = physical.width;
                    self.config.height = physical.height;
                }
                self.window = Some(window.clone());
                log::info!("Window created: {} (scale: {})", self.config.title, self.scale_factor);
                Ok(window)
            }
            Err(e) => {
                log::error!("Failed to create window: {}", e);
                Err(RendererError::WindowCreationError(e.to_string()))
            }
        }
    }

    /// Check if the window has been created.
    pub fn is_created(&self) -> bool {
        self.window.is_some()
    }

    /// Get a reference to the window if it exists.
    pub fn window(&self) -> Option<&Arc<Window>> {
        self.window.as_ref()
    }

    /// Get a clone of the window Arc if it exists.
    pub fn window_clone(&self) -> Option<Arc<Window>> {
        self.window.clone()
    }

    /// The size of the surface the window presents, in physical pixels. An iPhone's window
    /// calls the part clear of its notch the inner size, and draws on all of it.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn surface_size(&self) -> Option<(u32, u32)> {
        let window = self.window.as_ref()?;
        let size = if cfg!(target_os = "ios") { window.outer_size() } else { window.inner_size() };
        Some((size.width, size.height))
    }

    /// Update the tracked window size.
    ///
    /// Call this when receiving resize events.
    pub fn resize(&mut self, width: u32, height: u32) {
        self.config.width = width;
        self.config.height = height;
    }

    /// Get the current window size.
    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    /// Get the current DPI scale factor.
    pub fn scale_factor(&self) -> f64 {
        self.scale_factor
    }

    /// Native display scaling, or the live browser ratio for the canvas surface.
    pub fn display_scale(&self) -> f32 {
        #[cfg(target_arch = "wasm32")]
        { renderer::display_scale() as f32 }
        #[cfg(not(target_arch = "wasm32"))]
        { self.scale_factor() as f32 }
    }

    /// Update the scale factor (call on ScaleFactorChanged event).
    pub fn set_scale_factor(&mut self, scale: f64) {
        self.scale_factor = scale;
    }

    /// Get logical size (for UI layout).
    pub fn logical_size(&self) -> (f32, f32) {
        (self.config.width as f32, self.config.height as f32)
    }

    /// Get physical size (for wgpu surface).
    pub fn physical_size(&self) -> (u32, u32) {
        (
            (self.config.width as f64 * self.scale_factor) as u32,
            (self.config.height as f64 * self.scale_factor) as u32,
        )
    }

    /// Get the current window width.
    pub fn width(&self) -> u32 {
        self.config.width
    }

    /// Get the current window height.
    pub fn height(&self) -> u32 {
        self.config.height
    }

    /// Get the window title.
    pub fn title(&self) -> &str {
        &self.config.title
    }

    /// Set borderless fullscreen on native windows (deduped; safe no-op on wasm
    /// or when headless). Before window creation, updates the startup config.
    pub fn set_fullscreen(&mut self, fullscreen: bool) {
        if self.config.fullscreen == fullscreen {
            return;
        }
        self.config.fullscreen = fullscreen;
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(window) = &self.window {
            let mode = fullscreen.then_some(winit::window::Fullscreen::Borderless(None));
            window.set_fullscreen(mode);
        }
    }

    /// Whether the window is configured for borderless fullscreen.
    pub fn is_fullscreen(&self) -> bool {
        self.config.fullscreen
    }

    /// Set the OS window title. Before the window exists the title is
    /// stored on the config, so window creation picks it up; headless
    /// (no window ever) this only updates the stored title — never panics.
    pub fn set_title(&mut self, title: &str) {
        self.config.title = title.to_string();
        if let Some(window) = &self.window {
            window.set_title(title);
        }
    }

    /// Set the pointer shape, mapping the UI's own vocabulary onto winit's.
    ///
    /// Called once a frame with whatever the UI asked for; the shape is
    /// handed to the platform only when it differs from the last one, the
    /// same one-round-trip rule [`Self::set_title`] follows — a shape asked
    /// for again every frame is the common case, not the exception. Before
    /// the window exists the shape is still recorded, so a host that reads
    /// it back sees the truth; headless (no window ever) this never panics.
    pub fn set_cursor(&mut self, cursor: ui::CursorIcon) {
        if cursor == self.current_cursor {
            return;
        }
        self.current_cursor = cursor;
        if let Some(window) = &self.window {
            window.set_cursor(cursor_icon(cursor));
        }
    }

    /// Request a redraw of the window.
    pub fn request_redraw(&self) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    /// Get the window ID if the window exists.
    pub fn window_id(&self) -> Option<winit::window::WindowId> {
        self.window.as_ref().map(|w| w.id())
    }

    /// Check if an event belongs to this window.
    pub fn is_our_window(&self, window_id: winit::window::WindowId) -> bool {
        self.window.as_ref().is_some_and(|w| w.id() == window_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_native_pixel_window_requests_device_pixels_and_keeps_them_after_a_scale_change() {
        let mut manager = WindowManager::new(WindowConfig::new("Arcade").with_size(720, 768))
            .with_physical_inner_size(true);
        assert_eq!(manager.requested_inner_size(), PhysicalSize::new(720, 768).into());

        manager.resize(800, 800);
        manager.set_scale_factor(2.0);
        assert_eq!(manager.physical_size_to_preserve(), Some(PhysicalSize::new(800, 800)));

        manager.resize(0, 0);
        assert_eq!(manager.physical_size_to_preserve(), None);
    }

    #[test]
    fn a_logical_window_leaves_display_scaling_to_the_platform() {
        let manager = WindowManager::new(WindowConfig::new("Editor").with_size(1024, 720));
        assert_eq!(manager.requested_inner_size(), LogicalSize::new(1024, 720).into());
        assert_eq!(manager.physical_size_to_preserve(), None);
    }

    #[test]
    fn test_the_window_icon_resolves_against_the_asset_base_and_decodes() {
        let config = crate::GameConfig::new("Test")
            .with_asset_base_path("/games/tong/assets")
            .with_window_icon("sprites/icon.png");
        assert_eq!(
            WindowConfig::from(&config).icon_path.as_deref(),
            Some(std::path::Path::new("/games/tong/assets/sprites/icon.png")),
            "relative to the asset base, wherever the binary runs from"
        );
        assert_eq!(WindowConfig::from(&crate::GameConfig::new("Test")).icon_path, None);

        let directory = tempfile::tempdir().expect("a temp directory");
        let icon_path = directory.path().join("icon.png");
        image::RgbaImage::from_pixel(64, 64, image::Rgba([74, 68, 88, 255]))
            .save(&icon_path)
            .expect("a PNG is written");
        assert!(load_window_icon(&icon_path).is_some(), "a PNG becomes an icon");
        let master = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/aseprite/ref_rgba_blend.aseprite");
        assert!(load_window_icon(&master).is_some(), "a single-frame master becomes an icon");
        assert!(load_window_icon(&directory.path().join("missing.png")).is_none(), "a missing file is skipped");
    }

    #[test]
    fn physical_size_scales_the_tracked_logical_size_by_the_scale_factor() {
        let mut manager = WindowManager::new(WindowConfig::new("Test").with_size(800, 600));
        manager.set_scale_factor(2.0);

        // A resize event updates the logical size the UI lays out against ...
        manager.resize(1280, 720);

        assert_eq!(manager.size(), (1280, 720));
        assert_eq!(manager.logical_size(), (1280.0, 720.0));
        // ... and the physical size the surface is configured with is DPI-scaled.
        assert_eq!(manager.physical_size(), (2560, 1440));
    }

    #[test]
    fn set_title_without_window_updates_config_for_creation() {
        // Headless (window never created) this must not panic, and a title
        // set before the window exists must be the one creation uses.
        let mut manager = WindowManager::new(WindowConfig::new("Initial"));

        manager.set_title("Scene* - Insiculous Editor");

        assert_eq!(manager.title(), "Scene* - Insiculous Editor");
    }

    #[test]
    fn a_fixed_board_window_enforces_physical_minimum_and_clamps_to_smaller_displays() {
        let config = crate::GameConfig::new("Fixed Board")
            .with_size(800, 600)
            .with_min_playfield_size();
        let manager = WindowManager::new(WindowConfig::from(&config))
            .with_physical_inner_size(true);

        assert_eq!(
            manager.requested_min_inner_size(Some(PhysicalSize::new(1920, 1080))),
            Some(PhysicalSize::new(800, 600).into())
        );
        assert_eq!(
            manager.requested_min_inner_size(Some(PhysicalSize::new(640, 480))),
            Some(PhysicalSize::new(640, 480).into()),
            "a constrained monitor clamps the minimum so the window stays on screen"
        );
        assert_eq!(
            manager.requested_min_inner_size(None),
            Some(PhysicalSize::new(800, 600).into())
        );

        let mut logical_manager = WindowManager::new(WindowConfig::from(&config));
        logical_manager.set_scale_factor(2.0);
        assert_eq!(
            logical_manager.requested_min_inner_size(Some(PhysicalSize::new(2560, 1440))),
            Some(LogicalSize::new(800, 600).into())
        );
        assert_eq!(
            logical_manager.requested_min_inner_size(Some(PhysicalSize::new(1280, 960))),
            Some(LogicalSize::new(640, 480).into())
        );

        let unconstrained = WindowManager::new(WindowConfig::new("Default"));
        assert_eq!(unconstrained.requested_min_inner_size(None), None);
    }
}
