//! Being put away and brought back: a phone stops an application that leaves the screen, and
//! Android destroys its window's surface.
//!
//! Child module of `game` (like `render`) so it can reach the runner's private fields
//! without widening visibility.

use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;

use super::{Game, GameRunner};

/// Whether the surface dies with the suspension. An iPhone keeps its own.
const SURFACE_DIES: bool = cfg!(target_os = "android");

impl<G: Game> GameRunner<G> {
    /// Hold everything: the sounds stop, preferences are written because the platform may
    /// end the process without another word, and no frame runs until
    /// [`Self::resume_from_suspension`]. Held keys and fingers go with a lost focus, which
    /// the first frame back reads, so a match played by touch comes back paused.
    pub(crate) fn suspend(&mut self) {
        if self.suspended {
            return;
        }
        self.suspended = true;
        self.input.handle_window_event(&WindowEvent::Focused(false));
        self.audio_manager.suspend();
        self.flush_preference_slots(0.0, Some(crate::user_settings::io::SHUTDOWN_LOCK_BOUND));
        if SURFACE_DIES {
            self.render_manager.release_surface();
        }
    }

    pub(crate) fn is_suspended(&self) -> bool {
        self.suspended
    }

    /// Play on: the first frame's time step is capped like any stall's.
    pub(crate) fn wake(&mut self) {
        if !std::mem::take(&mut self.suspended) {
            return;
        }
        self.audio_manager.resume();
    }

    /// The window is back: present to it again and run frames.
    pub(super) fn resume_from_suspension(&mut self, event_loop: &ActiveEventLoop) {
        if !self.suspended {
            return;
        }
        let Some(window) = self.window_manager.window_clone() else {
            return;
        };
        if let Err(error) = self.render_manager.restore_surface(window) {
            log::error!("Failed to restore the surface: {error}");
            event_loop.exit();
            return;
        }
        // The phone may have been turned while the game was away.
        if let Some((width, height)) = self.window_manager.surface_size() {
            self.resize_for_shown_box(width, height);
        }
        self.wake();
        self.window_manager.request_redraw();
    }
}
