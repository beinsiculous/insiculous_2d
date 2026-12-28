//! The pointer's coordinates, and the fingers that stand in for it.
//!
//! Child module of `input_handler` so it can reach the handler's private state.

use glam::Vec2;
use winit::dpi::PhysicalPosition;
use winit::event::MouseButton;

use super::{InputEvent, InputHandler};
use crate::player::PlayerId;
use crate::remote::RemotePlayerState;
use crate::touch::{TouchState, TOUCH_PLAYER};

impl InputHandler {
    /// Set the factor from reported pointer pixels to surface pixels, per
    /// axis; `(1.0, 1.0)` when the surface is the box the pointer is read in.
    /// A changed factor forgets the last position, because that position is
    /// in the old scale and the next move's delta against it would be a
    /// spike of the scale's difference, not a movement.
    pub fn set_pointer_scale(&mut self, x: f32, y: f32) {
        self.set_pointer_mapping((x, y), (0.0, 0.0));
    }

    /// [`Self::set_pointer_scale`] with `offset` taken off after the scale, for a
    /// picture drawn inside a larger surface.
    pub fn set_pointer_mapping(&mut self, scale: (f32, f32), offset: (f32, f32)) {
        if (self.pointer_scale, self.pointer_offset) != (scale, offset) {
            self.mouse.forget_position();
        }
        self.pointer_scale = scale;
        self.pointer_offset = offset;
    }

    /// Where the window's `position` falls in the picture the game draws.
    pub(super) fn map_pointer(&self, position: PhysicalPosition<f64>) -> Vec2 {
        Vec2::new(
            position.x as f32 * self.pointer_scale.0 - self.pointer_offset.0,
            position.y as f32 * self.pointer_scale.1 - self.pointer_offset.1,
        )
    }

    // ================== Touch ==================

    /// The fingers on the window and what the on-screen controls hold.
    pub fn touches(&self) -> &TouchState {
        &self.touches
    }

    /// Whether a finger has done something the next frame will be the first to see.
    pub fn is_touch_queued(&self) -> bool {
        self.event_queue.iter().any(|event| matches!(event, InputEvent::Touch(_)))
    }

    /// Set the actions the on-screen controls hold, as a mask of `REMOTE_ACTION_*`.
    /// Called once per finger change, so a press and a lift within one frame still
    /// leave the press's edge.
    pub fn hold_touch_controls(&mut self, action_mask: u32) {
        self.hold_touch_axes(action_mask, 0.0, 0.0, 0.0, 0.0);
    }

    /// Set the actions and analog move/aim axes held by the on-screen touch controls.
    pub fn hold_touch_axes(
        &mut self,
        action_mask: u32,
        move_x: f32,
        move_y: f32,
        aim_x: f32,
        aim_y: f32,
    ) {
        let serial = self.allocate_serial();
        self.hold_touch_axes_at(serial, action_mask, move_x, move_y, aim_x, aim_y);
    }

    /// Set the actions and analog move/aim axes held by the on-screen touch controls,
    /// stamped with the chronological `serial` of the touch event that caused them.
    pub fn hold_touch_axes_at(
        &mut self,
        serial: u32,
        action_mask: u32,
        move_x: f32,
        move_y: f32,
        aim_x: f32,
        aim_y: f32,
    ) {
        self.touches
            .hold_control_axes_at(serial, action_mask, move_x, move_y, aim_x, aim_y);
    }

    /// Lift every finger and release every on-screen control, for a host whose
    /// picture moved under them. A touch still in the queue was aimed at the old picture,
    /// so it goes too.
    pub fn release_touches(&mut self) {
        self.event_queue.retain(|event| !matches!(event, InputEvent::Touch(_)));
        self.touches.release_all();
    }

    /// Put the cursor at `position` with no movement, as a finger lands.
    pub fn place_cursor(&mut self, position: Vec2) {
        self.mouse.forget_position();
        self.mouse.update_position(position.x, position.y);
    }

    /// Move the cursor to `position` as a drag does, and scroll with it by `notches`.
    pub fn drag_cursor(&mut self, position: Vec2, notches: f32) {
        self.mouse.update_position(position.x, position.y);
        self.mouse.update_wheel_delta(notches);
    }

    /// Click the left button at `position`: down and up again within this frame.
    /// A left button already held by a mouse is that mouse's, so the click is dropped.
    pub fn click_at(&mut self, position: Vec2) {
        self.next_event_serial = self.next_event_serial.saturating_add(1);
        let serial = self.next_event_serial;
        self.click_at_serial(serial, position);
    }

    /// Click the left button at `position` stamped at `serial` so cross-device
    /// ordering queries see synthetic touch taps in chronological order.
    pub fn click_at_serial(&mut self, serial: u32, position: Vec2) {
        let source = crate::input_mapping::InputSource::Mouse(MouseButton::Left);
        if self.mouse.is_button_pressed(MouseButton::Left)
            || self.is_source_active_at_serial(&source, serial)
        {
            return;
        }
        self.place_cursor(position);
        let before_press = self.is_source_pressed(&source);
        self.mouse.handle_button_press(MouseButton::Left);
        self.record_source_transition(serial, source, before_press);
        let before_release = self.is_source_pressed(&source);
        self.mouse.handle_button_release(MouseButton::Left);
        self.record_source_transition(serial, source, before_release);
    }

    /// The controls drawn on this machine's own touch screen.
    pub(crate) fn on_screen_controls(&self) -> &RemotePlayerState {
        self.touches.controls()
    }

    /// Every controller that speaks for `player` in the phone controller's vocabulary:
    /// their party-room seat, and the on-screen controls if those are theirs.
    pub(crate) fn controllers_of(&self, player: PlayerId) -> impl Iterator<Item = &RemotePlayerState> {
        let on_screen = (player == TOUCH_PLAYER).then(|| self.on_screen_controls());
        self.remote_players.player(player).into_iter().chain(on_screen)
    }
}

impl InputHandler {
    /// A rotation invalidates all contacts and leaves local play waiting for the player.
    pub fn turn_touch_surface(&mut self) {
        self.touches.turned = true;
        self.release_touches();
    }

    /// A modal takes ownership after the game has already consumed this frame's input.
    pub fn retire_touches_after_update(&mut self) {
        self.touches.deferred_interruption |= self.touches.controls().action_mask();
        self.release_touches();
    }
}
