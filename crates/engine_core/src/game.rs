//! Simple game trait for rapid game development.
//!
//! This module provides a `Game` trait that hides all the complexity of
//! window management, event loops, and rendering setup. Game developers
//! just implement a few simple methods and call `run()`.
//!
//! # Example
//! ```no_run
//! use engine_core::prelude::*;
//!
//! struct MyGame {
//!     player_x: f32,
//! }
//!
//! impl Game for MyGame {
//!     fn update(&mut self, ctx: &mut GameContext) {
//!         if ctx.input.is_key_pressed(KeyCode::KeyD) {
//!             self.player_x += 5.0;
//!         }
//!     }
//! }
//!
//! fn main() {
//!     run_game(MyGame { player_x: 0.0 }, GameConfig::default()).unwrap();
//! }
//! ```

use glam::Vec2;
use winit::event_loop::EventLoop;

use audio::AudioManager;
use input::InputHandler;
use renderer::sprite::SpriteBatcher;

#[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
mod harness;
mod app_handler;
mod context;
pub(crate) mod editor_focus;
pub(super) use context::build_context;
// `pub(crate)` for `step_world_systems`: the scripting tests drive the tail's
// system order rather than a copy of it.
pub(crate) mod frame_tail;
#[cfg(any(test, feature = "test-support"))]
mod headless;
mod game_trait;
mod locale_font;
mod render;
mod tiled_sprite;
#[cfg(not(target_arch = "wasm32"))]
mod manifest_export;
mod worn_sprite;
mod save_documents;
mod settings_sync;
mod startup_frame;
#[cfg(not(target_arch = "wasm32"))]
mod audio_reconnect;
#[cfg(not(target_arch = "wasm32"))]
mod suspension;
mod touch;
#[cfg(target_arch = "wasm32")]
mod web;
pub use editor_focus::{focused_control_to_json, FocusedControlPayload};
pub use game_trait::Game;
pub use render::sprite_draw_position;
pub use tiled_sprite::append_tiled_sprite;

use crate::GameLoopManager;
use crate::game_config::GameConfig;
use ui::{DrawCommand, UIContext};
use crate::assets::{AssetConfig, AssetManager};
use crate::achievements::AchievementManager;
use crate::glyph_texture_cache::GlyphTextureCache;
use crate::render_manager::RenderManager;
use crate::window_manager::{WindowConfig, WindowManager};
use crate::Scene;

/// Run a game with the given configuration.
///
/// This function handles all the window creation, event loop, and rendering
/// boilerplate. Just implement the `Game` trait and call this function.
///
/// # Example
/// ```no_run
/// use engine_core::prelude::*;
///
/// struct MyGame;
///
/// impl Game for MyGame {
///     fn update(&mut self, _ctx: &mut GameContext) {}
/// }
///
/// fn main() {
///     run_game(MyGame, GameConfig::default()).unwrap();
/// }
/// ```
pub fn run_game<G: Game>(game: G, config: GameConfig) -> Result<(), crate::EngineError> {
    // Engine components reach the dynamic registry before any scene loads
    // or editor capture runs (idempotent).
    crate::component_registration::register_engine_components();

    #[cfg(not(target_arch = "wasm32"))]
    let (config, export) = {
        let mut config = config;
        // A phone has one window, the screen's size, and its own idea of when to draw.
        config.allow_window_settings &= !cfg!(any(target_os = "android", target_os = "ios"));
        let export = manifest_export::Request::from_command_line()?;
        if export.is_some() {
            save_documents::clear_for_manifest_export(&mut config);
        }
        (config, export)
    };

    let mut runner = GameRunner::new(game, config);
    runner.game.register_achievements(&mut runner.achievements, &runner.localization.strings);

    #[cfg(not(target_arch = "wasm32"))]
    if let Some(export) = export {
        export.write(&runner)?;
        return Ok(());
    }

    let mut event_loop = EventLoop::<WakeUp>::with_user_event();
    #[cfg(target_os = "android")]
    crate::native::android::attach(&mut event_loop)?;
    let event_loop = event_loop
        .build()
        .map_err(|e| crate::EngineError::InitializationError(e.to_string()))?;

    // Native: block until the window closes. Web: hand the runner to the
    // browser's event loop and return immediately — `spawn_app` never blocks
    // (the wasm entry point has nothing left to do after this call).
    #[cfg(not(target_arch = "wasm32"))]
    {
        event_loop
            .run_app(&mut runner)
            .map_err(|e| crate::EngineError::GameLoopError(e.to_string()))?;
    }
    #[cfg(target_arch = "wasm32")]
    {
        use winit::platform::web::EventLoopExtWebSys;
        // Stop-for-good on pagehide/bfcache restore — must be
        // installed before the browser owns the loop.
        crate::web::install_page_exit_guard();
        // A hidden document gets no animation frames, so the only way to
        // drive one is a user event; the proxy must be published before the
        // browser takes the loop, because after that it cannot be made.
        crate::web::set_wake_proxy(event_loop.create_proxy());
        event_loop.spawn_app(runner);
    }
    Ok(())
}

/// Drives a frame when animation frames are not coming, in a hidden browser tab. Native builds
/// never send one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WakeUp;

/// Internal game runner that implements ApplicationHandler.
///
/// This struct orchestrates the game loop, delegating specific responsibilities
/// to focused managers:
/// - `WindowManager`: Window creation and size tracking
/// - `RenderManager`: Renderer lifecycle and sprite rendering
/// - `AssetManager`: Texture and asset loading
/// - `AudioManager`: Sound playback
/// - `GameLoopManager`: Frame timing
pub(crate) struct GameRunner<G: Game> {
    #[cfg(feature = "player-menu")]
    pub(crate) player_access: crate::players_menu::access::Access,
    game: G,
    config: GameConfig,
    identities: crate::players::SeatIdentities,
    window_manager: WindowManager,
    render_manager: RenderManager,
    asset_manager: Option<AssetManager>,
    /// Audio playback management. Falls back to a disabled (no-op) manager
    /// when no audio device is available, so the game always runs.
    audio_manager: AudioManager,
    /// Spaced reconnect probes after a native output stream is lost.
    #[cfg(not(target_arch = "wasm32"))]
    audio_reconnect: audio_reconnect::AudioReconnect,
    /// The song sources the game triggers under, reconciled against the world in the
    /// frame tail.
    sound_sources: crate::sound_sources::SoundSources,
    /// The scene's sound emitters: what plays, re-mixed and ended in the frame tail.
    sound_emitters: crate::sound_emitters::SoundEmitters,
    #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
    harness: harness::Harness,
    input: InputHandler,
    /// The on-screen controls and the fingers on them.
    touch: crate::touch::TouchScreen,
    /// Gamepad hardware backend (gilrs); disabled no-op when unavailable.
    gamepad_backend: crate::gamepad_backend::GamepadBackend,
    /// Player-aware input bindings (universal per-player mapping layer),
    /// loaded from `GameConfig::input_settings_path` when set.
    player_input: input::InputSettings,
    /// Studio-wide and per-game user preferences (audio, visual, window, locale).
    settings: crate::user_settings::SettingsManager,
    /// Game's authored `BloomConfig`, captured once after `Game::init()`.
    base_bloom_config: Option<renderer::bloom::BloomConfig>,
    /// True while an in-game modal/capture overlay requested key suppression.
    modal_input_active: bool,
    /// Unclamped wall seconds elapsed on the most recent frame (drives retry backoff).
    last_wall_delta_seconds: f32,
    /// UI context and widget management
    ui: UIContext,
    /// Game loop timing and frame management
    game_loop_manager: GameLoopManager,
    /// Cached glyph textures for text rendering
    glyph_textures: GlyphTextureCache,
    /// Renderer being created asynchronously by a browser task (web only);
    /// drained by the frame driver once the task completes.
    #[cfg(target_arch = "wasm32")]
    pending_renderer: web::PendingRenderer,
    /// H7 gesture-gated audio: failed upgrade attempts so far. Stops
    /// retrying at the cap in `game/web.rs`; never counts successes.
    #[cfg(target_arch = "wasm32")]
    audio_gesture_attempts: u8,
    /// Seconds since the last real input event — the idle throttle's clock.
    /// Restarted by any input the window reports and by a held mouse button,
    /// and read only on the web, where the frame rate is the browser's.
    #[cfg(target_arch = "wasm32")]
    idle_seconds: f32,
    #[cfg(target_arch = "wasm32")]
    editor_focus_sync: editor_focus::EditorFocusSync,
    /// Engine time multiplier mirrored onto `GameContext.time_scale`
    /// (read-write, persisted like chaos_mode). Scales particle stepping.
    time_scale: f32,
    /// What the game requested this frame (exit, title, UI clip).
    requests: crate::contexts::FrameRequests,
    /// Latched when rendering fails fatally (GPU device lost). The frame
    /// driver stops the loop instead of submitting to a dead queue — the
    /// failure mode that crashed Firefox's parent-process WebGPU.
    render_fatal: bool,
    /// The platform has put the application away, and no frame runs.
    #[cfg(not(target_arch = "wasm32"))]
    suspended: bool,
    /// Main game scene containing ECS world
    scene: Scene,
    /// Achievement / trophy manager
    achievements: AchievementManager,
    /// High-score lists (top-N per game-defined mode), persisted when
    /// `GameConfig::score_save_path` is set.
    scores: crate::scores::Scores,
    /// CPU-pooled particle system. Lives across frames so emitters can
    /// accumulate over time and spawn bursts can persist for their lifetime.
    particles: crate::particles::ParticleManager,
    /// Propagates `GlobalTransform2D` through the hierarchy in the frame tail.
    transform_hierarchy: ecs::TransformHierarchySystem,
    /// Line vertex buffer that the game fills each frame and the engine
    /// uploads to the renderer, drawn after the sprites. Cleared before every
    /// `update()`.
    lines: Vec<renderer::line_pipeline::LineVertex>,
    /// Line vertices of the behind-sprites layer: scene grids that asked to
    /// draw under the art (`ecs::GridDrawOrder::BehindSprites`). Cleared with
    /// `lines`; games never push here.
    behind_lines: Vec<renderer::line_pipeline::LineVertex>,
    /// Scene-authored spring grids (`ecs::GridBackdrop`), simulated here and
    /// drawn beneath the game's own lines.
    grid_backdrops: crate::grid::GridBackdropSystem,
    /// Persistent sprite batchers, cleared (capacity retained) each frame —
    /// no per-frame HashMap/Vec churn. Game and UI sprites batch
    /// separately so UI never shares a batch with (and paints over) sprites.
    game_batcher: SpriteBatcher,
    ui_batcher: SpriteBatcher,
    /// Orders the UI batches into back-to-front runs each frame.
    /// The game pass's draw order, its buffers kept from frame to frame.
    game_runs: renderer::sprite::RunBuilder,
    ui_runs: renderer::sprite::RunBuilder,
    /// Localization state: strings table, default font, and cached locale fonts.
    localization: locale_font::Localization,
    /// Button presses from this frame's UI-element pass. The event bus
    /// flushes BEFORE `update()`, so presses are held here and emitted onto
    /// the bus right after the next frame's flush (one-frame latency).
    pending_ui_events: Vec<crate::ui_element_system::UiButtonPressed>,
    /// The cards shown before the game starts, and whether they still hold it.
    startup: crate::startup_splash::StartupSplash,
    /// Whether the game's init() has been called
    initialized: bool,
    /// What `init` requested, held until the first `update` — which sees it
    /// as it did when the two shared one context, whichever path ran `init`.
    init_requests: Option<crate::contexts::FrameRequests>,
    #[cfg(feature = "physics")]
    scripts: crate::scripting::ScriptRunner,
}

impl<G: Game> GameRunner<G> {
    fn new(game: G, config: GameConfig) -> Self {
        Self::with_audio_manager(game, config, AudioManager::new_or_disabled())
    }

    /// The runner around `audio_manager`, which reads a song's files under the config's
    /// asset base.
    fn with_audio_manager(game: G, config: GameConfig, mut audio_manager: AudioManager) -> Self {
        let save_documents::SaveDocuments {
            achievements,
            scores,
            player_input,
            settings,
        } = save_documents::open_save_documents(&config);
        let effective = settings.effective();
        settings_sync::apply_startup_audio(&settings, &mut audio_manager);

        let physical_window_size = config.pixel_snap && !game.prefers_logical_window_size();
        let startup_fullscreen = config.allow_window_settings && effective.fullscreen;
        let window_manager = WindowManager::new(
            WindowConfig::from(&config).with_fullscreen(startup_fullscreen),
        )
        .with_physical_inner_size(physical_window_size);
        let startup = crate::startup_splash::StartupSplash::new(config.startup_splashes.clone());
        audio_manager.set_asset_base(config.asset_base());

        let mut game_loop_manager = GameLoopManager::new();
        game_loop_manager.set_target_fps(config.target_fps);

        // Locale tables live under the asset base (default `assets/locales`).
        let locales_dir = std::path::Path::new(config.asset_base()).join(&config.locales_dir);
        let mut strings = crate::localization::Strings::load_dir(&locales_dir);
        settings_sync::apply_startup_locale(&effective, &config.locale, &mut strings);
        let localization = locale_font::Localization::new(strings);

        #[cfg(feature = "physics")]
        let mut scripts = crate::scripting::ScriptRunner::new();
        #[cfg(feature = "physics")]
        let mut game = game;
        #[cfg(feature = "physics")]
        game.register_scripts(scripts.registry_mut());

        let mut touch = touch::screen_for(&config);
        touch.sync_style(&settings);

        Self {
            game,
            config,
            #[cfg(feature = "player-menu")]
            player_access: Default::default(),
            identities: Default::default(),
            window_manager,
            render_manager: RenderManager::new(),
            asset_manager: None,
            audio_manager,
            #[cfg(not(target_arch = "wasm32"))]
            audio_reconnect: audio_reconnect::AudioReconnect::default(),
            sound_sources: crate::sound_sources::SoundSources::new(),
            sound_emitters: crate::sound_emitters::SoundEmitters::new(),
            #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
            harness: harness::Harness::default(),
            input: InputHandler::new(),
            touch,
            gamepad_backend: crate::gamepad_backend::GamepadBackend::new_or_disabled(),
            player_input,
            settings,
            base_bloom_config: None,
            modal_input_active: false,
            last_wall_delta_seconds: 0.0,
            ui: UIContext::new(),
            game_loop_manager,
            glyph_textures: GlyphTextureCache::new(),
            #[cfg(target_arch = "wasm32")]
            pending_renderer: web::PendingRenderer::default(),
            #[cfg(target_arch = "wasm32")]
            audio_gesture_attempts: 0,
            #[cfg(target_arch = "wasm32")]
            idle_seconds: 0.0,
            #[cfg(target_arch = "wasm32")]
            editor_focus_sync: editor_focus::EditorFocusSync::default(),
            time_scale: 1.0,
            requests: crate::contexts::FrameRequests::default(),
            render_fatal: false,
            #[cfg(not(target_arch = "wasm32"))]
            suspended: false,
            scene: Scene::new("main"),
            achievements,
            scores,
            particles: crate::particles::ParticleManager::default(),
            transform_hierarchy: ecs::TransformHierarchySystem::new(),
            lines: Vec::new(),
            behind_lines: Vec::new(),
            grid_backdrops: crate::grid::GridBackdropSystem::default(),
            game_batcher: SpriteBatcher::new(),
            ui_batcher: SpriteBatcher::new(),
            game_runs: renderer::sprite::RunBuilder::new(),
            ui_runs: renderer::sprite::RunBuilder::new(),
            localization,
            pending_ui_events: Vec::new(),
            startup,
            initialized: false,
            init_requests: None,
            #[cfg(feature = "physics")]
            scripts,
        }
    }

    /// Initialize the render manager with the current window (native only —
    /// blocks on wgpu setup; the web path spawns it async, see `game/web.rs`).
    #[cfg(not(target_arch = "wasm32"))]
    fn init_renderer(&mut self) -> Result<(), renderer::RendererError> {
        let window = self.window_manager.window_clone().ok_or_else(|| {
            renderer::RendererError::WindowCreationError("No window".to_string())
        })?;

        let vsync = if self.config.allow_window_settings { self.settings.effective().vsync } else { self.config.vsync };
        self.render_manager.init(
            window,
            self.config.clear_color,
            renderer::RendererConfig { vsync },
        )?;
        self.finish_renderer_setup();
        Ok(())
    }

    /// Shared tail of renderer bring-up (native blocking / web async):
    /// set the initial viewport and create the `AssetManager` from the live
    /// device and queue.
    fn finish_renderer_setup(&mut self) {
        self.render_manager.set_viewport_size(
            self.config.width as f32,
            self.config.height as f32,
        );

        if let (Some(device), Some(queue)) = (self.render_manager.device(), self.render_manager.queue()) {
            let asset_config = AssetConfig::from(&self.config);
            self.asset_manager = Some(AssetManager::with_config(device, queue, asset_config));
            log::info!("Asset manager initialized");
        }
    }

    /// Helper to get window size from window manager.
    fn window_size(&self) -> Vec2 {
        let (w, h) = self.window_manager.size();
        Vec2::new(w as f32, h as f32)
    }

    fn update_and_render(&mut self) {
        // Adopt the async-created renderer once its browser task lands
        // (web only; no-op after initialization).
        #[cfg(target_arch = "wasm32")]
        self.drain_pending_renderer();

        // Update game loop timing
        let delta_time = self.game_loop_manager.update();
        let wall_delta_seconds = self.game_loop_manager.raw_delta_time();
        self.settle_touch_screen();
        let window_size = self.window_size();

        // Check if managers are available (audio is optional)
        let has_managers = self.asset_manager.is_some();
        if !has_managers {
            return;
        }

        let ui_commands = self.step_frame_with_wall_delta(
            delta_time,
            wall_delta_seconds,
            window_size,
            common::clock::Instant::now(),
        );
        #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
        if let Some(bookmarks) = &mut self.harness.bookmarks {
            bookmarks.finish(self.scene.world.entity_count(), self.time_scale);
        }

        // Render frame if ready
        if self.render_manager.is_initialized() {
            self.render_frame(window_size, &ui_commands);
        }
    }

    /// The frame between the window's timing and its render with an explicit
    /// audio clock instant `now`, allowing deterministic headless tests to
    /// advance the virtual song clock without sleeping.
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) fn step_frame_at(
        &mut self,
        delta_time: f32,
        window_size: Vec2,
        now: common::clock::Instant,
    ) -> Vec<DrawCommand> {
        self.step_frame_with_wall_delta(delta_time, delta_time, window_size, now)
    }

    /// The frame between the window's timing and its render: everything
    /// `update_and_render` does that needs no window and no GPU. The UI draw
    /// commands are returned, not stored: a runner field would borrow against
    /// `render_frame`.
    fn step_frame_with_wall_delta(
        &mut self,
        delta_time: f32,
        wall_delta_seconds: f32,
        window_size: Vec2,
        now: common::clock::Instant,
    ) -> Vec<DrawCommand> {
        self.last_wall_delta_seconds = wall_delta_seconds;
        // Flush events from previous frame before processing new input
        self.scene.world.flush_events();

        // Emit last frame's UI-element button presses now that the bus is
        // fresh — games read them in update() one frame after the click.
        for event in self.pending_ui_events.drain(..) {
            self.scene.world.emit_event(event);
        }

        // Drain gamepad hardware events into the same queue as window events,
        // then process everything FIRST so UI and game logic see fresh state
        // with identical frame semantics across devices.
        self.gamepad_backend.pump(&mut self.input);
        app_handler::drain_browser_remote_input(&mut self.input);
        #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
        if let Some(bookmarks) = &mut self.harness.bookmarks {
            bookmarks.begin(
                &self.input, self.game_loop_manager.frame_count(), delta_time, window_size,
            );
        }
        self.input.process_queued_events();
        self.input.advance_remote_timeouts(wall_delta_seconds);
        self.identities.follow_room(self.input.remote_players());
        #[cfg(target_arch = "wasm32")]
        crate::web::remote_input::drain_seat_identities(&mut self.identities);
        self.touch.update(&mut self.input, &self.player_input, window_size);

        self.audio_manager.update_at(now);
        #[cfg(not(target_arch = "wasm32"))]
        if !self.suspended {
            self.audio_reconnect.poll(&mut self.audio_manager, wall_delta_seconds);
        }

        if let Some(ui_commands) = self.step_startup(delta_time, window_size) {
            return ui_commands;
        }
        self.update_ui_begin(window_size, delta_time);
        self.initialize_and_update(delta_time, window_size);
        #[cfg(target_arch = "wasm32")]
        crate::web::remote_input::report_local_players(&self.identities);
        let ui_commands = self.update_ui_end();
        self.update_input_end();
        ui_commands
    }

    /// Begin UI frame and process input
    fn update_ui_begin(&mut self, window_size: Vec2, delta_time: f32) {
        self.ui.begin_frame_dt(&self.input, window_size, delta_time);
    }

    /// The one writeback tail for `update()` and the key handlers: persist the
    /// chaos mode and time scale the game wrote, fold its requests into ours.
    fn absorb(&mut self, outcome: crate::contexts::FrameOutcome) {
        self.config.chaos_mode = outcome.chaos_mode;
        self.time_scale = outcome.time_scale;
        // While `init`'s requests wait for the first `update`, a key handler
        // between them folds in what it asserted, so the first `update` never
        // starts from a title older than the latest ask and keeps the per-frame
        // permissions `init` set.
        if let Some(init_requests) = &mut self.init_requests {
            init_requests.absorb_asserted(&outcome.requests);
        }
        self.requests.absorb(outcome.requests);
    }

    /// Initialize game on first frame, then update game logic.
    fn initialize_and_update(&mut self, delta_time: f32, window_size: Vec2) {
        if self.asset_manager.is_none() {
            log::warn!("initialize_and_update called before asset manager exists; skipping frame");
            return;
        }

        // Clear the line buffers at the start of the frame so games push
        // fresh vertices each update (typical case: grid.build_line_vertices()).
        self.lines.clear();
        self.behind_lines.clear();

        self.initialize_if_needed(window_size);

        let asset_manager = self.asset_manager.as_mut().expect("checked above");
        let mut ctx = build_context!(self, asset_manager, delta_time, window_size);
        // The first `update` starts from what `init` requested — a title it
        // asked for reads back, the per-frame permissions it set are not
        // replaced by the defaults — whether `init` ran in this frame or on a
        // key before it (a key handler's own absorb would have replaced them).
        if let Some(init_requests) = self.init_requests.take() {
            ctx.requests = init_requests;
        }
        self.game.update(&mut ctx);
        let outcome = ctx.into_outcome();
        self.absorb(outcome);
        self.touch.set_board_swipes(self.game.board_swipes() && !self.requests.modal_input_capture, &mut self.input);
        self.touch.cover(self.requests.covers_screen, &mut self.input);

        // Engine-side frame tail: particles, lines, scene-defined UI,
        // toasts, locale fonts (game/frame_tail.rs).
        self.post_update(delta_time, window_size);
    }

    fn update_input_end(&mut self) {
        #[cfg(all(feature = "player-menu", not(target_arch = "wasm32")))]
        self.player_access.finish_frame(self.window_manager.window().map(AsRef::as_ref));
        self.input.end_frame();
    }
}
