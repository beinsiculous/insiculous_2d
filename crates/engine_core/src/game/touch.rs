//! GameRunner's touch screen: what the platform says about it, and placing the picture
//! on the surface when it is in use.
//!
//! Child module of `game` (like `render`) so it can reach the runner's private fields
//! without widening visibility.

use glam::Vec2;

use super::{Game, GameRunner};
use crate::game_config::GameConfig;
use crate::touch::{SafeInsets, Surface, TouchScreen};

/// Whether something with keys may sit beside the screen: false on a phone or a tablet's
/// own build, where Back arrives as a key and must not put the controls away.
const HAS_KEYS_BESIDE_THE_SCREEN: bool = !cfg!(any(target_os = "android", target_os = "ios"));

/// The most surface pixels per point a browser's picture is drawn with. A phone has three;
/// the third costs over half as many pixels again in every pass and shows in none of the art.
#[cfg(target_arch = "wasm32")]
const MAX_WEB_PIXELS_PER_POINT: f32 = 2.0;

/// Whether a finger is this device's main pointer. The site's stylesheet asks the browser the
/// same question to size the canvas (`GameEmbed.astro`).
fn is_touch_first() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|window| window.match_media("(pointer: coarse)").ok().flatten())
            .is_some_and(|query| query.matches())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        !HAS_KEYS_BESIDE_THE_SCREEN
    }
}

/// The touch screen a game with this `config` starts on.
pub(super) fn screen_for(config: &GameConfig) -> TouchScreen {
    TouchScreen::new(config.touch_controls.clone(), is_touch_first(), HAS_KEYS_BESIDE_THE_SCREEN)
}

impl<G: Game> GameRunner<G> {
    /// Put the on-screen controls up or away when that is due, and place the picture anew.
    pub(super) fn settle_touch_screen(&mut self) {
        self.touch.sync_style(&self.settings);
        // A phone's first frame may come before any resize, and Android reports its bars and
        // its notch after the window, with no event of its own.
        let misplaced = self.touch.is_in_use()
            && (self.touch.presentation().is_none() || self.touch.insets() != self.safe_insets());
        if !self.touch.settle(&self.input) && !misplaced {
            return;
        }
        #[cfg(target_arch = "wasm32")]
        let window = self.shown_size().or_else(|| {
            let size = self.window_manager.window()?.inner_size();
            Some((size.width, size.height))
        });
        #[cfg(not(target_arch = "wasm32"))]
        let window = self.window_manager.surface_size();
        if let Some(window) = window {
            self.present_for_touch(window);
        }
    }

    /// Place the picture and the controls on a window of `window` pixels.
    pub(super) fn present_for_touch(&mut self, window: (u32, u32)) {
        let window = Vec2::new(window.0.max(1) as f32, window.1.max(1) as f32);
        let ratio = self.window_manager.display_scale().max(f32::EPSILON);
        #[cfg(target_arch = "wasm32")]
        let ratio_drawn = ratio.min(MAX_WEB_PIXELS_PER_POINT);
        #[cfg(not(target_arch = "wasm32"))]
        let ratio_drawn = ratio;
        let surface = Surface {
            size: (window * ratio_drawn / ratio).round().max(Vec2::ONE),
            pixels_per_point: ratio_drawn,
            insets: self.safe_insets(),
        };
        self.place_on_surface(&surface, window);
    }

    /// Place the picture and the controls on `surface`, which the window reports its pointer
    /// on in `window` pixels.
    pub(super) fn place_on_surface(&mut self, surface: &Surface, window: Vec2) {
        let design = Vec2::new(self.config.width as f32, self.config.height as f32);
        let turned = self.touch.presentation().is_some_and(|previous| {
            changed_orientation(previous.surface(), surface.size)
        });
        let presentation = self.touch.arrange(surface, design);
        // A finger still down landed on a picture that has moved.
        if turned {
            self.input.turn_touch_surface();
        } else {
            self.input.release_touches();
        }
        let (scale, offset) = presentation.pointer_mapping(window);
        self.input.set_pointer_mapping(scale, offset);
        let drawn = presentation.surface();
        self.render_manager.resize(drawn.x as u32, drawn.y as u32);
        self.render_manager.set_viewport_size(design.x, design.y);
        // The game's window is the picture, whose size never changes here.
        if self.window_manager.size() != (self.config.width, self.config.height) {
            self.window_manager.resize(self.config.width, self.config.height);
            self.game.on_resize(self.config.width, self.config.height);
        }
    }

    /// The page was hidden or shown again. A hidden page keeps the browser's focus, so the
    /// lost focus that lets go of everything held is said here. A phone put in a pocket is
    /// silent too; a desktop's page plays on, for the party room it may be hosting.
    #[cfg(any(target_arch = "wasm32", test, feature = "test-support"))]
    pub(super) fn follow_page_visibility(&mut self, hidden: bool) {
        if !hidden {
            self.audio_manager.resume();
            return;
        }
        self.input.handle_window_event(&winit::event::WindowEvent::Focused(false));
        if self.touch.is_in_use() {
            self.audio_manager.suspend();
        }
    }

    /// What covers the surface's edges.
    fn safe_insets(&self) -> SafeInsets {
        // A page keeps its canvas clear of them itself, and a desktop window has none.
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            SafeInsets::default()
        }
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            self.window_manager.window().map_or_else(SafeInsets::default, |window| crate::native::safe_insets(window))
        }
    }
}

/// The surface is also available on platforms without orientation events. A touch
/// window resized like a phone turn will pause too. Ignore one-pixel rounding.
fn changed_orientation(before: Vec2, after: Vec2) -> bool {
    (before.x > before.y) != (after.x > after.y)
        && (before - after).abs().max_element() > 1.0
}

#[test]
fn rotation_includes_foldables_and_staged_resizes_but_ignores_rounding() {
    assert!(changed_orientation(Vec2::new(2076., 2152.), Vec2::new(2152., 2076.)));
    assert!(changed_orientation(Vec2::new(740., 740.), Vec2::new(740., 330.)));
    assert!(!changed_orientation(Vec2::new(740., 741.), Vec2::new(741., 740.)));
}
