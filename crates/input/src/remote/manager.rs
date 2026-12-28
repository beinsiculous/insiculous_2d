//! Multi-seat remote controller registry and silence-timeout management.
//!
//! Child module of `remote` so per-seat state transitions and room-level seat
//! tracking each stay concise and focused.

use std::collections::HashMap;

use super::{RemotePlayerState, DEFAULT_REMOTE_INPUT_TIMEOUT_SECONDS};
use crate::player::PlayerId;

/// Most seats a room has, one bit each in the mask the hosting page reports.
pub const MAX_REMOTE_SEATS: usize = 8;

/// Whether a guest holds a seat, which its input cannot say: a guest whose thumbs are still
/// sends nothing, and a silent one is not a departed one.
#[derive(Debug, Clone, Copy, Default)]
struct SeatOccupancy {
    connected: bool,
    cleared: bool,
    just_connected: bool,
    seconds_since_left: Option<f32>,
}

/// Manages active remote controller seats and stale-connection timeouts.
#[derive(Debug, Clone)]
pub struct RemotePlayerManager {
    players: HashMap<PlayerId, RemotePlayerState>,
    interrupted: HashMap<PlayerId, u32>,
    timeout_seconds: f32,
    seats: [SeatOccupancy; MAX_REMOTE_SEATS],
}

impl Default for RemotePlayerManager {
    fn default() -> Self {
        Self {
            players: HashMap::new(),
            interrupted: HashMap::new(),
            timeout_seconds: DEFAULT_REMOTE_INPUT_TIMEOUT_SECONDS,
            seats: [SeatOccupancy::default(); MAX_REMOTE_SEATS],
        }
    }
}

impl RemotePlayerManager {
    /// Create a manager with the default [`DEFAULT_REMOTE_INPUT_TIMEOUT_SECONDS`] timeout.
    pub fn new() -> Self {
        Self::default()
    }

    /// Apply a state update for `player`, registering the seat on first arrival.
    pub fn update_player(
        &mut self,
        player: PlayerId,
        action_mask: u32,
        move_x: f32,
        move_y: f32,
    ) {
        self.update_player_axes(player, action_mask, move_x, move_y, 0.0, 0.0);
    }

    /// Apply a state update with continuous analog aim axes for `player`.
    pub fn update_player_axes(
        &mut self,
        player: PlayerId,
        action_mask: u32,
        move_x: f32,
        move_y: f32,
        aim_x: f32,
        aim_y: f32,
    ) {
        self.players
            .entry(player)
            .or_default()
            .apply_axes_update(action_mask, move_x, move_y, aim_x, aim_y);
    }

    /// Apply a state update stamped with an `InputHandler` event serial for
    /// chronological cross-device handoff checks within one frame.
    pub(crate) fn update_player_axes_at(
        &mut self,
        serial: u32,
        player: PlayerId,
        action_mask: u32,
        movement: (f32, f32),
        aim: (f32, f32),
    ) {
        self.players
            .entry(player)
            .or_default()
            .apply_axes_update_at(serial, action_mask, movement.0, movement.1, aim.0, aim.1);
    }

    pub(crate) fn cancel_grip(&mut self, player: PlayerId, serial: u32) {
        if let Some(state) = self.players.get_mut(&player) {
            let grip = super::REMOTE_ACTION_1 | super::REMOTE_ACTION_AIM_HOLD;
            let mask = state.action_mask();
            *self.interrupted.entry(player).or_default() |= mask & grip;
            state.apply_axes_update_at(serial, mask & !grip, state.move_x(), state.move_y(), 0.0, 0.0);
        }
    }

    /// Drop a seat's state immediately so all of its actions read released.
    pub fn clear_player(&mut self, player: PlayerId) {
        if let Some(seat) = self.seats.get_mut(player.index()) {
            seat.cleared = true;
        }
        if let Some(state) = self.players.remove(&player) {
            *self.interrupted.entry(player).or_default() |= state.action_mask();
        }
    }

    /// A guest left explicitly, even if the last input snapshot was neutral.
    pub fn was_cleared(&self, player: PlayerId) -> bool {
        self.seat(player).cleared
    }

    /// Actions lost through silence or disconnection instead of a deliberate release.
    pub fn interrupted_actions(&self, player: PlayerId) -> u32 {
        self.interrupted.get(&player).copied().unwrap_or_default()
    }

    /// Age silent seats by `delta_seconds` and drop any seat that reached the timeout.
    ///
    /// Seats that received an update during the current frame are skipped so a
    /// heartbeat arriving on the boundary frame keeps the seat alive without
    /// resetting `previous_mask` or re-firing edges.
    pub fn advance_timeouts(&mut self, delta_seconds: f32) {
        if !delta_seconds.is_finite() || delta_seconds <= 0.0 {
            return;
        }
        for seat in &mut self.seats {
            if let Some(seconds) = &mut seat.seconds_since_left {
                *seconds += delta_seconds;
            }
        }
        let timeout_seconds = self.timeout_seconds;
        self.players.retain(|&player, state| {
            if state.updated_this_frame {
                return true;
            }
            state.elapsed_since_update_seconds += delta_seconds;
            let expired = state.elapsed_since_update_seconds >= timeout_seconds;
            if expired {
                *self.interrupted.entry(player).or_default() |= state.action_mask();
            }
            !expired
        });
    }

    /// Take the room's word for who is in it: bit `n` is set while a guest holds seat `n`.
    ///
    /// Independent of input. Every off-to-on change counts as a connection, so a guest who
    /// replaces another within one frame is still seen to arrive.
    pub fn set_connected_seats(&mut self, seat_mask: u32) {
        for (index, seat) in self.seats.iter_mut().enumerate() {
            let connected = seat_mask & (1 << index) != 0;
            if connected && !seat.connected {
                seat.just_connected = true;
                seat.seconds_since_left = None;
            } else if !connected && seat.connected {
                seat.seconds_since_left = Some(0.0);
            }
            seat.connected = connected;
        }
    }

    fn seat(&self, player: PlayerId) -> SeatOccupancy {
        self.seats.get(player.index()).copied().unwrap_or_default()
    }

    /// Whether a guest holds `player`'s seat, silent or not.
    pub fn seat_connected(&self, player: PlayerId) -> bool {
        self.seat(player).connected
    }

    /// Whether a guest took `player`'s seat during this frame.
    pub fn seat_just_connected(&self, player: PlayerId) -> bool {
        self.seat(player).just_connected
    }

    /// How long `player`'s seat has stood empty since a guest left it; `None` while one holds
    /// it, and for a seat no guest ever had.
    pub fn seconds_since_seat_left(&self, player: PlayerId) -> Option<f32> {
        self.seat(player).seconds_since_left
    }

    /// Reset per-frame edge flags for every active remote seat.
    pub fn clear_frame_state(&mut self) {
        self.interrupted.clear();
        for seat in &mut self.seats {
            seat.just_connected = false;
            seat.cleared = false;
        }
        for state in self.players.values_mut() {
            state.clear_frame_state();
        }
    }

    /// Inspect a remote seat's state, if active.
    pub fn player(&self, player: PlayerId) -> Option<&RemotePlayerState> {
        self.players.get(&player)
    }

    /// Iterate over every currently active remote `(PlayerId, &RemotePlayerState)`.
    pub fn iter(&self) -> impl Iterator<Item = (PlayerId, &RemotePlayerState)> {
        self.players.iter().map(|(&player_id, state)| (player_id, state))
    }

    /// Number of currently active remote seats.
    pub fn active_player_count(&self) -> usize {
        self.players.len()
    }

    /// Whether any remote seat activated an action during this frame.
    pub fn any_just_activated(&self) -> bool {
        self.players.values().any(RemotePlayerState::any_just_activated)
    }

    /// Current silence timeout in seconds.
    pub fn timeout_seconds(&self) -> f32 {
        self.timeout_seconds
    }

    /// Configure the silence timeout in seconds; ignores non-positive or non-finite values.
    pub fn set_timeout_seconds(&mut self, timeout_seconds: f32) {
        if timeout_seconds.is_finite() && timeout_seconds > 0.0 {
            self.timeout_seconds = timeout_seconds;
        }
    }
}
