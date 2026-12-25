//! JS-to-WASM host bridge for remote party-room controllers.
//!
//! The hosting page forwards decoded remote-controller packets into
//! [`set_remote_player_input`] and [`clear_remote_player`], and who is in the room into
//! [`set_remote_seats`]. Events buffer in a
//! bounded thread-local queue until [`drain_remote_input`] transfers them into
//! [`input::InputHandler`] at the start of the next frame.

use std::cell::RefCell;
use std::collections::VecDeque;

use input::{InputEvent, InputHandler, PlayerId};
use wasm_bindgen::prelude::wasm_bindgen;

/// Cap on queued remote input events waiting for the next frame so a flooded
/// host bridge cannot grow unboundedly while a tab is throttled or hidden.
const MAX_PENDING_REMOTE_EVENTS: usize = 256;
/// Cap on queued room changes. They wait apart from input: a flood of packets into a hidden tab
/// must never push out the one report that a guest left.
const MAX_PENDING_SEAT_CHANGES: usize = 32;

thread_local! {
    static PENDING_REMOTE_EVENTS: RefCell<VecDeque<InputEvent>> =
        const { RefCell::new(VecDeque::new()) };
    static PENDING_SEAT_CHANGES: RefCell<VecDeque<u32>> =
        const { RefCell::new(VecDeque::new()) };
}

fn push_remote_event(event: InputEvent) {
    if super::page_exited() {
        return;
    }
    PENDING_REMOTE_EVENTS.with(|queue| {
        let mut queue = queue.borrow_mut();
        while queue.len() >= MAX_PENDING_REMOTE_EVENTS {
            queue.pop_front();
        }
        queue.push_back(event);
    });
    if super::idle_active() {
        let _ = super::send_wake_up();
    }
}

/// Inject a remote controller state snapshot for `seat` (`0`-based `PlayerId`).
///
/// `action_mask` uses the `REMOTE_ACTION_*` bitmask constants; movement bits
/// (`REMOTE_ACTION_MOVE_*`) are digital-only (dpad/buttons) and must not be
/// derived by thresholding `move_x`/`move_y`. `move_x` and `move_y` are
/// sanitized and clamped to `-1.0..=1.0` inside `input`.
#[wasm_bindgen]
pub fn set_remote_player_input(seat: u8, action_mask: u32, move_x: f32, move_y: f32) {
    push_remote_event(InputEvent::RemotePlayerUpdated {
        player: PlayerId(seat),
        action_mask,
        move_x,
        move_y,
    });
}

/// Immediately clear a remote controller seat on disconnect or kick.
#[wasm_bindgen]
pub fn clear_remote_player(seat: u8) {
    push_remote_event(InputEvent::RemotePlayerCleared(PlayerId(seat)));
}

/// Report which seats guests hold right now, bit `n` for seat `n`.
///
/// The page calls it on every change to the room. Input alone cannot say who is here: a guest
/// touching nothing sends nothing.
#[wasm_bindgen]
pub fn set_remote_seats(seat_mask: u32) {
    if super::page_exited() {
        return;
    }
    PENDING_SEAT_CHANGES.with(|queue| {
        let mut queue = queue.borrow_mut();
        while queue.len() >= MAX_PENDING_SEAT_CHANGES {
            queue.pop_front();
        }
        queue.push_back(seat_mask);
    });
    if super::idle_active() {
        let _ = super::send_wake_up();
    }
}

/// Drain every queued browser remote-input event into `input` before frame processing.
pub(crate) fn drain_remote_input(input: &mut InputHandler) {
    PENDING_SEAT_CHANGES.with(|queue| {
        for seat_mask in queue.borrow_mut().drain(..) {
            input.queue_event(InputEvent::RemoteSeatsChanged { seat_mask });
        }
    });
    PENDING_REMOTE_EVENTS.with(|queue| {
        let mut queue = queue.borrow_mut();
        while let Some(event) = queue.pop_front() {
            input.queue_event(event);
        }
    });
}
