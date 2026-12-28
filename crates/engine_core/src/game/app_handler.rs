//! winit `ApplicationHandler` wiring for `GameRunner`, split out of `game.rs`.
//!
//! Owns the event-loop callbacks: window + renderer bring-up on resume,
//! window events (input, resize, close), and frame driving — natively from
//! `about_to_wait`, on the web from `RedrawRequested` (which maps to
//! `requestAnimationFrame`).

use glam::Vec2;
use winit::{
    application::ApplicationHandler,
    event::{ElementState, WindowEvent},
    event_loop::ActiveEventLoop,
    keyboard::KeyCode,
    window::WindowId,
};

use super::{Game, GameRunner, WakeUp};

/// How long the window must go without input before the web loop throttles
/// itself. Long enough that reading one field before typing into the next
/// never trips it, short enough that a window left alone stops costing
/// frames while the user is away.
#[cfg(target_arch = "wasm32")]
const IDLE_THROTTLE_SECONDS: f32 = 0.5;

/// Whether a window event is the user doing something. These are exactly the
/// variants `InputHandler::handle_window_event` queues an input event for;
/// `Resized`, `ScaleFactorChanged` and `RedrawRequested` are window
/// management and must not hold the idle throttle off forever.
#[cfg(target_arch = "wasm32")]
fn is_input_event(event: &WindowEvent) -> bool {
    matches!(
        event,
        WindowEvent::KeyboardInput { .. }
            | WindowEvent::MouseInput { .. }
            | WindowEvent::CursorMoved { .. }
            | WindowEvent::CursorEntered { .. }
            | WindowEvent::CursorLeft { .. }
            | WindowEvent::MouseWheel { .. }
            | WindowEvent::Touch(_)
            | WindowEvent::Focused(false)
            | WindowEvent::Occluded(true)
    )
}

#[cfg(all(test, target_arch = "wasm32"))]
mod input_event_tests {
    use super::*;
    use winit::event::DeviceId;

    #[test]
    fn cursor_entry_and_exit_wake_the_idle_loop() {
        for event in [
            WindowEvent::CursorEntered { device_id: DeviceId::dummy() },
            WindowEvent::CursorLeft { device_id: DeviceId::dummy() },
        ] {
            assert!(is_input_event(&event));
        }
    }
}

/// Whether a mouse button is held right now. Read from the device state
/// rather than from events, because a held button whose pointer is parked —
/// a drag-scrub, a dock-resize grabber — emits nothing at all.
#[cfg(target_arch = "wasm32")]
fn mouse_button_held(input: &input::InputHandler) -> bool {
    use winit::event::MouseButton;
    [
        MouseButton::Left,
        MouseButton::Right,
        MouseButton::Middle,
        MouseButton::Back,
        MouseButton::Forward,
    ]
    .into_iter()
    .any(|button| input.mouse().is_button_pressed(button))
}

impl<G: Game> GameRunner<G> {
    pub(crate) fn dispatch_key_event(
        &mut self,
        key: KeyCode,
        state: ElementState,
        repeat: bool,
        window_size: Vec2,
    ) {
        if self.startup.holds_keys() {
            return;
        }
        if self.modal_input_active && state == ElementState::Pressed {
            return;
        }
        // A key can arrive before the first frame. Web assets may still be loading,
        // in which case the event reaches the input queue only.
        self.initialize_if_needed(window_size);
        if let Some(asset_manager) = &mut self.asset_manager {
            let mut context = super::build_context!(self, asset_manager, 0.0, window_size);
            context.key_auto_repeat = state == ElementState::Pressed && repeat;
            match state {
                ElementState::Pressed => self.game.on_key_pressed(key, &mut context),
                ElementState::Released => self.game.on_key_released(key, &mut context),
            }
            let outcome = context.into_outcome();
            self.absorb(outcome);
        }
    }

    /// One frame: update + render, honor exit requests, pace (native only),
    /// and re-arm the next redraw. Called from `about_to_wait` natively and
    /// from `RedrawRequested` on the web.
    fn drive_frame(&mut self, event_loop: &ActiveEventLoop) {
        // The page has been left (navigation/bfcache): the
        // browser may have already dropped the WebGPU device behind us, and
        // resuming would submit to a dead queue. Same fail-stop as device
        // loss.
        #[cfg(target_arch = "wasm32")]
        if crate::web::page_exited() {
            self.render_fatal = true;
        }
        // Fatal render failure (GPU device lost): stop the loop before it
        // touches the dead device again. Checked before AND after the frame
        // so at most one partial frame runs past the loss.
        if self.render_fatal {
            self.handle_render_fatal(event_loop);
            return;
        }
        self.update_and_render();
        if self.requests.exit {
            self.shutdown(event_loop);
            return;
        }
        if self.render_fatal {
            self.handle_render_fatal(event_loop);
            return;
        }
        // Enforce GameConfig::target_fps by sleeping out the frame budget
        // (no-op on wasm — requestAnimationFrame paces the loop).
        self.game_loop_manager.throttle();
        self.arm_next_frame();
    }

    /// Ask for the next frame. Natively that is unconditional — the platform
    /// drives the loop. On the web the loop re-arms itself, so a window that
    /// has gone quiet asks through the hidden-document pump's 100 ms timer
    /// instead and stops costing animation frames: the host permits that with
    /// `GameContext::set_idle_throttle_ok` (the editor permits it only while
    /// no simulation is running), and the elapsed-idle test keeps it from
    /// engaging between keystrokes in a burst.
    fn arm_next_frame(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        self.window_manager.request_redraw();

        #[cfg(target_arch = "wasm32")]
        {
            self.idle_seconds += self.game_loop_manager.delta_time();
            if mouse_button_held(&self.input) {
                self.idle_seconds = 0.0;
            }
            if self.requests.idle_throttle_ok && self.idle_seconds >= IDLE_THROTTLE_SECONDS {
                crate::web::note_idle(true);
                return;
            }
            crate::web::note_idle(false);
            self.window_manager.request_redraw();
        }
    }

    /// Record real user input: the idle clock restarts, and if the throttle
    /// had engaged, wake the loop now rather than at the pump's next tick —
    /// a hover highlight or a click that lands 100 ms late reads as a window
    /// that is laggy exactly when it is being used.
    #[cfg(target_arch = "wasm32")]
    fn note_input_activity(&mut self) {
        self.idle_seconds = 0.0;
        if crate::web::idle_active() {
            crate::web::note_idle(false);
            self.window_manager.request_redraw();
        }
    }

    /// The render path reported the GPU device lost. On the web, NOT
    /// re-arming `request_redraw` is what ends the rAF loop — the tab stays
    /// up with a reload message. Natively there is nothing left to show, so
    /// take the clean shutdown path (game notify, input persistence, exit).
    fn handle_render_fatal(&mut self, event_loop: &ActiveEventLoop) {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = event_loop;
            // A page that lost its device while idle-active or hidden would
            // otherwise pump a `WakeUp` every 100 ms forever: each one
            // re-enters here and returns before `arm_next_frame` ever runs, so
            // nothing else would clear the flags that keep the pump re-arming.
            // `note_render_fatal` covers the hidden case, which visibility
            // alone would otherwise keep alive even after `note_idle(false)`.
            crate::web::note_idle(false);
            crate::web::note_render_fatal();
            crate::web::set_boot_status(if crate::web::page_exited() {
                crate::web::PAGE_EXIT_STATUS
            } else {
                "Graphics device lost — reload the page to continue"
            });
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            log::error!("Graphics device lost — shutting down");
            self.shutdown(event_loop);
        }
    }

    /// The one place a new size reaches its three consumers — the tracked window size, the
    /// surface and camera, the game — so the boot's correction and the `Resized` event can
    /// never leave one of them behind.
    pub(super) fn resize_everything(&mut self, width: u32, height: u32) {
        self.window_manager.resize(width, height);
        self.render_manager.resize(width, height);
        self.game.on_resize(width, height);
    }

    /// Size the surface for the box the page shows the canvas in. A game keeps
    /// its configured size and the page scales the canvas, so the pointer,
    /// which the browser reports in the box's pixels, is scaled up to the
    /// surface's; the editor follows the box. Natively, or before the canvas
    /// has a box, the event's size is the window and is taken as it comes.
    /// Every path resizes unconditionally: natively the window manager
    /// already holds the physical size from creation, so an equality guard
    /// would skip the first `Resized` and leave the camera at the logical
    /// size on a HiDPI display. The boot's forcing resize is the one caller
    /// that must not come here (`renderer::shown_size` says why).
    pub(super) fn resize_for_shown_box(&mut self, event_width: u32, event_height: u32) {
        if self.touch.is_in_use() {
            let window = self.shown_size().unwrap_or((event_width, event_height));
            self.present_for_touch(window);
            return;
        }
        let (width, height) = match self.shown_size() {
            Some((box_width, box_height)) if self.config.surface_follows_web_box => {
                self.input.set_pointer_scale(1.0, 1.0);
                (box_width, box_height)
            }
            Some((box_width, box_height)) => {
                self.input.set_pointer_scale(
                    self.config.width as f32 / box_width as f32,
                    self.config.height as f32 / box_height as f32,
                );
                (self.config.width, self.config.height)
            }
            None => {
                self.input.set_pointer_scale(1.0, 1.0);
                (event_width, event_height)
            }
        };
        self.resize_everything(width, height);
    }

    /// The canvas's shown size on the web, `None` natively or before the canvas has a box.
    #[cfg(target_arch = "wasm32")]
    pub(super) fn shown_size(&self) -> Option<(u32, u32)> {
        self.window_manager.window().and_then(|window| renderer::shown_size(window))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn shown_size(&self) -> Option<(u32, u32)> {
        None
    }

    /// Clean shutdown: notify the game, persist preference slots with a bounded
    /// lock wait, tear the scene down, and exit the event loop. Shared by the
    /// window close button and game-requested exits (`GameContext::request_exit`).
    fn shutdown(&mut self, event_loop: &ActiveEventLoop) {
        self.game.on_exit();
        self.flush_preference_slots(0.0, Some(crate::user_settings::io::SHUTDOWN_LOCK_BOUND));
        let _ = self.scene.stop();
        let _ = self.scene.shutdown();
        // The browser tab stays open with the last frame frozen on the
        // canvas — say so instead of looking crashed.
        #[cfg(target_arch = "wasm32")]
        crate::web::set_boot_status("Game ended — reload the page to play again");
        event_loop.exit();
    }
}

impl<G: Game> ApplicationHandler<WakeUp> for GameRunner<G> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        // Only create window once
        if self.window_manager.is_created() {
            #[cfg(not(target_arch = "wasm32"))]
            self.resume_from_suspension(event_loop);
            return;
        }

        #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
        if std::env::var("INSICULOUS_BOOKMARKS").as_deref() == Ok("1") {
            self.harness.bookmarks = Some(crate::bookmarks::Bookmarks::recording());
        }

        // Create window using window manager
        let visible = !cfg!(all(feature = "player-menu", not(target_arch = "wasm32")));
        if let Err(e) = self.window_manager.create_with_visibility(event_loop, visible) {
            log::error!("Failed to create window: {}", e);
            event_loop.exit();
            return;
        }

        #[cfg(all(feature = "player-menu", not(target_arch = "wasm32")))]
        if let Some(window) = self.window_manager.window() {
            self.player_access.attach(event_loop, window);
        }

        // Initialize renderer: native blocks (pollster at the outer edge);
        // the web spawns the async wgpu setup and the frame driver adopts it
        // once it completes (game/web.rs).
        #[cfg(not(target_arch = "wasm32"))]
        if let Err(e) = self.init_renderer() {
            log::error!("Failed to initialize renderer: {}", e);
            event_loop.exit();
            return;
        }
        #[cfg(target_arch = "wasm32")]
        self.spawn_renderer_init();

        // Initialize scene lifecycle
        if let Err(e) = self.scene.initialize() {
            log::error!("Scene init error: {}", e);
        }
        if let Err(e) = self.scene.start() {
            log::error!("Scene start error: {}", e);
        }

        log::info!("Game started: {}", self.config.title);

        // Kick the first frame. Harmless natively (about_to_wait drives the
        // loop anyway); required on the web where RedrawRequested drives it.
        self.window_manager.request_redraw();
    }

    /// A phone has put the application away. The page guards its own leaving (`web`).
    #[cfg(not(target_arch = "wasm32"))]
    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
        self.suspend();
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        // Only handle events for our window
        if !self.window_manager.is_our_window(window_id) {
            return;
        }

        #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
        if self.harness.capture(&event, &self.input, &self.ui) {
            return;
        }

        #[cfg(all(feature = "player-menu", not(target_arch = "wasm32")))]
        if let Some(window) = self.window_manager.window() {
            self.player_access.event(window, &event);
        }

        // Forward to input handler, pumping gamepads and browser remote input before
        // serial-ordered window events so cross-device handoffs preserve arrival order.
        forward_window_event(&mut self.input, &event, |input| {
            self.gamepad_backend.pump(input);
            drain_browser_remote_input(input);
        });

        // Input is what the idle throttle is idle *of*.
        #[cfg(target_arch = "wasm32")]
        if is_input_event(&event) {
            self.note_input_activity();
        }

        // H7: the first activation gesture upgrades web audio. Must run
        // inside this synchronous DOM dispatch — and before on_key_pressed,
        // so audio is live for a handler that plays a sound (see game/web.rs).
        #[cfg(target_arch = "wasm32")]
        self.upgrade_audio_on_gesture(&event);

        match event {
            WindowEvent::CloseRequested => {
                if self.render_fatal || self.game.on_close_requested() {
                    self.shutdown(event_loop);
                }
            }
            WindowEvent::Resized(size) => {
                // On the web the event can carry the size the window was asked
                // for while the page holds the canvas box smaller, so the size
                // is settled against the box, not taken from the event.
                self.resize_for_shown_box(size.width, size.height);
            }
            // A covered desktop window is not a hidden page.
            #[cfg(target_arch = "wasm32")]
            WindowEvent::Occluded(hidden) => self.follow_page_visibility(hidden),
            WindowEvent::ScaleFactorChanged { scale_factor, inner_size_writer } => {
                // With touch controls the tracked size is the picture's, not the window's, and
                // asking for it would shrink the window to it.
                if self.touch.is_in_use() {
                    self.window_manager.set_scale_factor(scale_factor);
                } else {
                    self.window_manager.handle_scale_change(scale_factor, inner_size_writer);
                }
                log::info!("Scale factor changed to: {}", scale_factor);
            }
            WindowEvent::KeyboardInput { event, .. } => {
                // After a fatal device loss the game no longer updates or
                // renders; don't run key handlers either — one could reach
                // the dead GPU via ctx.assets. A web page that exited must
                // reject pre-frame keys too: handlers can persist progress.
                if self.render_fatal {
                    return;
                }
                #[cfg(target_arch = "wasm32")]
                if crate::web::page_exited() {
                    return;
                }
                if let Some(key) = input::convert_physical_key(event.physical_key) {
                    #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
                    if event.repeat && event.state == ElementState::Pressed {
                        if let Some(bookmarks) = &mut self.harness.bookmarks {
                            bookmarks.repeat_last(&self.input);
                        }
                    }
                    self.dispatch_key_event(key, event.state, event.repeat, self.window_size());
                }
            }
            WindowEvent::RedrawRequested => {
                // Native: rendering is driven from about_to_wait; nothing here.
                // Web: this IS the frame driver — request_redraw() maps to
                // requestAnimationFrame, so drive_frame re-arming itself is
                // the browser-paced loop.
                #[cfg(target_arch = "wasm32")]
                self.drive_frame(event_loop);
            }
            _ => {}
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, _event: WakeUp) {
        // The one frame driver a hidden document still has: `request_redraw`
        // is an animation frame there and never fires.
        #[cfg(target_arch = "wasm32")]
        self.drive_frame(event_loop);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = event_loop;
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // Native frame driver (unchanged behavior). On the web this callback
        // has no vsync pacing and stalls while occluded differently, so
        // frames are driven from RedrawRequested instead.
        #[cfg(not(target_arch = "wasm32"))]
        if !self.is_suspended() {
            self.drive_frame(event_loop);
        }
        #[cfg(target_arch = "wasm32")]
        let _ = event_loop;
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[allow(dead_code)]
#[path = "../web/remote_input.rs"]
pub(super) mod remote_input_bridge;

pub(super) fn drain_browser_remote_input(input: &mut input::InputHandler) {
    #[cfg(target_arch = "wasm32")]
    crate::web::remote_input::drain_remote_input(input);
    #[cfg(all(test, not(target_arch = "wasm32")))]
    remote_input_bridge::drain_remote_input(input);
    #[cfg(all(not(test), not(target_arch = "wasm32")))]
    let _ = input;
}

fn is_serial_ordered_window_event(event: &WindowEvent) -> bool {
    matches!(
        event,
        WindowEvent::KeyboardInput { .. }
            | WindowEvent::MouseInput { .. }
            | WindowEvent::Touch(_)
            | WindowEvent::Focused(false)
    )
}

fn forward_window_event(
    input: &mut input::InputHandler,
    event: &WindowEvent,
    pump_gamepads: impl FnOnce(&mut input::InputHandler),
) {
    if is_serial_ordered_window_event(event) {
        pump_gamepads(input);
    }
    input.handle_window_event(event);
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "serial_order_tests.rs"]
mod serial_order_tests;
