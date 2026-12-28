//! Shared fixtures for engine_core's tests.
//!
//! Two facts every scene test used to restate: a scene round-trip is
//! `world → world_to_scene_data → RON → parse → instantiate` through a
//! GPU-free [`TextureResolver`], and an input frame is "end the previous
//! frame, queue this frame's events, process them". Both live here once.
//!
//! A third: a game's update loop runs headlessly through [`GameHarness`],
//! which drives the engine's own runner and frame with a GPU-free asset
//! manager, so match flow — start, score, death, round change, game over —
//! is testable in any game crate without a window.
//!
//! Compiled for the crate's own unit tests and, behind the `test-support`
//! feature, for its integration tests (`tests/`) and downstream crates'
//! test builds — never for a shipped game.

#[cfg(all(feature = "player-menu", not(target_arch = "wasm32")))]
mod player_screens;
mod settings_walk;
mod touch;

#[cfg(all(feature = "player-menu", not(target_arch = "wasm32")))]
pub use player_screens::{zap_and_boo, SavedPlayers};
pub use settings_walk::with_settings_saved_in;
pub use touch::{row_centre, PhoneScreen, TouchMatch};

use audio::AudioManager;
use ecs::World;
use glam::Vec2;
use input::InputHandler;
use renderer::TextureHandle;
use winit::{event::ElementState, keyboard::KeyCode};

/// Stand in for a web page whose music has not arrived, or has. Holds for this thread.
pub fn set_files_arriving(arriving: bool) {
    crate::deferred_assets::set_arriving(arriving);
}

/// The event type [`GameHarness::step`] and [`frame`] take. Re-exported here
/// because a game crate depends on `engine_core` alone, and the prelude does
/// not carry it — a game never sees raw events, only its tests do.
pub use input::InputEvent;
/// The draw command type [`GameHarness::ui_commands`] returns, re-exported for the
/// same reason: a game crate does not depend on the `ui` crate.
pub use ui::DrawCommand;

use crate::achievements::AchievementManager;
use crate::contexts::GameContext;
use crate::game::{Game, GameRunner};
use crate::game_config::GameConfig;
use crate::scene_data::SceneLoadError;
use crate::scene_loader::{SceneInstance, SceneLoader};
use crate::scene_serializer::{serialize_to_ron, world_to_scene_data};
use crate::scores::Scores;
use crate::sound_sources::SoundSources;
use crate::texture_ref::TextureResolver;

/// The texture-path function a save uses in tests: handle 0 is the built-in
/// white texture, every other handle becomes `#texture_<id>`.
pub fn test_texture_path(handle: u32) -> String {
    if handle == 0 {
        "#white".to_string()
    } else {
        format!("#texture_{handle}")
    }
}

/// GPU-free resolver: every reference resolves to the white texture and no
/// sheet has a sidecar, so a load falls back to the values baked into the
/// scene. Counts cache clears so a test can prove the loader asks for one
/// per load.
#[derive(Debug, Default)]
pub struct StubResolver {
    /// How many times a scene load asked for the sidecar cache to be dropped.
    pub cache_clears: usize,
}

impl TextureResolver for StubResolver {
    fn resolve_texture(&mut self, _texture_ref: &str) -> Result<TextureHandle, SceneLoadError> {
        Ok(TextureHandle::WHITE)
    }

    fn clear_sidecar_cache(&mut self) {
        self.cache_clears += 1;
    }
}

/// Save `world` to RON text the way the editor does.
pub fn save_to_ron(world: &World) -> String {
    let scene = world_to_scene_data(world, "RoundTrip", None, &test_texture_path);
    serialize_to_ron(&scene).expect("scene serializes")
}

/// Save `world` to RON, parse it back and instantiate it into a fresh world
/// through `resolver`.
pub fn roundtrip_with(world: &World, resolver: &mut impl TextureResolver) -> (World, SceneInstance) {
    let ron_text = save_to_ron(world);
    let parsed = SceneLoader::parse(&ron_text).expect("saved scene parses");
    let mut loaded = World::new();
    let instance =
        SceneLoader::instantiate(&parsed, &mut loaded, resolver).expect("saved scene instantiates");
    (loaded, instance)
}

/// [`roundtrip_with`] through a [`StubResolver`].
pub fn roundtrip(world: &World) -> (World, SceneInstance) {
    roundtrip_with(world, &mut StubResolver::default())
}

/// Parse RON scene text and instantiate it into a fresh world through a
/// [`StubResolver`].
pub fn load_ron(ron_text: &str) -> (World, SceneInstance) {
    let parsed = SceneLoader::parse(ron_text).expect("scene text parses");
    let mut world = World::new();
    let instance = SceneLoader::instantiate(&parsed, &mut world, &mut StubResolver::default())
        .expect("scene text instantiates");
    (world, instance)
}

/// One input frame: last frame's just-pressed / just-released edges are
/// cleared, then `events` are queued and processed. Held keys and buttons
/// stay held across frames — a hold is one `KeyPressed` until its
/// `KeyReleased`.
pub fn frame(input: &mut InputHandler, events: &[InputEvent]) {
    input.end_frame();
    for event in events {
        input.queue_event(event.clone());
    }
    input.process_queued_events();
}

/// A game driven headlessly: the real `GameRunner` with a headless asset
/// manager, stepped one frame at a time through the same function the window
/// loop calls, so a test sees exactly the frame a player gets — events
/// flushed, input processed, `init` on the first step, `update`, the engine's
/// tail. Only the timing and the render are left out.
///
/// Gamepad input is not drivable through [`step`](Self::step): the backend
/// is the disabled one, so a controller on the machine cannot reach a test.
/// Keyboard and mouse events are, and a key event also reaches the game's
/// `on_key_pressed` / `on_key_released` as the window loop delivers it.
pub struct GameHarness<G: Game> {
    #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
    last_audio_step: Option<common::clock::Instant>,
    runner: GameRunner<G>,
    window_size: Vec2,
    delta_time: f32,
    /// The phone the game is played on, when it is.
    phone: Option<PhoneScreen>,
    /// The UI draw commands of the last step.
    ui_commands: Vec<ui::DrawCommand>,
}

impl<G: Game> GameHarness<G> {
    /// Build the runner as `run_game` and the window's `resumed` do, at the
    /// config's window size: the game's `register_scripts` and
    /// `register_achievements` run here, as does the scene's lifecycle (a
    /// failure panics, where the window logs it); `init` runs at the first
    /// [`step`](Self::step) or [`context`](Self::context), or on the first key.
    ///
    /// The config's save paths are honoured for real — achievements and
    /// scores write through on unlock and submit — so a test that reuses a
    /// game's shipped config points them at a temp dir or leaves them unset
    /// (in memory).
    ///
    /// The config's startup cards are dropped, so a game's shipped config
    /// boots straight to the game as it always has here;
    /// [`with_startup_splashes`](Self::with_startup_splashes) keeps them.
    pub fn new(game: G, mut config: GameConfig) -> Self {
        config.startup_splashes.clear();
        Self::with_startup_splashes(game, config)
    }

    /// [`new`](Self::new), keeping the config's startup cards: the game is held
    /// until they end, as a player sees it.
    pub fn with_startup_splashes(game: G, config: GameConfig) -> Self {
        let window_size = Vec2::new(config.width as f32, config.height as f32);
        Self {
            #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
            last_audio_step: None,
            runner: GameRunner::headless(game, config),
            window_size,
            delta_time: 1.0 / 60.0,
            phone: None,
            ui_commands: Vec::new(),
        }
    }

    /// A resize: the window manager and the game's `on_resize` see it as
    /// after a window event, and every later frame and context reads it. A
    /// window is whole pixels, so the size is truncated once and every
    /// reader sees the same integers.
    pub fn set_window_size(&mut self, size: Vec2) {
        let (width, height) = (size.x as u32, size.y as u32);
        self.window_size = Vec2::new(width as f32, height as f32);
        self.runner.resize(width, height);
    }

    /// Change the native display scale that subsequent frame contexts read.
    pub fn set_display_scale(&mut self, scale: f64) {
        self.runner.set_display_scale(scale);
    }

    /// Forward a winit window event to the runner's input handler so focus transitions
    /// and platform events queue identically to the window loop.
    pub fn handle_window_event(&mut self, event: &winit::event::WindowEvent) {
        self.runner.handle_window_event(event);
    }

    /// One frame of `delta_time` seconds, with `events` arriving before it.
    /// A held key stays held until its `KeyReleased`. Each event is queued
    /// for the frame's input and, for a key, delivered to the game's handler
    /// at once — the window loop's order, `init` included: a key before the
    /// first frame runs `init` first, there and here.
    pub fn step(&mut self, delta_time: f32, events: &[InputEvent]) {
        let now = common::clock::Instant::now();
        #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
        let now = match self.last_audio_step {
            Some(previous) if previous > now => {
                previous + std::time::Duration::try_from_secs_f32(delta_time).unwrap_or_default()
            }
            _ => now,
        };
        self.step_at(delta_time, events, now);
    }

    /// [`step`](Self::step) driving the audio manager's virtual clock at `now`
    /// instead of reading the wall clock.
    pub fn step_at(
        &mut self,
        delta_time: f32,
        events: &[InputEvent],
        now: common::clock::Instant,
    ) {
        self.step_with_repeats(delta_time, events, now, 0);
    }

    fn step_with_repeats(
        &mut self,
        delta_time: f32,
        events: &[InputEvent],
        now: common::clock::Instant,
        repeats: u64,
    ) {
        for (index, event) in events.iter().enumerate() {
            self.runner.queue_input_event(event.clone());
            let (key, state) = match *event {
                InputEvent::KeyPressed(key) => (key, ElementState::Pressed),
                InputEvent::KeyReleased(key) => (key, ElementState::Released),
                _ => continue,
            };
            let repeat = index < u64::BITS as usize && repeats & (1 << index) != 0;
            self.runner.dispatch_key_event(key, state, repeat, self.window_size);
        }
        #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
        {
            self.last_audio_step = Some(now);
        }
        if let Some(phone) = self.phone {
            self.runner.settle_touch_on(&phone.surface());
        }
        self.ui_commands = self.runner.step_frame_at(delta_time, self.window_size, now);
    }

    /// Replay one trusted local export (A = 0, B = 1) from a matching game and input state.
    /// Reject a truncated input stream before stepping. Returns the number of frames played.
    #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
    pub fn replay_bookmark(&mut self, json: &[u8], pin: usize) -> Result<usize, String> {
        let pins: Vec<Vec<crate::bookmarks::Frame>> =
            serde_json::from_slice(json).map_err(|error| error.to_string())?;
        let frames = pins.get(pin).ok_or("Missing bookmark")?;
        for frame in frames {
            if frame.dropped != 0 || frame.events.len() > u64::BITS as usize {
                return Err(format!("Incomplete input at frame {}", frame.number));
            }
            if !(0.0..=crate::MAX_DELTA_TIME).contains(&frame.delta_seconds) {
                return Err(format!("Invalid delta at frame {}", frame.number));
            }
        }
        let mut now = self.last_audio_step.unwrap_or_else(common::clock::Instant::now);
        for frame in frames {
            let size = Vec2::from_array(frame.size);
            if self.window_size != size {
                self.set_window_size(size);
            }
            now += std::time::Duration::from_secs_f32(frame.delta_seconds);
            self.step_with_repeats(frame.delta_seconds, &frame.events, now, frame.repeats);
        }
        Ok(frames.len())
    }

    /// Deliver a platform auto-repeat for a held key. The callback runs now,
    /// and the input layer sees the press on the next step.
    pub fn repeat_key_press(&mut self, key: KeyCode) {
        self.runner.queue_input_event(InputEvent::KeyPressed(key));
        self.runner.dispatch_key_event(key, ElementState::Pressed, true, self.window_size);
    }

    /// The UI draw commands the last [`step`](Self::step) produced, in the order
    /// they were drawn.
    pub fn ui_commands(&self) -> &[ui::DrawCommand] {
        &self.ui_commands
    }

    /// Whether the config's startup cards still hold the game: it has not run
    /// `init`, and no frame, key or context reaches it.
    pub fn startup_holds_game(&self) -> bool {
        self.runner.startup_holds_game()
    }

    /// `count` frames of `delta_time` seconds with no input.
    pub fn steps(&mut self, count: usize, delta_time: f32) {
        for _ in 0..count {
            self.step(delta_time, &[]);
        }
    }

    /// Call into the game with a context built as a frame builds it, at a
    /// sixtieth of a second and the harness's window size — for a
    /// game's own entry points, which a frame would not reach. What the call
    /// requests (exit, title, time scale) lands as it would in a frame, but no
    /// frame runs around it.
    ///
    /// # Panics
    /// While the startup cards hold the game: it has not been initialized, and
    /// there is no game state to lend.
    pub fn context<R>(&mut self, f: impl FnOnce(&mut G, &mut GameContext) -> R) -> R {
        assert!(
            !self.runner.startup_holds_game(),
            "the game has not been initialized: a startup splash is still running"
        );
        self.runner.initialize_if_needed(self.window_size);
        self.runner.with_context(self.delta_time, self.window_size, f)
    }

    pub fn game(&self) -> &G {
        self.runner.game()
    }

    pub fn game_mut(&mut self) -> &mut G {
        self.runner.game_mut()
    }

    pub fn world(&self) -> &World {
        self.runner.world()
    }

    pub fn world_mut(&mut self) -> &mut World {
        self.runner.world_mut()
    }

    pub fn achievements(&self) -> &AchievementManager {
        self.runner.achievements()
    }

    /// The runner's audio manager: the disabled one, so a song plays on its virtual
    /// clock, advanced by the wall time between frames. `song_snapshot()` reads the
    /// conductor's trigger counters.
    pub fn audio(&self) -> &AudioManager {
        self.runner.audio()
    }

    /// The audio manager, to play a song or drive its buses between frames.
    pub fn audio_mut(&mut self) -> &mut AudioManager {
        self.runner.audio_mut()
    }

    /// The song sources the frame tail reconciles, and the triggers it saw refused.
    pub fn sound_sources(&self) -> &SoundSources {
        self.runner.sound_sources()
    }

    /// The scene's sound emitters as the frame tail left them: what plays, how many
    /// times each entity started, the mix last sent, and what was refused.
    pub fn sound_emitters(&self) -> &crate::sound_emitters::SoundEmitters {
        self.runner.sound_emitters()
    }

    pub fn scores(&self) -> &Scores {
        self.runner.scores()
    }

    /// Whether the game has asked to exit on any frame or context so far.
    pub fn exit_requested(&self) -> bool {
        self.runner.requests().exit
    }

    /// The title the game last set, in a frame or a lent context, or the
    /// config's.
    pub fn window_title(&self) -> &str {
        self.runner.window_title()
    }
}
