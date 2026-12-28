//! Core contexts for the Game API.
//!
//! This module provides the main context structures used by the Game trait
//! to give access to engine systems during the game loop.

use glam::Vec2;
use ecs::World;
use input::{InputHandler, InputSettings};
use audio::AudioManager;
use ui::UIContext;
use renderer::{line_pipeline::LineVertex, sprite::SpriteBatcher, Camera, texture::TextureHandle};
use std::collections::HashMap;
use crate::assets::AssetManager;
use crate::chaos_mode::ChaosMode;
use crate::achievements::AchievementManager;
use crate::particles::ParticleManager;

/// Key for caching glyph textures.
///
/// Note: Color is NOT included in the cache key because glyph textures are
/// grayscale alpha masks. The color is applied at render time by multiplying
/// the sprite color with the texture, allowing the same glyph texture to be
/// reused for any color.
///
/// The font id IS included: different fonts rasterize the same character at
/// the same bitmap size to different shapes, so a key without it would serve
/// stale glyphs after a locale font switch.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GlyphCacheKey {
    /// Character being rendered
    character: char,
    /// Width of the glyph bitmap
    width: u32,
    /// Height of the glyph bitmap
    height: u32,
    /// Id of the font the glyph was rasterized from (`FontHandle.id`)
    font_id: u32,
}

impl GlyphCacheKey {
    pub(crate) fn new(character: char, width: u32, height: u32, font_id: u32) -> Self {
        Self {
            character,
            width,
            height,
            font_id,
        }
    }
}

/// Context passed to game methods, providing access to engine systems.
pub struct GameContext<'a> {
    /// Input handler for keyboard, mouse, and gamepad
    pub input: &'a InputHandler,
    #[cfg(feature = "player-menu")]
    pub(crate) player_access: &'a mut crate::players_menu::access::Access,
    pub(crate) key_auto_repeat: bool,
    /// Player-aware input bindings: the universal per-player mapping layer.
    /// Query with `ctx.players.is_active(PlayerId::P1, GameAction::Action1,
    /// ctx.input)` or `ctx.players.move_x(PlayerId::P2, ctx.input)`.
    /// Mutable so games can re-point pads at runtime (`assign_pad`); loaded
    /// from `GameConfig::input_settings_path` when set.
    pub players: &'a mut InputSettings,
    /// Who holds each seat: the code to label a player with, the color to draw them in and the
    /// look they chose, for local players and Party Room guests alike.
    pub identities: &'a mut crate::players::SeatIdentities,
    /// Studio-wide and per-game user preferences (audio volumes, mute, bloom,
    /// screen shake, native window toggles, preferred locale, and custom rows).
    pub settings: &'a mut crate::user_settings::SettingsManager,
    /// The ECS world for entity/component management
    pub world: &'a mut World,
    /// Asset manager for loading textures and other resources
    pub assets: &'a mut AssetManager,
    /// Audio manager for sound playback
    pub audio: &'a mut AudioManager,
    /// The sources a song's triggers sound under: `ctx.sources.entity(id)` for an entity,
    /// `game()` for a sound that outlives its cause, `menu()` for the menus. The frame
    /// tail ends a despawned entity's source, so a game never deactivates one by hand.
    pub sources: &'a mut crate::sound_sources::SoundSources,
    /// The scene's sound emitters: `ctx.emitters.play(entity, ctx.world)` and
    /// `stop(entity)` ask the frame tail to play or stop the entity's `SoundEmitter` after
    /// the hierarchy (a spawn sound only while the time scale is live); `playing`, `plays`
    /// and `last_mix` read what it did.
    pub emitters: &'a mut crate::sound_emitters::SoundEmitters,
    /// UI context for immediate-mode UI
    pub ui: &'a mut UIContext,
    /// Delta time since last frame in seconds
    pub delta_time: f32,
    /// Current window size in physical pixels
    pub window_size: Vec2,
    pub(crate) render_camera: &'a Camera,
    pub(crate) host_camera: Option<Camera>,
    pub(crate) play_started: bool,
    /// The touch screen, for a game's menus and prompts: whether the on-screen controls are
    /// up, what they are called, and how large a menu must be drawn.
    pub touch: crate::touch::TouchView<'a>,
    /// Display pixels per logical point; native window scale or the browser's device ratio.
    pub display_scale: f32,
    /// Scale requested for engine-authored UI after this update. None preserves the caller's
    /// scale; editor hosts request 1.0 so scene UI keeps the game's physical coordinates.
    pub ui_scale_for_engine_tail: Option<f32>,
    /// Project-wide gameplay intensity theme. Seeded from `GameConfig` and
    /// **read-write**: assign to it when the player picks a mode at runtime
    /// and the engine persists the change, so `ctx.chaos_mode` is always the
    /// current selection on later frames (no stale startup value).
    pub chaos_mode: ChaosMode,
    /// Engine time multiplier, **read-write** like `chaos_mode` (the engine
    /// persists writes across frames). Scales the engine's frame tail: particles,
    /// sprite animation, lifetimes, clip state machines and grid backdrops. Set
    /// it to `0.0` while paused so all of them freeze with the game
    /// (`PauseMenu::time_scale()` provides the right value each frame).
    /// It does NOT scale `ctx.delta_time`; games gate their own logic.
    pub time_scale: f32,
    /// Requests accumulated during this frame (exit, title, UI clip).
    pub(crate) requests: FrameRequests,
    /// Achievement / trophy manager. Register achievements in `init()`, then
    /// call `ctx.achievements.unlock("id")` from gameplay code.
    pub achievements: &'a mut AchievementManager,
    /// High-score lists (top-N per game-defined mode string). Call
    /// `ctx.scores.submit("single", score)` at game over; persisted when
    /// `GameConfig::score_save_path` is set.
    pub scores: &'a mut crate::scores::Scores,
    /// Particle system. Spawn bursts directly with
    /// `ctx.particles.spawn_burst(pos, &config)`, or attach a
    /// [`ParticleEmitter`](crate::particles::ParticleEmitter) component to
    /// any entity with a `Transform2D` for continuous emission.
    pub particles: &'a mut ParticleManager,
    /// Line-list vertex buffer for the line render pipeline. Pairs of
    /// vertices form line segments. Cleared each frame before `update()`.
    /// Typical use: step a [`GridMesh`](crate::grid::GridMesh) and append
    /// its `build_line_vertices()` output here, or push debug-draw segments.
    /// Append (`push`/`extend`), never replace or clear: helpers such as
    /// `debug::draw_colliders` add to the same frame's buffer, and after
    /// `update()` the frame tail prepends each scene `GridBackdrop` drawn
    /// over sprites, so the game's own lines stay on top.
    pub lines: &'a mut Vec<LineVertex>,
    /// Localization tables. `ctx.strings.tr("menu.play")` translates a key
    /// in the current locale (fallback: `en` → the key itself); mutable so
    /// games can switch locales at runtime (`set_locale`/`cycle_locale` —
    /// the engine applies any per-locale font after `update()`).
    pub strings: &'a mut crate::localization::Strings,
    /// Script runner subsystem for entity script behaviors.
    #[cfg(feature = "physics")]
    pub scripts: &'a mut crate::scripting::ScriptRunner,
}

/// Render context passed to the render method.
pub struct RenderContext<'a> {
    /// The ECS world (read-only during render)
    pub world: &'a World,
    /// Sprite batcher for adding sprites to render
    pub sprites: &'a mut SpriteBatcher,
    /// The 2D camera
    pub camera: &'a mut Camera,
    /// Current window size
    pub window_size: Vec2,
    /// UI draw commands to render
    pub ui_commands: &'a [ui::DrawCommand],
    /// Cached glyph textures for text rendering
    pub glyph_textures: &'a HashMap<GlyphCacheKey, TextureHandle>,
    /// Writeback: bound the game-world passes (sprites, lines, bloom) to
    /// this rect in **physical surface pixels** (the same space as
    /// `window_size`). `None` (the default) renders full-window — shipped
    /// games never touch this. The editor writes its scene-panel bounds so
    /// the game stops painting over editor chrome; a zero-size
    /// rect draws no game world at all (hidden scene panel). The UI pass is
    /// unaffected.
    pub viewport_scissor: &'a mut Option<common::Rect>,
}

/// What a game asked the engine to do this frame. Drained after `update()` and after
/// every key handler.
#[derive(Debug, Default, Clone)]
pub struct FrameRequests {
    pub(crate) exit: bool,
    pub(crate) window_title: Option<String>,
    pub(crate) engine_ui_clip: Option<common::Rect>,
    pub(crate) ui_scale_for_engine_tail: Option<f32>,
    pub(crate) idle_throttle_ok: bool,
    pub(crate) modal_input_capture: bool,
    pub(crate) covers_screen: bool,
}

impl FrameRequests {
    /// Fold in only what a call outside a frame asserted — an exit, a title —
    /// and leave the per-frame fields alone: a key handler's context starts
    /// from defaults, and a default is not a decision. The runner applies it to
    /// the requests `init` holds for the first `update`; a frame's own rule is
    /// [`absorb`](Self::absorb), and a new field decides here which of the two
    /// it follows.
    pub(crate) fn absorb_asserted(&mut self, incoming: &FrameRequests) {
        self.exit |= incoming.exit;
        if let Some(title) = &incoming.window_title {
            self.window_title = Some(title.clone());
        }
    }

    /// Fold one frame's requests into the engine's pending set. Exit latches
    /// (a request is never un-requested); the latest title wins; the clip and
    /// the idle-throttle permission are per frame and replace the previous
    /// ones — a latched throttle would never recover, and a latched *release*
    /// would never throttle. A call outside a frame folds through
    /// [`absorb_asserted`](Self::absorb_asserted) instead.
    pub(crate) fn absorb(&mut self, incoming: FrameRequests) {
        self.exit |= incoming.exit;
        if let Some(title) = incoming.window_title {
            self.window_title = Some(title);
        }
        self.engine_ui_clip = incoming.engine_ui_clip;
        self.ui_scale_for_engine_tail = incoming.ui_scale_for_engine_tail;
        self.idle_throttle_ok = incoming.idle_throttle_ok;
        self.modal_input_capture = incoming.modal_input_capture;
        self.covers_screen = incoming.covers_screen;
    }
}

/// The state changes a frame produces that the engine must absorb.
pub(crate) struct FrameOutcome {
    pub chaos_mode: ChaosMode,
    pub time_scale: f32,
    pub requests: FrameRequests,
}

impl GameContext<'_> {
    /// Signal the first inner update after a host starts a fresh play
    /// session. Resuming a paused session keeps the existing world.
    pub fn mark_play_started(&mut self) {
        self.play_started = true;
    }

    /// Whether the host started a new play session this update. Use this
    /// to reapply session state to restored actors after the host has
    /// captured its clean snapshot. Standalone games initialize in `init`.
    pub fn play_started(&self) -> bool {
        self.play_started
    }

    /// Whether this context came from a platform auto-repeat key press.
    /// A callback that forwards this context also forwards the flag.
    pub fn is_key_repeat(&self) -> bool {
        self.key_auto_repeat
    }

    /// Quit at the end of the frame: the same clean shutdown as closing the window
    /// (`on_exit`, input-settings save, scene teardown).
    pub fn request_exit(&mut self) {
        self.requests.exit = true;
    }

    /// Withdraw a pending exit request and answer whether there was one. A host wrapping a
    /// game takes the game's request back until its own unsaved documents are settled.
    pub fn take_exit_request(&mut self) -> bool {
        std::mem::take(&mut self.requests.exit)
    }

    /// Retitle the OS window after this frame. One window-system round-trip, only when called.
    pub fn set_window_title(&mut self, title: impl Into<String>) {
        self.requests.window_title = Some(title.into());
    }

    /// Emit an outbound party-room cue (haptic pulse or seat identity) to the hosting page.
    pub fn emit_room_cue(&self, cue: &crate::room_cue::RoomCue) {
        crate::room_cue::emit_room_cue(cue);
    }

    /// Whether a title was already requested this frame (the editor yields to a Playing game).
    pub fn window_title_requested(&self) -> bool {
        self.requests.window_title.is_some()
    }

    /// The visible game area in current UI points during `Game::update`. This is
    /// the editor's scene panel while Playing, or the window when no host clip
    /// has been set. Lay out each frame so dock changes stay in sync.
    pub fn game_ui_bounds(&self) -> common::Rect {
        let clip = self.requests.engine_ui_clip.unwrap_or_else(|| {
            common::Rect::from_pos_size(Vec2::ZERO, self.window_size)
        });
        let scale = self.ui.pixels_per_point();
        common::Rect::from_pos_size(clip.position() / scale, clip.size() / scale)
    }

    /// During `Game::update`, project world positions onto the HUD with
    /// `world_to_screen`. Key callbacks must defer placement until update,
    /// when the host has established the viewport and UI scale. This
    /// camera returns UI points, including the editor's pan, zoom and dock
    /// offset. Use `game_ui_bounds` separately to clip the resulting labels.
    ///
    /// Query once after moving the main camera. For a custom render camera,
    /// call [`Self::set_game_ui_camera`] first.
    pub fn game_ui_camera(&self) -> Camera {
        let mut camera = self.host_camera.clone().unwrap_or_else(|| {
            let mut camera = self.render_camera.clone();
            camera.viewport_size = self.window_size;
            crate::render_manager::apply_main_camera(&mut camera, self.world);
            camera
        });
        let scale = self.ui.pixels_per_point();
        // A minimized window can have a zero axis. Keep the projection finite
        // without expanding the visible clip.
        camera.viewport_size = camera.viewport_size.max(Vec2::ONE) / scale;
        camera.zoom /= scale;
        camera
    }

    /// Supply the physical camera for this update before projecting labels.
    /// The first call wins so an outer host like the editor that replaces
    /// the game's render camera also owns the HUD projection.
    pub fn set_game_ui_camera(&mut self, camera: Camera) {
        self.host_camera.get_or_insert(camera);
    }

    /// Run `operation` with the UI's points enlarged to the size a menu must be on this
    /// touch screen ([`TouchView::menu_scale`](crate::TouchView::menu_scale)), so chrome laid
    /// out in points is as large to a finger here as anywhere.
    pub(crate) fn at_menu_scale<R>(&mut self, operation: impl FnOnce(&mut Self) -> R) -> R {
        let previous = self.ui.pixels_per_point();
        self.ui.set_pixels_per_point(previous * self.touch.menu_scale());
        let result = operation(self);
        self.ui.set_pixels_per_point(previous);
        result
    }

    /// Take the whole screen for this frame's menu, the on-screen controls' room included. They are
    /// put away until a frame that does not ask.
    #[cfg(feature = "player-menu")]
    pub(crate) fn cover_screen(&mut self) {
        self.requests.covers_screen = true;
    }

    /// The whole screen a menu may cover, in current UI points: on a touch screen the picture and
    /// everything around it, elsewhere the game's own area.
    #[cfg(feature = "player-menu")]
    pub(crate) fn screen_bounds(&self) -> common::Rect {
        let scale = self.ui.pixels_per_point();
        match self.touch.surface() {
            Some(surface) => common::Rect::from_pos_size(surface.position() / scale, surface.size() / scale),
            None => self.game_ui_bounds(),
        }
    }

    /// Where `bounds`, in current UI points, lies in the window: its left, top, width and height
    /// from 0 to 1. A page lays its own elements over what is drawn there.
    #[cfg(feature = "player-menu")]
    pub(crate) fn share_of_screen(&self, bounds: common::Rect) -> [f32; 4] {
        let window = self.touch.surface().unwrap_or(common::Rect::from_pos_size(Vec2::ZERO, self.window_size));
        let scale = self.ui.pixels_per_point();
        let corner = (bounds.position() * scale - window.position()) / window.size();
        let size = bounds.size() * scale / window.size();
        [corner.x, corner.y, size.x, size.y]
    }

    /// Publish the game UI bounds and clip the engine's post-update UI draws to them.
    /// Bounds are in the current UI points and are retained in physical pixels.
    /// Editor hosts set this before calling the inner game.
    pub fn clip_engine_ui(&mut self, bounds: common::Rect) {
        let scale = self.ui.pixels_per_point();
        self.requests.engine_ui_clip = Some(common::Rect::new(
            bounds.x * scale, bounds.y * scale, bounds.width * scale, bounds.height * scale,
        ));
    }

    /// Permit the engine to skip its animation frames while the window sits
    /// idle — nothing on screen is animating, so a still picture costs no
    /// frames. The engine throttles only after a stretch of no input, and any
    /// input wakes it on the frame it arrives; a game with anything moving
    /// (a running simulation, a live animation) simply never asks.
    pub fn set_idle_throttle_ok(&mut self, ok: bool) {
        self.requests.idle_throttle_ok = ok;
    }

    /// Declare that an in-game modal or key-capture overlay owns input this
    /// frame: suppresses `Game::on_key_pressed` delivery on the next event
    /// window and signals an editor host to pause chrome/camera/play-chords.
    pub fn request_modal_input_capture(&mut self) {
        self.requests.modal_input_capture = true;
    }

    /// Whether an in-game modal or key-capture overlay requested input capture
    /// during this frame.
    #[must_use]
    pub fn is_modal_input_active(&self) -> bool {
        self.requests.modal_input_capture
    }

    /// Run `operation` against a borrowed context whose `input` is replaced by `input`,
    /// forwarding all mutable state and frame requests back when it returns.
    pub fn with_input<R>(
        &mut self,
        input: &InputHandler,
        operation: impl FnOnce(&mut GameContext<'_>) -> R,
    ) -> R {
        let mut scoped = GameContext {
            input,
            key_auto_repeat: self.key_auto_repeat,
            #[cfg(feature = "player-menu")]
            player_access: self.player_access,
            players: self.players,
            identities: self.identities,
            settings: self.settings,
            world: self.world,
            assets: self.assets,
            audio: self.audio,
            sources: self.sources,
            emitters: self.emitters,
            ui: self.ui,
            delta_time: self.delta_time,
            window_size: self.window_size,
            render_camera: self.render_camera,
            host_camera: self.host_camera.take(),
            play_started: self.play_started,
            touch: self.touch,
            display_scale: self.display_scale,
            ui_scale_for_engine_tail: self.ui_scale_for_engine_tail,
            chaos_mode: self.chaos_mode,
            time_scale: self.time_scale,
            requests: std::mem::take(&mut self.requests),
            achievements: self.achievements,
            scores: self.scores,
            particles: self.particles,
            lines: self.lines,
            strings: self.strings,
            #[cfg(feature = "physics")]
            scripts: self.scripts,
        };
        let result = operation(&mut scoped);
        self.ui_scale_for_engine_tail = scoped.ui_scale_for_engine_tail;
        self.chaos_mode = scoped.chaos_mode;
        self.time_scale = scoped.time_scale;
        self.host_camera = scoped.host_camera;
        self.play_started = scoped.play_started;
        self.requests = scoped.requests;
        result
    }

    /// Consume the context and hand back what the engine must absorb. Ends every borrow.
    pub(crate) fn into_outcome(mut self) -> FrameOutcome {
        self.requests.ui_scale_for_engine_tail = self.ui_scale_for_engine_tail;
        FrameOutcome {
            chaos_mode: self.chaos_mode,
            time_scale: self.time_scale,
            requests: self.requests,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::FrameRequests;

    #[test]
    fn world_labels_project_to_ui_points_and_host_overrides_end_with_the_frame() {
        use crate::{test_support::GameHarness, Game, GameConfig};
        use super::{Camera, GameContext, Vec2};

        struct Field;
        impl Game for Field {
            fn update(&mut self, _: &mut GameContext) {}
        }

        let mut run = GameHarness::new(Field, GameConfig::default());
        let position = Vec2::new(7., -9.);
        run.context(|_, ctx| {
            let pilot = ctx.world.create_entity();
            ctx.world.add_component(&pilot, common::Transform2D::new(position)).unwrap();
            ctx.world.add_component(&pilot, Camera::default().with_zoom(2.).as_main_camera()).unwrap();
            ctx.ui.set_pixels_per_point(2.);
            let middle = ctx.window_size / 4.;
            let projection = ctx.game_ui_camera();
            assert_eq!(projection.zoom, 1.);
            assert!(projection.world_to_screen(position).distance(middle) < 0.001);

            ctx.set_game_ui_camera(Camera::new(Vec2::ZERO, ctx.window_size));
            let input = ctx.input.without_mouse_buttons();
            ctx.with_input(&input, |inner| {
                let projection = inner.game_ui_camera();
                assert_eq!(projection.zoom, 0.5);
                let target = middle + Vec2::new(3.5, 4.5);
                assert!(projection.world_to_screen(position).distance(target) < 0.001);
            });
            assert_eq!(ctx.game_ui_camera().position, Vec2::ZERO);
        });
        run.context(|_, ctx| assert_eq!(ctx.game_ui_camera().position, position));
        for size in [Vec2::ZERO, Vec2::new(800., 0.), Vec2::new(800., 600.)] {
            run.set_window_size(size);
            run.step(1. / 60., &[]);
            run.context(|_, ctx| {
                assert_eq!(ctx.game_ui_bounds().size(), size / ctx.ui.pixels_per_point());
                let projection = ctx.game_ui_camera();
                assert!(projection.world_to_screen(position).is_finite());
                assert_eq!(projection.viewport_size, size.max(Vec2::ONE) / ctx.ui.pixels_per_point());
            });
        }
    }

    #[test]
    fn exit_request_latches_across_frames_and_the_latest_title_wins() {
        let mut pending = FrameRequests::default();
        pending.absorb(FrameRequests {
            exit: true,
            window_title: Some("first".to_string()),
            ..FrameRequests::default()
        });
        assert!(pending.exit);

        // A later frame that asks for nothing must not clear the exit, and a
        // frame that never sets a title leaves the pending one for the tail.
        pending.absorb(FrameRequests::default());
        assert!(pending.exit, "exit is latched until the engine shuts down");
        assert_eq!(pending.window_title.as_deref(), Some("first"));

        pending.absorb(FrameRequests {
            window_title: Some("second".to_string()),
            ..FrameRequests::default()
        });
        assert_eq!(pending.window_title.as_deref(), Some("second"));
    }

    #[test]
    fn idle_throttle_permission_replaces_each_frame_instead_of_latching() {
        let mut pending = FrameRequests::default();
        pending.absorb(FrameRequests {
            idle_throttle_ok: true,
            ..FrameRequests::default()
        });
        assert!(pending.idle_throttle_ok);

        // A frame that asks for nothing clears it: latched, one idle moment
        // would starve every later frame regardless of what the game wanted.
        pending.absorb(FrameRequests::default());
        assert!(!pending.idle_throttle_ok, "the permission is per frame, never latched");

        pending.absorb(FrameRequests {
            idle_throttle_ok: true,
            ..FrameRequests::default()
        });
        assert!(pending.idle_throttle_ok, "and it can be granted again");
    }
}
