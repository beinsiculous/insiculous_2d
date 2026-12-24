//! JS-to-WASM host bridge for remote party-room controllers.
//!
//! The hosting page forwards decoded remote-controller packets into
//! [`set_remote_player_input`] and [`clear_remote_player`]. Events buffer in a
//! bounded thread-local queue until [`drain_remote_input`] transfers them into
//! [`input::InputHandler`] at the start of the next frame.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use input::{InputEvent, InputHandler, PlayerId};
use wasm_bindgen::prelude::wasm_bindgen;

/// Cap on queued remote input events waiting for the next frame so a flooded
/// host bridge cannot grow unboundedly while a tab is throttled or hidden.
const MAX_PENDING_REMOTE_EVENTS: usize = 256;

thread_local! {
    // Keep the latest membership out of the packet queue so a burst of input
    // cannot evict the only notification of a join or disconnect.
    static PENDING_ROOM_GUESTS: Cell<Option<[bool; 2]>> = const { Cell::new(None) };
    static PENDING_REMOTE_EVENTS: RefCell<VecDeque<InputEvent>> =
        const { RefCell::new(VecDeque::new()) };
}

/// Assign the two room seats until the host reports a change. Older bundles
/// may lack this export. Send both flags false when the room closes.
#[wasm_bindgen]
pub fn set_room_guests(first: bool, second: bool) {
    if !super::page_exited() {
        PENDING_ROOM_GUESTS.set(Some([first, second]));
        wake_host();
    }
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
    wake_host();
}

fn wake_host() {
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

/// Drain every queued browser remote-input event into `input` before frame processing.
pub(crate) fn drain_remote_input(input: &mut InputHandler) {
    if let Some(guests) = PENDING_ROOM_GUESTS.take() {
        input.queue_event(InputEvent::RoomGuestsChanged(guests));
    }
    PENDING_REMOTE_EVENTS.with(|queue| {
        let mut queue = queue.borrow_mut();
        while let Some(event) = queue.pop_front() {
            input.queue_event(event);
        }
    });
}
