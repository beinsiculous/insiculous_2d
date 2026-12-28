//! The seams `test_support::GameHarness` drives a `GameRunner` through: a
//! constructor with no window and no GPU, the input queue, a lent context,
//! and read-back accessors. Test builds only.
//!
//! Child module of `game` (like `frame_tail`) so it can reach the runner's
//! private fields without widening their visibility.

use audio::AudioManager;
use ecs::World;
use glam::Vec2;
use input::InputEvent;

use super::{Game, GameRunner};
use crate::achievements::AchievementManager;
use crate::assets::{AssetConfig, AssetManager};
use crate::contexts::{FrameRequests, GameContext};
use crate::game_config::GameConfig;
use crate::scores::Scores;

impl<G: Game> GameRunner<G> {
    /// A runner with a headless asset manager in place of the one a renderer
    /// would create. Mirrors everything `run_game` and the window's `resumed`
    /// do before the first frame: engine components are registered, the
    /// runner is built, the game registers its achievements, and the scene
    /// is initialized and started. The gamepad backend is the disabled one,
    /// so a controller on the machine cannot reach a test's input queue, and
    /// so is the audio manager: no sound reaches the machine's speakers, and a
    /// song plays on the manager's virtual clock.
    pub(crate) fn headless(game: G, config: GameConfig) -> Self {
        crate::component_registration::register_engine_components();
        let mut runner = Self::with_audio_manager(game, config, AudioManager::disabled());
        runner.game.register_achievements(&mut runner.achievements, &runner.localization.strings);
        runner.gamepad_backend = crate::gamepad_backend::GamepadBackend::disabled();
        runner.asset_manager = Some(AssetManager::headless(AssetConfig::from(&runner.config)));
        runner.scene.initialize().expect("the headless scene initializes");
        runner.scene.start().expect("the headless scene starts");
        runner
    }

    /// Whether the startup cards still hold the game (see `StartupSplash`).
    pub(crate) fn startup_holds_game(&self) -> bool {
        self.startup.holds_game()
    }

    /// Queue an input event; the next `step_frame` processes it.
    pub(crate) fn queue_input_event(&mut self, event: InputEvent) {
        self.input.queue_event(event);
    }

    /// Play on a touch screen of this shape, its on-screen controls up.
    pub(crate) fn use_touch_screen(&mut self, surface: &crate::touch::Surface) {
        if !self.touch.is_in_use() {
            self.touch = crate::touch::TouchScreen::new(self.config.touch_controls.clone(), true, true);
        }
        self.touch.sync_style(&self.settings);
        self.place_on_surface(surface, surface.size);
    }

    pub(crate) fn input(&self) -> &input::InputHandler {
        &self.input
    }

    pub(crate) fn touch(&self) -> &crate::touch::TouchScreen {
        &self.touch
    }

    /// The windowed frame's own step, which a headless one has no window to run.
    pub(crate) fn settle_touch_on(&mut self, surface: &crate::touch::Surface) {
        self.touch.sync_style(&self.settings);
        if self.touch.settle(&self.input) {
            self.place_on_surface(surface, surface.size);
        }
    }

    /// Forward a winit window event to the runner's input handler.
    pub(crate) fn handle_window_event(&mut self, event: &winit::event::WindowEvent) {
        self.input.handle_window_event(event);
        if let winit::event::WindowEvent::Occluded(hidden) = event {
            self.follow_page_visibility(*hidden);
        }
    }

    /// A resize as the window loop applies one: the window manager, the
    /// render manager (which holds no renderer here) and the game's
    /// `on_resize`.
    pub(crate) fn resize(&mut self, width: u32, height: u32) {
        self.resize_everything(width, height);
    }

    pub(crate) fn set_display_scale(&mut self, scale: f64) {
        self.window_manager.set_scale_factor(scale);
    }

    /// Lend the game and a context built exactly as a frame builds it, then
    /// absorb what the game wrote (exit, title, chaos mode, time scale). No
    /// frame runs around the call.
    pub(crate) fn with_context<R>(
        &mut self,
        delta_time: f32,
        window_size: Vec2,
        f: impl FnOnce(&mut G, &mut GameContext) -> R,
    ) -> R {
        let asset_manager = self
            .asset_manager
            .as_mut()
            .expect("headless runner owns its asset manager");
        let mut ctx = super::build_context!(self, asset_manager, delta_time, window_size);
        let result = f(&mut self.game, &mut ctx);
        let outcome = ctx.into_outcome();
        self.absorb(outcome);
        result
    }

    pub(crate) fn game(&self) -> &G {
        &self.game
    }

    pub(crate) fn game_mut(&mut self) -> &mut G {
        &mut self.game
    }

    pub(crate) fn world(&self) -> &World {
        &self.scene.world
    }

    pub(crate) fn world_mut(&mut self) -> &mut World {
        &mut self.scene.world
    }

    pub(crate) fn audio(&self) -> &AudioManager {
        &self.audio_manager
    }

    pub(crate) fn audio_mut(&mut self) -> &mut AudioManager {
        &mut self.audio_manager
    }

    pub(crate) fn sound_sources(&self) -> &crate::sound_sources::SoundSources {
        &self.sound_sources
    }

    pub(crate) fn sound_emitters(&self) -> &crate::sound_emitters::SoundEmitters {
        &self.sound_emitters
    }

    pub(crate) fn achievements(&self) -> &AchievementManager {
        &self.achievements
    }

    pub(crate) fn scores(&self) -> &Scores {
        &self.scores
    }

    /// What the game has requested so far; exit latches.
    pub(crate) fn requests(&self) -> &FrameRequests {
        &self.requests
    }

    /// The title the game last requested — pending from a lent context, or
    /// applied by a frame — else the config's.
    pub(crate) fn window_title(&self) -> &str {
        self.requests
            .window_title
            .as_deref()
            .unwrap_or_else(|| self.window_manager.title())
    }
}
