//! Remote player input overlay for browser-hosted party rooms and controllers.
//!
//! Remote players feed [`GameAction`] bitmasks and normalized movement axes into
//! [`InputHandler`](crate::InputHandler) keyed by [`PlayerId`], keeping remote
//! state isolated from local keyboard/mouse bindings and `gilrs` hardware pad
//! identifiers. Disconnecting or going silent past the timeout drops the seat's
//! state so no action remains stuck held.

use std::collections::HashMap;

use crate::gamepad::AxisDirection;
use crate::input_mapping::GameAction;
use crate::player::PlayerId;

/// Bit position for [`GameAction::MoveUp`] in a remote action bitmask.
///
/// Digital-only (dpad or directional button): senders must not set movement bits
/// by thresholding `move_x`/`move_y`, so analog sticks keep full granularity.
pub const REMOTE_ACTION_MOVE_UP: u32 = 1 << 0;
/// Bit position for [`GameAction::MoveDown`] in a remote action bitmask (digital-only).
pub const REMOTE_ACTION_MOVE_DOWN: u32 = 1 << 1;
/// Bit position for [`GameAction::MoveLeft`] in a remote action bitmask (digital-only).
pub const REMOTE_ACTION_MOVE_LEFT: u32 = 1 << 2;
/// Bit position for [`GameAction::MoveRight`] in a remote action bitmask (digital-only).
pub const REMOTE_ACTION_MOVE_RIGHT: u32 = 1 << 3;
/// Bit position for [`GameAction::Action1`] in a remote action bitmask.
pub const REMOTE_ACTION_1: u32 = 1 << 4;
/// Bit position for [`GameAction::Action2`] in a remote action bitmask.
pub const REMOTE_ACTION_2: u32 = 1 << 5;
/// Bit position for [`GameAction::Action3`] in a remote action bitmask.
pub const REMOTE_ACTION_3: u32 = 1 << 6;
/// Bit position for [`GameAction::Action4`] in a remote action bitmask.
pub const REMOTE_ACTION_4: u32 = 1 << 7;
/// Bit position for [`GameAction::Menu`] in a remote action bitmask.
pub const REMOTE_ACTION_MENU: u32 = 1 << 8;
/// Bit position for [`GameAction::Cancel`] in a remote action bitmask.
pub const REMOTE_ACTION_CANCEL: u32 = 1 << 9;
/// Bit position for [`GameAction::Select`] in a remote action bitmask.
pub const REMOTE_ACTION_SELECT: u32 = 1 << 10;

/// Bit positions for a game's own first four actions, [`GameAction::Custom`] 0 to 3. A phone pad
/// draws them as a second set of directions: left, right, down and up, the order
/// [`InputSettings::aim`](crate::InputSettings::aim) takes.
pub const REMOTE_ACTION_CUSTOM: [u32; 4] = [1 << 11, 1 << 12, 1 << 13, 1 << 14];

/// Mask of every defined bit in the remote action wire vocabulary.
pub const REMOTE_ACTION_KNOWN_MASK: u32 = (1 << 15) - 1;

/// Default silence window before a remote player's held inputs are auto-released.
pub const DEFAULT_REMOTE_INPUT_TIMEOUT_SECONDS: f32 = 0.5;

/// Map a built-in [`GameAction`] to its wire bit in a remote action bitmask.
///
/// Only a game's own first four [`GameAction::Custom`] actions have a bit; the rest return `None`.
pub fn remote_action_bit(action: GameAction) -> Option<u32> {
    match action {
        GameAction::MoveUp => Some(REMOTE_ACTION_MOVE_UP),
        GameAction::MoveDown => Some(REMOTE_ACTION_MOVE_DOWN),
        GameAction::MoveLeft => Some(REMOTE_ACTION_MOVE_LEFT),
        GameAction::MoveRight => Some(REMOTE_ACTION_MOVE_RIGHT),
        GameAction::Action1 => Some(REMOTE_ACTION_1),
        GameAction::Action2 => Some(REMOTE_ACTION_2),
        GameAction::Action3 => Some(REMOTE_ACTION_3),
        GameAction::Action4 => Some(REMOTE_ACTION_4),
        GameAction::Menu => Some(REMOTE_ACTION_MENU),
        GameAction::Cancel => Some(REMOTE_ACTION_CANCEL),
        GameAction::Select => Some(REMOTE_ACTION_SELECT),
        GameAction::Custom(index) => REMOTE_ACTION_CUSTOM.get(index as usize).copied(),
    }
}

/// Clamp an untrusted analog axis to `-1.0..=1.0`, mapping non-finite values to `0.0`.
fn sanitize_axis(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

fn axis_past_threshold(value: f32, direction: AxisDirection, threshold: f32) -> bool {
    match direction {
        AxisDirection::Positive => value > threshold,
        AxisDirection::Negative => value < -threshold,
    }
}

/// Per-seat remote controller state tracked across frames.
#[derive(Debug, Clone, PartialEq)]
pub struct RemotePlayerState {
    current_mask: u32,
    previous_mask: u32,
    just_activated_mask: u32,
    move_x: f32,
    move_y: f32,
    previous_move_x: f32,
    previous_move_y: f32,
    elapsed_since_update_seconds: f32,
    updated_this_frame: bool,
}

impl Default for RemotePlayerState {
    fn default() -> Self {
        Self {
            current_mask: 0,
            previous_mask: 0,
            just_activated_mask: 0,
            move_x: 0.0,
            move_y: 0.0,
            previous_move_x: 0.0,
            previous_move_y: 0.0,
            elapsed_since_update_seconds: 0.0,
            updated_this_frame: false,
        }
    }
}

impl RemotePlayerState {
    /// Apply a fresh state packet from the remote controller.
    ///
    /// Unknown bits are masked out, non-finite axes become zero, and the
    /// staleness timer resets so heartbeats keep the seat alive.
    pub fn apply_update(&mut self, action_mask: u32, move_x: f32, move_y: f32) {
        let masked = action_mask & REMOTE_ACTION_KNOWN_MASK;
        self.just_activated_mask |= masked & !self.current_mask;
        self.current_mask = masked;
        self.move_x = sanitize_axis(move_x);
        self.move_y = sanitize_axis(move_y);
        self.elapsed_since_update_seconds = 0.0;
        self.updated_this_frame = true;
    }

    /// Whether `action` is currently held by this remote player.
    pub fn is_action_active(&self, action: GameAction) -> bool {
        remote_action_bit(action).is_some_and(|bit| (self.current_mask & bit) != 0)
    }

    /// Whether `action` transitioned from inactive to active during this frame.
    pub fn is_action_just_activated(&self, action: GameAction) -> bool {
        remote_action_bit(action).is_some_and(|bit| (self.just_activated_mask & bit) != 0)
    }

    /// Whether `action` was held at the end of the previous frame.
    pub fn was_action_active(&self, action: GameAction) -> bool {
        remote_action_bit(action).is_some_and(|bit| (self.previous_mask & bit) != 0)
    }

    /// Whether any defined action became active during this frame.
    pub fn any_just_activated(&self) -> bool {
        self.just_activated_mask != 0
    }

    /// Sanitized horizontal analog axis in `-1.0..=1.0`.
    pub fn move_x(&self) -> f32 {
        self.move_x
    }

    /// Sanitized vertical analog axis in `-1.0..=1.0` (`+1.0` = up).
    pub fn move_y(&self) -> f32 {
        self.move_y
    }

    /// `+1.0` while only `positive` is held, `-1.0` while only `negative` is, and otherwise zero.
    pub fn digital_direction(&self, negative: GameAction, positive: GameAction) -> f32 {
        (self.is_action_active(positive) as i8 - self.is_action_active(negative) as i8) as f32
    }

    /// Buttons and stick as one direction, right and up positive.
    pub fn movement(&self) -> (f32, f32) {
        // A sender may set a movement bit and the same-sign axis together. The axis wins then, so
        // a half-deflected stick is not flattened to 1.0.
        let merged = |digital: f32, analog: f32| if analog * digital > 0.0 { analog } else { digital + analog };
        (
            merged(self.digital_direction(GameAction::MoveLeft, GameAction::MoveRight), self.move_x),
            merged(self.digital_direction(GameAction::MoveDown, GameAction::MoveUp), self.move_y),
        )
    }

    /// Whether `move_y` crossed `threshold` in `direction` this frame.
    pub fn move_y_just_activated(&self, direction: AxisDirection, threshold: f32) -> bool {
        axis_past_threshold(self.move_y, direction, threshold)
            && !axis_past_threshold(self.previous_move_y, direction, threshold)
    }

    /// Whether `move_x` crossed `threshold` in `direction` this frame.
    pub fn move_x_just_activated(&self, direction: AxisDirection, threshold: f32) -> bool {
        axis_past_threshold(self.move_x, direction, threshold)
            && !axis_past_threshold(self.previous_move_x, direction, threshold)
    }

    /// Current sanitized action bitmask.
    pub fn action_mask(&self) -> u32 {
        self.current_mask
    }

    /// Elapsed seconds since the last update packet arrived for this seat.
    pub fn elapsed_since_update_seconds(&self) -> f32 {
        self.elapsed_since_update_seconds
    }

    /// Advance per-frame edge tracking at the end of the frame.
    pub(crate) fn clear_frame_state(&mut self) {
        self.previous_mask = self.current_mask;
        self.just_activated_mask = 0;
        self.previous_move_x = self.move_x;
        self.previous_move_y = self.move_y;
        self.updated_this_frame = false;
    }
}

/// Most seats a room has, one bit each in the mask the hosting page reports.
pub const MAX_REMOTE_SEATS: usize = 8;

/// Whether a guest holds a seat, which its input cannot say: a guest whose thumbs are still
/// sends nothing, and a silent one is not a departed one.
#[derive(Debug, Clone, Copy, Default)]
struct SeatOccupancy {
    connected: bool,
    just_connected: bool,
    seconds_since_left: Option<f32>,
}

/// Manages active remote controller seats and stale-connection timeouts.
#[derive(Debug, Clone)]
pub struct RemotePlayerManager {
    players: HashMap<PlayerId, RemotePlayerState>,
    timeout_seconds: f32,
    seats: [SeatOccupancy; MAX_REMOTE_SEATS],
}

impl Default for RemotePlayerManager {
    fn default() -> Self {
        Self {
            players: HashMap::new(),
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
        self.players
            .entry(player)
            .or_default()
            .apply_update(action_mask, move_x, move_y);
    }

    /// Drop a seat's state immediately so all of its actions read released.
    pub fn clear_player(&mut self, player: PlayerId) {
        self.players.remove(&player);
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
        self.players.retain(|_, state| {
            if state.updated_this_frame {
                return true;
            }
            state.elapsed_since_update_seconds += delta_seconds;
            state.elapsed_since_update_seconds < timeout_seconds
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
        for seat in &mut self.seats {
            seat.just_connected = false;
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
