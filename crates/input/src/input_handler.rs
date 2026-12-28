//! Unified input handling.
//!
//! [`InputHandler`] owns raw device state: keyboard, mouse, and gamepads.
//! Semantic action mapping lives in [`crate::InputMapping`], which games own
//! and evaluate against this handler's state.
//!
//! # Frame Lifecycle
//!
//! The input system follows a specific frame lifecycle:
//!
//! 1. **Event Collection** (automatic): Window events are queued via `handle_window_event()`
//! 2. **Event Processing** (start of frame): Call `process_queued_events()`, then
//!    `advance_remote_timeouts(wall_delta_seconds)` when remote controllers are active
//! 3. **Game Logic**: Read input state via `is_key_pressed()`, `InputMapping::is_active()`, etc.
//! 4. **State Reset** (end of frame): Call `end_frame()` to clear per-frame state
//!    (just_pressed/just_released flags, mouse movement and wheel deltas)
//!
//! ```
//! use input::{InputHandler, InputEvent};
//! use winit::keyboard::KeyCode;
//!
//! let mut input = InputHandler::new();
//! # input.queue_event(InputEvent::KeyPressed(KeyCode::Space));
//!
//! // Typical frame loop:
//! input.process_queued_events();  // Process this frame's input
//! // ... game logic reads input state ...
//! assert!(input.is_key_just_pressed(KeyCode::Space));
//! input.end_frame();              // Clear per-frame state for next frame
//! assert!(!input.is_key_just_pressed(KeyCode::Space));
//! ```
//!
//! For simple use cases, `update()` combines steps 2 and 4 into one call.

mod pointer;
mod queries;

use crate::gamepad::GamepadManager;
use crate::input_mapping::InputSource;
use crate::keyboard::{convert_physical_key, KeyboardState};
use crate::mouse::MouseState;
use crate::player::PlayerId;
use crate::remote::RemotePlayerManager;
use crate::touch::{TouchEvent, TouchState};
use std::collections::VecDeque;
use winit::event::{ElementState, WindowEvent};
use winit::keyboard::KeyCode;

/// Pixels a mouse wheel notch reports where the platform sends pixels
/// instead of lines. A browser notch is 100 px, and both scales in front of
/// this value — the viewport's per-frame zoom clamp and the panels' scroll
/// step — are notches, so normalizing to a notch keeps a trackpad's finger
/// travel about 1:1 with the content instead of six times too fast.
const SCROLL_PIXELS_PER_NOTCH: f32 = 100.0;

/// Input events that can be queued for processing.
///
/// Uses winit's `KeyCode` and `MouseButton` directly, by decision: no
/// conversion layer. If another windowing backend ever arrives, the mapping
/// goes at the boundary in [`InputHandler::handle_window_event`].
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum InputEvent {
    /// Keyboard key pressed
    KeyPressed(winit::keyboard::KeyCode),
    /// Keyboard key released
    KeyReleased(winit::keyboard::KeyCode),
    /// Mouse button pressed
    MouseButtonPressed(winit::event::MouseButton),
    /// Mouse button released
    MouseButtonReleased(winit::event::MouseButton),
    /// Mouse moved to position
    MouseMoved(f32, f32),
    /// Cursor entered the window, even if its coordinates did not change.
    CursorEntered,
    /// Cursor left the window; its last position is outside every widget.
    CursorLeft,
    /// Mouse wheel scrolled
    MouseWheelScrolled(f32),
    /// Gamepad button pressed
    GamepadButtonPressed(u32, crate::gamepad::GamepadButton),
    /// Gamepad button released
    GamepadButtonReleased(u32, crate::gamepad::GamepadButton),
    /// Gamepad axis updated
    GamepadAxisUpdated(u32, crate::gamepad::GamepadAxis, f32),
    /// Gamepad connected (backends emit this; pads also auto-register on
    /// their first button/axis event)
    GamepadConnected(u32),
    /// Gamepad disconnected. Drops the pad's state, so all of its sources
    /// read released afterwards — no just-released edge is emitted.
    GamepadDisconnected(u32),
    /// Remote controller updated a player's held actions and analog movement axes.
    RemotePlayerUpdated {
        /// Target player slot.
        player: PlayerId,
        /// Bitmask of held actions (`REMOTE_ACTION_*` constants).
        action_mask: u32,
        /// Horizontal analog axis in `-1.0..=1.0`.
        move_x: f32,
        /// Vertical analog axis in `-1.0..=1.0` (`+1.0` = up).
        move_y: f32,
    },
    /// Remote controller updated a player's held actions, movement axes, and continuous aim axes.
    RemotePlayerAxesUpdated {
        /// Target player slot.
        player: PlayerId,
        /// Bitmask of held actions (`REMOTE_ACTION_*` constants).
        action_mask: u32,
        /// Horizontal analog movement axis in `-1.0..=1.0`.
        move_x: f32,
        /// Vertical analog movement axis in `-1.0..=1.0` (`+1.0` = up).
        move_y: f32,
        /// Horizontal analog aim axis in `-1.0..=1.0`.
        aim_x: f32,
        /// Vertical analog aim axis in `-1.0..=1.0` (`+1.0` = up).
        aim_y: f32,
    },
    /// Remote controller disconnected or left its seat; drops held state immediately.
    RemotePlayerCleared(PlayerId),
    /// Cancel only after the guest loses both grip sources. Other actions stay held.
    RemoteGripCancelled(PlayerId),
    /// The room's guests, one bit per seat: who is connected, whether or not they press anything.
    RemoteSeatsChanged { seat_mask: u32 },
    /// A finger on the window changed, in the cursor's coordinates.
    Touch(TouchEvent),
    /// Window lost focus. Clears every held key, mouse button, and gamepad
    /// hold without emitting `just_released` edges, and sets [`InputHandler::focus_lost`]
    /// for the current frame.
    FocusLost,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum InterruptedDevice {
    LocalFocus,
    Pad(u32),
    Seat(PlayerId),
}

/// A unified handler for all input device state
#[derive(Debug)]
pub struct InputHandler {
    /// Keyboard state
    keyboard: KeyboardState,
    /// Mouse state
    mouse: MouseState,
    /// Gamepad manager
    gamepads: GamepadManager,
    /// Remote player controller overlay (isolated from local devices and hardware pads)
    remote_players: RemotePlayerManager,
    // An idle controller releases its buttons without surrendering the guest's seat.
    /// Fingers on the window and the on-screen controls they hold
    touches: TouchState,
    /// Event queue for buffering input events
    event_queue: VecDeque<InputEvent>,
    /// The factor from the pixels the window reports the pointer in to the
    /// pixels the surface is drawn in, per axis. On the web the browser
    /// reports the pointer in the canvas's shown box, and a game whose
    /// surface keeps its configured size while the page scales the canvas
    /// would otherwise read every click short of where it landed.
    pointer_scale: (f32, f32),
    /// What is taken off after the scale, for a picture that starts inside the
    /// surface instead of at its corner.
    pointer_offset: (f32, f32),
    /// Monotonic counter stamped on each processed event within a frame so
    /// cross-device handoffs can compare exact chronological order.
    next_event_serial: u32,
    /// Local input-source press/release transitions observed this frame as
    /// `(serial, source, active_after)`.
    local_transitions: Vec<(u32, InputSource, bool)>,
    pub(crate) disconnected_sources: Vec<InputSource>,
    pub(crate) interruption_serials: Vec<(InterruptedDevice, u32)>,
    /// Whether the window lost focus during this frame's event batch.
    focus_lost: bool,
}

impl Default for InputHandler {
    fn default() -> Self {
        Self {
            keyboard: KeyboardState::default(),
            mouse: MouseState::default(),
            gamepads: GamepadManager::default(),
            remote_players: RemotePlayerManager::default(),
            touches: TouchState::default(),
            event_queue: VecDeque::new(),
            pointer_scale: (1.0, 1.0),
            pointer_offset: (0.0, 0.0),
            next_event_serial: 0,
            local_transitions: Vec::new(),
            disconnected_sources: Vec::new(),
            interruption_serials: Vec::new(),
            focus_lost: false,
        }
    }
}

impl InputHandler {
    /// Create a new input handler
    pub fn new() -> Self {
        Self::default()
    }

    // ================== Event Queue ==================

    /// Queue an input event for later processing
    pub fn queue_event(&mut self, event: InputEvent) {
        self.event_queue.push_back(event);
    }

    /// Read a held key as of the current window event, before the queued
    /// input is applied at frame start.
    pub fn key_down_with_queued_events(&self, key: KeyCode) -> bool {
        self.event_queue.iter().rev().find_map(|event| match *event {
            InputEvent::KeyPressed(pressed) if pressed == key => Some(true),
            InputEvent::KeyReleased(released) if released == key => Some(false),
            InputEvent::FocusLost => Some(false),
            _ => None,
        }).unwrap_or_else(|| self.keyboard.is_key_pressed(key))
    }

    /// Process all queued input events, updating input state.
    ///
    /// Call this at the **start** of each frame, before reading input state.
    /// This processes all events that were queued via `handle_window_event()`
    /// since the last call, updating keyboard, mouse, and gamepad state.
    ///
    /// After calling this, you can read current input state via methods like
    /// `is_key_pressed()`, `is_key_just_pressed()`, or evaluate actions via
    /// [`crate::InputMapping`].
    ///
    /// At the end of the frame, call `end_frame()` to reset per-frame state.
    pub fn process_queued_events(&mut self) {
        while let Some(event) = self.event_queue.pop_front() {
            self.process_event(event);
        }
    }

    /// Borrow the pending frame in dispatch order without consuming gameplay input.
    pub fn queued_events(&self) -> impl ExactSizeIterator<Item = &InputEvent> {
        self.event_queue.iter()
    }

    fn allocate_serial(&mut self) -> u32 {
        self.next_event_serial = self.next_event_serial.saturating_add(1);
        self.next_event_serial
    }

    pub(crate) fn local_transitions(&self) -> &[(u32, InputSource, bool)] {
        &self.local_transitions
    }

    fn push_local_transition(&mut self, serial: u32, source: InputSource, active_after: bool) {
        let index = self
            .local_transitions
            .partition_point(|&(existing_serial, _, _)| existing_serial <= serial);
        self.local_transitions.insert(index, (serial, source, active_after));
    }

    pub(crate) fn is_source_active_at_serial(&self, source: &InputSource, target_serial: u32) -> bool {
        let mut active = self.was_source_pressed_at_frame_start(source);
        for &(serial, ref transition_source, next_active) in &self.local_transitions {
            if serial > target_serial {
                break;
            }
            if transition_source == source {
                active = next_active;
            }
        }
        active
    }

    fn record_source_transition(&mut self, serial: u32, source: InputSource, before: bool) {
        let after = self.is_source_pressed(&source);
        if after != before {
            self.push_local_transition(serial, source, after);
        }
    }

    /// Process a single input event
    fn process_event(&mut self, event: InputEvent) {
        let serial = self.allocate_serial();
        match event {
            InputEvent::KeyPressed(key) => {
                let source = InputSource::Keyboard(key);
                let before = self.is_source_pressed(&source);
                self.keyboard.handle_key_press(key);
                self.record_source_transition(serial, source, before);
            }
            InputEvent::KeyReleased(key) => {
                let source = InputSource::Keyboard(key);
                let before = self.is_source_pressed(&source);
                self.keyboard.handle_key_release(key);
                self.record_source_transition(serial, source, before);
            }
            InputEvent::MouseButtonPressed(button) => {
                let source = InputSource::Mouse(button);
                let before = self.is_source_pressed(&source);
                self.mouse.handle_button_press(button);
                self.record_source_transition(serial, source, before);
            }
            InputEvent::MouseButtonReleased(button) => {
                let source = InputSource::Mouse(button);
                let before = self.is_source_pressed(&source);
                self.mouse.handle_button_release(button);
                self.record_source_transition(serial, source, before);
            }
            InputEvent::MouseMoved(x, y) => {
                self.mouse.update_position(x, y);
            }
            InputEvent::CursorEntered => {
                self.mouse.handle_cursor_entered();
            }
            InputEvent::CursorLeft => {
                self.mouse.handle_cursor_left();
            }
            InputEvent::MouseWheelScrolled(delta) => {
                self.mouse.update_wheel_delta(delta);
            }
            InputEvent::GamepadButtonPressed(id, button) => {
                let source = InputSource::Gamepad(id, button);
                let before = self.is_source_pressed(&source);
                self.gamepads.get_or_register(id).handle_button_press(button);
                self.record_source_transition(serial, source, before);
            }
            InputEvent::GamepadButtonReleased(id, button) => {
                let source = InputSource::Gamepad(id, button);
                let before = self.is_source_pressed(&source);
                self.gamepads.get_or_register(id).handle_button_release(button);
                self.record_source_transition(serial, source, before);
            }
            InputEvent::GamepadAxisUpdated(id, axis, value) => {
                let pos_source = InputSource::GamepadAxis(id, axis, crate::gamepad::AxisDirection::Positive);
                let neg_source = InputSource::GamepadAxis(id, axis, crate::gamepad::AxisDirection::Negative);
                let pos_before = self.is_source_pressed(&pos_source);
                let neg_before = self.is_source_pressed(&neg_source);
                let trigger_button = match axis {
                    crate::gamepad::GamepadAxis::LeftTrigger => Some(InputSource::Gamepad(id, crate::gamepad::GamepadButton::LeftTrigger)),
                    crate::gamepad::GamepadAxis::RightTrigger => Some(InputSource::Gamepad(id, crate::gamepad::GamepadButton::RightTrigger)),
                    _ => None,
                };
                let trigger_before = trigger_button.as_ref().map(|source| self.is_source_pressed(source));
                self.gamepads.get_or_register(id).update_axis_at(serial, axis, value);
                self.record_source_transition(serial, pos_source, pos_before);
                self.record_source_transition(serial, neg_source, neg_before);
                if let (Some(source), Some(before)) = (trigger_button, trigger_before) {
                    self.record_source_transition(serial, source, before);
                }
            }
            InputEvent::GamepadConnected(id) => {
                self.gamepads.register_gamepad(id);
            }
            InputEvent::GamepadDisconnected(id) => {
                self.interruption_serials.push((InterruptedDevice::Pad(id), serial));
                for released_source in self.gamepads.unregister_gamepad_at(id, serial) {
                    self.disconnected_sources.push(released_source);
                    self.push_local_transition(serial, released_source, false);
                }
            }
            InputEvent::RemotePlayerUpdated {
                player,
                action_mask,
                move_x,
                move_y,
            } => {
                self.remote_players
                    .update_player_axes_at(serial, player, action_mask, (move_x, move_y), (0.0, 0.0));
            }
            InputEvent::RemotePlayerAxesUpdated {
                player,
                action_mask,
                move_x,
                move_y,
                aim_x,
                aim_y,
            } => {
                self.remote_players
                    .update_player_axes_at(serial, player, action_mask, (move_x, move_y), (aim_x, aim_y));
            }
            InputEvent::RemoteSeatsChanged { seat_mask } => {
                self.remote_players.set_connected_seats(seat_mask);
            }
            InputEvent::RemoteGripCancelled(player) => {
                self.interruption_serials.push((InterruptedDevice::Seat(player), serial));
                self.remote_players.cancel_grip(player, serial);
            }
            InputEvent::RemotePlayerCleared(player) => {
                self.interruption_serials.push((InterruptedDevice::Seat(player), serial));
                self.remote_players.clear_player(player);
            }
            InputEvent::Touch(event) => {
                self.touches.apply_at(serial, event);
            }
            InputEvent::FocusLost => {
                self.interruption_serials.push((InterruptedDevice::LocalFocus, serial));
                self.touches.release_all();
                self.disconnected_sources.extend(self.keyboard.held_sources());
                self.disconnected_sources.extend(self.mouse.held_sources());
                for id in self.gamepads.connected_ids() {
                    self.disconnected_sources.extend(self.gamepads.get_or_register(id).disconnect_at(id, serial));
                }
                self.keyboard.clear_held();
                self.mouse.clear_held();
                self.gamepads.clear_held();
                self.local_transitions.clear();
                // Remote controllers stay live when the host window loses focus
                // (for example, clicking chat during a screenshared party game);
                // dropped connections clear via `RemotePlayerCleared` or timeout.
                self.focus_lost = true;
            }
        }
    }

    /// Handle a window event by queuing it for later processing
    pub fn handle_window_event(&mut self, event: &WindowEvent) {
        match event {
            WindowEvent::KeyboardInput { event, .. } => {
                if let Some(key_code) = convert_physical_key(event.physical_key) {
                    let input_event = match event.state {
                        ElementState::Pressed => InputEvent::KeyPressed(key_code),
                        ElementState::Released => InputEvent::KeyReleased(key_code),
                    };
                    self.queue_event(input_event);
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let input_event = match state {
                    ElementState::Pressed => InputEvent::MouseButtonPressed(*button),
                    ElementState::Released => InputEvent::MouseButtonReleased(*button),
                };
                self.queue_event(input_event);
            }
            WindowEvent::CursorMoved { position, .. } => {
                let position = self.map_pointer(*position);
                self.queue_event(InputEvent::MouseMoved(position.x, position.y));
            }
            WindowEvent::Touch(touch) => {
                self.queue_event(InputEvent::Touch(TouchEvent {
                    id: touch.id,
                    phase: touch.phase,
                    position: self.map_pointer(touch.location),
                }));
            }
            WindowEvent::CursorEntered { .. } => {
                self.queue_event(InputEvent::CursorEntered);
            }
            WindowEvent::CursorLeft { .. } => {
                self.queue_event(InputEvent::CursorLeft);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                // Normalize both variants to notches so scroll speed is
                // consistent across mice (LineDelta) and trackpads (PixelDelta)
                let scroll_delta = match delta {
                    winit::event::MouseScrollDelta::LineDelta(_, y) => *y,
                    winit::event::MouseScrollDelta::PixelDelta(position) => {
                        position.y as f32 / SCROLL_PIXELS_PER_NOTCH
                    }
                };
                self.queue_event(InputEvent::MouseWheelScrolled(scroll_delta));
            }
            WindowEvent::Focused(false) => {
                self.queue_event(InputEvent::FocusLost);
            }
            _ => {
                // Other events can be ignored for now
            }
        }
    }

    // ================== Frame Lifecycle ==================

    /// Convenience method that processes events and resets state in one call.
    ///
    /// This is equivalent to calling `process_queued_events()` followed by `end_frame()`.
    /// It does **not** call [`Self::advance_remote_timeouts`]; hosts using remote
    /// controllers should drive the two-step lifecycle and call
    /// `advance_remote_timeouts(wall_delta_seconds)` between them.
    /// Use this for simple applications where you don't need fine-grained control over
    /// when events are processed vs when state is reset.
    ///
    /// For most game loops, prefer the two-step approach:
    /// ```
    /// # use input::InputHandler;
    /// # let mut input = InputHandler::new();
    /// input.process_queued_events();  // At start of frame
    /// // ... game logic ...
    /// input.end_frame();              // At end of frame
    /// ```
    pub fn update(&mut self) {
        self.process_queued_events();
        self.end_frame();
    }

    /// Reset per-frame input state for the next frame.
    ///
    /// Clears "just pressed" / "just released" flags and per-frame mouse
    /// deltas (movement, wheel). Call this at the **end** of each frame,
    /// after all game logic has had a chance to check input state.
    ///
    /// ```
    /// # use input::{InputHandler, InputEvent};
    /// # use winit::keyboard::KeyCode;
    /// # let mut input = InputHandler::new();
    /// # let mut player_jumped = false;
    /// // Start of frame
    /// input.process_queued_events();
    ///
    /// // Game logic - can check is_key_just_pressed(), etc.
    /// if input.is_key_just_pressed(KeyCode::Space) {
    ///     player_jumped = true;
    /// }
    ///
    /// // End of frame - reset for next frame
    /// input.end_frame();
    /// # let _ = player_jumped;
    /// ```
    pub fn end_frame(&mut self) {
        self.keyboard.clear_frame_state();
        self.mouse.clear_frame_state();
        self.gamepads.clear_frame_state();
        self.remote_players.clear_frame_state();
        self.touches.clear_frame_state();
        self.local_transitions.clear();
        self.next_event_serial = 0;
        self.disconnected_sources.clear();
        self.interruption_serials.clear();
        self.focus_lost = false;
    }

    /// Mark only actions lost with a cancelled finger. Other fingers keep their own controls.
    pub fn interrupt_touch_actions(&mut self, serial: u32, lost_actions: u32) {
        if lost_actions != 0 {
            self.interruption_serials.push((InterruptedDevice::Seat(crate::touch::TOUCH_PLAYER), serial));
        }
        self.touches.interrupted |= lost_actions;
    }

    /// Age silent remote player seats and auto-release any that timed out.
    ///
    /// Call once per frame after [`Self::process_queued_events`] so fresh updates
    /// received on this frame reset their timers before expiry is checked.
    pub fn advance_remote_timeouts(&mut self, delta_seconds: f32) {
        self.remote_players.advance_timeouts(delta_seconds);
    }

    /// Whether the window lost focus during this frame's event batch.
    pub fn focus_lost(&self) -> bool {
        self.focus_lost
    }

    /// Whether any key, any mouse button or any button on any pad went down this
    /// frame — "press anything", as a startup card's skip reads it. Axes, mouse
    /// motion and the wheel are not presses.
    pub fn any_just_pressed(&self) -> bool {
        !self.keyboard.just_pressed_keys().is_empty()
            || !self.mouse.just_pressed_buttons().is_empty()
            || self.gamepads.iter().any(|(_, pad)| !pad.just_pressed_buttons().is_empty())
            || self.remote_players.any_just_activated()
            || self.touches.controls().any_just_activated()
    }

    /// Return a frame snapshot with all mouse buttons and wheel delta cleared,
    /// keeping keyboard, gamepad, remote player, pointer coordinates, and
    /// focus-loss signal intact.
    pub fn without_mouse_buttons(&self) -> Self {
        Self {
            keyboard: self.keyboard.clone(),
            mouse: self.mouse.without_buttons(),
            gamepads: self.gamepads.clone(),
            remote_players: self.remote_players.clone(),
            touches: self.touches.clone(),
            event_queue: VecDeque::new(),
            pointer_scale: self.pointer_scale,
            pointer_offset: self.pointer_offset,
            next_event_serial: self.next_event_serial,
            local_transitions: self
                .local_transitions
                .iter()
                .filter(|(_, source, _)| !matches!(source, InputSource::Mouse(_)))
                .cloned()
                .collect(),
            disconnected_sources: self.disconnected_sources.clone(),
            interruption_serials: self.interruption_serials.clone(),
            focus_lost: self.focus_lost,
        }
    }
}
