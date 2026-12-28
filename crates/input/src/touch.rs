//! Fingers on the window, and the on-screen controls they hold.
//!
//! [`TouchState`] keeps two things. The contacts down now, each with the id the
//! platform gave it, and this frame's touch events in the order they came — both in
//! the cursor's coordinates. And one [`RemotePlayerState`] for the on-screen
//! controls: a host decides what a finger holds and writes the held actions here in
//! the vocabulary of the phone controller (`REMOTE_ACTION_*`), so an on-screen
//! button and a party-room button are the same thing to everything that reads
//! actions. The two are kept apart because their lives differ: a remote seat
//! outlives the window's focus and times out when silent, a finger does neither.

use glam::Vec2;
pub use winit::event::TouchPhase;

use crate::player::PlayerId;
use crate::remote::RemotePlayerState;

/// The player the on-screen controls belong to.
pub const TOUCH_PLAYER: PlayerId = PlayerId::P1;

/// One change to a finger, in cursor coordinates.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TouchEvent {
    /// The platform's id for this finger, the same from its start to its end.
    pub id: u64,
    /// What happened to it.
    pub phase: TouchPhase,
    /// Where, in the cursor's coordinates.
    pub position: Vec2,
}

/// A finger that is down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TouchContact {
    /// The platform's id for this finger.
    pub id: u64,
    /// Where it is, in the cursor's coordinates.
    pub position: Vec2,
}

/// The fingers on the window and the actions the on-screen controls hold.
#[derive(Debug, Clone, Default)]
pub struct TouchState {
    contacts: Vec<TouchContact>,
    events: Vec<TouchEvent>,
    event_serials: Vec<u32>,
    was_reset: bool,
    pub(crate) turned: bool,
    pub(crate) interrupted: u32,
    pub(crate) deferred_interruption: u32,
    controls: RemotePlayerState,
}

impl TouchState {
    /// Record one change stamped with its `InputHandler` event serial. A move or an end
    /// for a finger that is not down — one whose start came before the window lost focus —
    /// is dropped, so a finger resting through a focus change holds nothing until it is
    /// lifted and put down again.
    pub(crate) fn apply_at(&mut self, serial: u32, event: TouchEvent) {
        let known = self.contacts.iter().position(|contact| contact.id == event.id);
        match (event.phase, known) {
            (TouchPhase::Started, None) => {
                self.contacts.push(TouchContact { id: event.id, position: event.position });
            }
            (TouchPhase::Started | TouchPhase::Moved, Some(index)) => {
                self.contacts[index].position = event.position;
            }
            (TouchPhase::Ended | TouchPhase::Cancelled, Some(index)) => {
                self.contacts.remove(index);
            }
            (_, None) => return,
        }
        self.events.push(event);
        self.event_serials.push(serial);
    }

    /// The fingers down now, in the order they landed.
    pub fn contacts(&self) -> &[TouchContact] {
        &self.contacts
    }

    /// This frame's changes, oldest first.
    pub fn events(&self) -> &[TouchEvent] {
        &self.events
    }

    /// This frame's changes paired with their chronological `InputHandler` event serials.
    pub fn timed_events(&self) -> impl Iterator<Item = (u32, TouchEvent)> + '_ {
        self.event_serials.iter().copied().zip(self.events.iter().copied())
    }

    /// What the on-screen controls hold.
    pub fn controls(&self) -> &RemotePlayerState {
        &self.controls
    }

    /// True for one frame after the touch surface switches between portrait and landscape.
    pub fn turned(&self) -> bool {
        self.turned
    }

    /// Whether `release_all` ran since the end of the previous frame.
    pub fn was_reset(&self) -> bool {
        self.was_reset
    }

    /// Lift every finger and release every on-screen control, with no edge.
    pub(crate) fn release_all(&mut self) {
        self.contacts.clear();
        self.events.clear();
        self.event_serials.clear();
        self.interrupted |= self.controls.action_mask();
        self.was_reset = true;
        self.controls = RemotePlayerState::default();
    }

    pub(crate) fn hold_control_axes_at(
        &mut self,
        serial: u32,
        action_mask: u32,
        move_x: f32,
        move_y: f32,
        aim_x: f32,
        aim_y: f32,
    ) {
        self.controls
            .apply_axes_update_at(serial, action_mask, move_x, move_y, aim_x, aim_y);
    }

    pub(crate) fn clear_frame_state(&mut self) {
        self.events.clear();
        self.event_serials.clear();
        self.interrupted = std::mem::take(&mut self.deferred_interruption);
        self.was_reset = false;
        self.turned = false;
        self.controls.clear_frame_state();
    }
}

#[cfg(test)]
#[path = "touch_tests.rs"]
mod tests;
