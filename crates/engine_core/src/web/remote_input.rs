//! JS-to-WASM host bridge for remote party-room controllers.
//!
//! The hosting page forwards decoded remote-controller packets into
//! [`set_remote_player_input`] and [`clear_remote_player`], and who is in the room into
//! [`set_remote_seats`], and what each guest chose into [`set_guest_identity`]. Events buffer in a
//! bounded thread-local queue until [`drain_remote_input`] transfers them into
//! [`input::InputHandler`] at the start of the next frame.

use std::cell::RefCell;
use std::collections::VecDeque;

use input::{InputEvent, InputHandler, PlayerId};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;

use crate::players::{PlayerColor, PlayerIdentity, SeatIdentities};

/// Cap on queued remote input events waiting for the next frame so a flooded
/// host bridge cannot grow unboundedly while a tab is throttled or hidden.
const MAX_PENDING_REMOTE_EVENTS: usize = 256;
/// Cap on queued room changes. They wait apart from input: a flood of packets into a hidden tab
/// must never push out the one report that a guest left.
const MAX_PENDING_SEAT_CHANGES: usize = 32;

/// Someone at this machine, as the page is told of them.
#[derive(serde::Serialize)]
struct LocalPlayer {
    seat: u8,
    label: String,
    color: PlayerColor,
}

thread_local! {
    static PENDING_REMOTE_EVENTS: RefCell<VecDeque<InputEvent>> =
        const { RefCell::new(VecDeque::new()) };
    static PENDING_SEAT_CHANGES: RefCell<VecDeque<u32>> =
        const { RefCell::new(VecDeque::new()) };
    /// The newest identity for each seat that has one waiting.
    static PENDING_IDENTITIES: RefCell<[Option<PlayerIdentity>; input::MAX_REMOTE_SEATS]> =
        const { RefCell::new([const { None }; input::MAX_REMOTE_SEATS]) };
    static LOCAL_PLAYERS: RefCell<Vec<LocalPlayer>> = const { RefCell::new(Vec::new()) };
}

fn host_page_exited() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        super::page_exited()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        false
    }
}

fn push_remote_event(event: InputEvent) {
    if host_page_exited() {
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
    #[cfg(target_arch = "wasm32")]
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
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub fn set_remote_player_input(seat: u8, action_mask: u32, move_x: f32, move_y: f32) {
    push_remote_event(InputEvent::RemotePlayerUpdated {
        player: PlayerId(seat),
        action_mask,
        move_x,
        move_y,
    });
}

/// Inject a remote controller state snapshot including continuous analog aim axes (`+1.0` = right / up).
///
/// Exported beside [`set_remote_player_input`] so existing bundles and hosts continue to work.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub fn set_remote_player_axes(
    seat: u8,
    action_mask: u32,
    move_x: f32,
    move_y: f32,
    aim_x: f32,
    aim_y: f32,
) {
    push_remote_event(InputEvent::RemotePlayerAxesUpdated {
        player: PlayerId(seat),
        action_mask,
        move_x,
        move_y,
        aim_x,
        aim_y,
    });
}

/// Immediately clear a remote controller seat on disconnect or kick.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub fn clear_remote_player(seat: u8) {
    push_remote_event(InputEvent::RemotePlayerCleared(PlayerId(seat)));
}

/// Cancel a lost grip before applying the next snapshot of this guest's surviving controls.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub fn cancel_remote_grip(seat: u8) {
    push_remote_event(InputEvent::RemoteGripCancelled(PlayerId(seat)));
}

/// Report which seats guests hold right now, bit `n` for seat `n`.
///
/// The page calls it on every change to the room. Input alone cannot say who is here: a guest
/// touching nothing sends nothing.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub fn set_remote_seats(seat_mask: u32) {
    if host_page_exited() {
        return;
    }
    PENDING_SEAT_CHANGES.with(|queue| {
        let mut queue = queue.borrow_mut();
        while queue.len() >= MAX_PENDING_SEAT_CHANGES {
            queue.pop_front();
        }
        queue.push_back(seat_mask);
    });
    // Both can change within one frame. What a guest who has just left was waiting to say would
    // otherwise be said for whoever takes the seat next.
    PENDING_IDENTITIES.with(|pending| {
        for (seat, slot) in pending.borrow_mut().iter_mut().enumerate() {
            if seat_mask & (1 << seat) == 0 {
                *slot = None;
            }
        }
    });
    wake_host();
}

/// Say who the guest in `seat` is: their code, their color id, and their saved look for this game as
/// JSON. An empty string is a choice not made.
///
/// Call it after [`set_remote_seats`] has reported the guest: taking a seat forgets whoever had it.
/// Call it again whenever the guest changes something, and as `set_guest_identity?.(…)`: bundles built
/// before it lack the export.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub fn set_guest_identity(seat: u8, code: &str, color: &str, look: &str) {
    if host_page_exited() {
        return;
    }
    let identity = PlayerIdentity::from_text(code, color, look);
    PENDING_IDENTITIES.with(|pending| {
        if let Some(slot) = pending.borrow_mut().get_mut(usize::from(seat)) {
            *slot = Some(identity);
        }
    });
    wake_host();
}

/// Who is playing at this machine, as JSON: `[{"seat":0,"label":"EM","color":"sky"}]`, with the label
/// and color the game draws them in. Empty until a mode with codes has seated someone.
///
/// The page holds guests against it, since only the game knows of a second player here. Call it as
/// `local_players?.()`: bundles built before it lack the export.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub fn local_players() -> String {
    LOCAL_PLAYERS.with(|players| serde_json::to_string(&*players.borrow()).unwrap_or_else(|_| "[]".to_owned()))
}

/// Keep what [`local_players`] answers with up to date.
pub(crate) fn report_local_players(identities: &SeatIdentities) {
    let players = identities.local_players().map(|player| LocalPlayer {
        seat: player.0,
        label: identities.label(player),
        color: identities.color(player),
    });
    LOCAL_PLAYERS.with(|reported| *reported.borrow_mut() = players.collect());
}

/// Seat the identities the page has sent. Runs once this frame's seat changes are in.
pub(crate) fn drain_seat_identities(identities: &mut SeatIdentities) {
    PENDING_IDENTITIES.with(|pending| {
        for (seat, slot) in pending.borrow_mut().iter_mut().enumerate() {
            if let Some(identity) = slot.take() {
                identities.set_guest(PlayerId(seat as u8), identity);
            }
        }
    });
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
