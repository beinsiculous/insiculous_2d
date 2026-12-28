//! Aim, release-order, and chronological Toggle replay queries for [`PartySeats`].

use glam::Vec2;
use input::{GameAction, InputHandler, InputSettings, PlayerId, ToggleReplay};

use super::PartySeats;

impl PartySeats {
    /// Where whoever has the seat aims, right and up positive.
    pub fn aim(
        &self,
        player: PlayerId,
        actions: [GameAction; 4],
        dead_zone: f32,
        input: &InputHandler,
        players: &InputSettings,
    ) -> Vec2 {
        if self.is_local(player) {
            return Vec2::from(players.aim(player, actions, dead_zone, input));
        }
        input
            .remote_players()
            .player(player)
            .map_or(Vec2::ZERO, |guest| Vec2::from(guest.aim(actions)))
    }

    /// Aim direction active at or before `target_serial` for whoever holds `player`.
    pub fn aim_at_serial(
        &self,
        player: PlayerId,
        target_serial: u32,
        actions: [GameAction; 4],
        dead_zone: f32,
        input: &InputHandler,
        players: &InputSettings,
    ) -> Vec2 {
        if self.is_local(player) {
            return Vec2::from(players.aim_at_serial(player, target_serial, actions, dead_zone, input));
        }
        input
            .remote_players()
            .player(player)
            .map_or(Vec2::ZERO, |guest| Vec2::from(guest.aim_at_serial(target_serial, actions)))
    }

    /// Aim direction active when `action` first activated this frame for whoever holds `player`.
    pub fn aim_at_activation(
        &self,
        player: PlayerId,
        action: GameAction,
        actions: [GameAction; 4],
        dead_zone: f32,
        input: &InputHandler,
        players: &InputSettings,
    ) -> Vec2 {
        if self.is_local(player) {
            return Vec2::from(players.aim_at_activation(player, action, actions, dead_zone, input));
        }
        input
            .remote_players()
            .player(player)
            .map_or(Vec2::ZERO, |guest| Vec2::from(guest.aim_at_first_activation(action, actions)))
    }

    /// A guest seat ignores the host's bindings, including during disconnects.
    pub fn hold_interrupted(
        &self,
        player: PlayerId,
        action: GameAction,
        input: &InputHandler,
        players: &InputSettings,
    ) -> bool {
        if self.is_local(player) {
            return players.hold_interrupted(player, action, input);
        }
        let bits = input::REMOTE_ACTION_AIM_HOLD | input::remote_action_bit(action).unwrap_or(0);
        input.remote_players().interrupted_actions(player) & bits != 0
    }

    /// Last analog sample of the gesture, even if a different input subsequently took over.
    pub fn release_aim(&self, player: PlayerId, input: &InputHandler, players: &InputSettings) -> Option<Vec2> {
        if self.is_local(player) {
            players.release_aim(player, input)
        } else {
            input.remote_players().player(player)?.release_aim()
        }.map(Vec2::from)
    }

    /// A fresh direction on lift. With no new sample, keep the last direction shown.
    pub fn fresh_release_aim(
        &self,
        player: PlayerId,
        actions: [GameAction; 4],
        dead_zone: f32,
        input: &InputHandler,
        players: &InputSettings,
    ) -> Option<Vec2> {
        let pair = if self.is_local(player) {
            players.fresh_release_aim(player, actions, dead_zone, input)
        } else {
            input
                .remote_players()
                .player(player)
                .and_then(|guest| guest.fresh_release_aim(actions))
        };
        pair.map(Vec2::from)
    }

    /// Whether the seat's aim stick hold flag is currently active.
    pub fn is_aim_hold_active(
        &self,
        player: PlayerId,
        input: &InputHandler,
        players: &InputSettings,
    ) -> bool {
        if self.is_local(player) {
            return players.is_aim_hold_active(player, input);
        }
        input
            .remote_players()
            .player(player)
            .is_some_and(input::RemotePlayerState::is_aim_hold_active)
    }

    /// Whether the seat's aim stick hold flag was active at the end of the previous frame.
    pub fn was_aim_hold_active(
        &self,
        player: PlayerId,
        input: &InputHandler,
        players: &InputSettings,
    ) -> bool {
        if self.is_local(player) {
            return players.was_aim_hold_active(player, input);
        }
        input
            .remote_players()
            .player(player)
            .is_some_and(input::RemotePlayerState::was_aim_hold_active)
    }

    /// Whether the seat's aim stick hold flag transitioned on this frame.
    pub fn aim_hold_just_activated(
        &self,
        player: PlayerId,
        input: &InputHandler,
        players: &InputSettings,
    ) -> bool {
        if self.is_local(player) {
            return players.aim_hold_just_activated(player, input);
        }
        input
            .remote_players()
            .player(player)
            .is_some_and(input::RemotePlayerState::is_aim_hold_just_activated)
    }

    /// Whether the seat's aim stick hold flag transitioned off this frame.
    pub fn aim_hold_just_released(
        &self,
        player: PlayerId,
        input: &InputHandler,
        players: &InputSettings,
    ) -> bool {
        if self.is_local(player) {
            return players.aim_hold_just_released(player, input);
        }
        input
            .remote_players()
            .player(player)
            .is_some_and(input::RemotePlayerState::is_aim_hold_just_released)
    }

    /// Whether any source bound to `action` for `seat` was already held at the exact instant
    /// the seat's aim stick first released this frame and remained held afterwards.
    pub fn is_held_across_aim_release(
        &self,
        player: PlayerId,
        action: GameAction,
        input: &InputHandler,
        players: &InputSettings,
    ) -> bool {
        if self.is_local(player) {
            return players.is_held_across_aim_release(player, action, input);
        }
        input
            .remote_players()
            .player(player)
            .is_some_and(|guest| guest.is_action_held_since_aim_release(action))
    }

    /// Whether any source bound to `action` for `seat` transitioned on strictly after
    /// the seat's aim stick first released this frame.
    pub fn just_activated_after_aim_release(
        &self,
        player: PlayerId,
        action: GameAction,
        input: &InputHandler,
        players: &InputSettings,
    ) -> bool {
        if self.is_local(player) {
            return players.just_activated_after_aim_release(player, action, input);
        }
        input
            .remote_players()
            .player(player)
            .is_some_and(|guest| guest.was_action_activated_after_aim_release(action))
    }

    /// Whether `action` and `REMOTE_ACTION_AIM_HOLD` together stayed continuously active
    /// from the end of the previous frame through every chronological update this frame.
    pub fn is_combined_hold_continuous(
        &self,
        player: PlayerId,
        action: GameAction,
        input: &InputHandler,
        players: &InputSettings,
    ) -> bool {
        if self.is_local(player) {
            return players.is_combined_hold_continuous(player, action, input);
        }
        input
            .remote_players()
            .player(player)
            .is_some_and(|guest| guest.is_combined_hold_continuous(action))
    }

    /// Aim direction active at the exact serial when `action` and `REMOTE_ACTION_AIM_HOLD`
    /// together first became inactive this frame.
    pub fn combined_hold_release_aim(
        &self,
        player: PlayerId,
        action: GameAction,
        actions: [GameAction; 4],
        dead_zone: f32,
        input: &InputHandler,
        players: &InputSettings,
    ) -> Option<Vec2> {
        let raw = if self.is_local(player) {
            players.combined_hold_release_aim(player, action, actions, dead_zone, input)
        } else {
            input
                .remote_players()
                .player(player)
                .and_then(|guest| guest.combined_hold_release_aim(action, actions))
        };
        raw.map(|pair| Vec2::from(pair).normalize_or_zero())
            .filter(|vector| *vector != Vec2::ZERO)
    }

    /// Whether `action` transitioned on at or before the first `REMOTE_ACTION_AIM_HOLD`
    /// activation this frame for whoever holds `player`.
    pub fn was_activated_before_or_with_aim_hold(
        &self,
        player: PlayerId,
        action: GameAction,
        input: &InputHandler,
        players: &InputSettings,
    ) -> bool {
        if self.is_local(player) {
            return players.was_activated_before_or_with_aim_hold(player, action, input);
        }
        input.remote_players().player(player).is_some_and(|guest| {
            let Some(action_serial) = guest.first_action_activation_serial(action) else {
                return false;
            };
            guest
                .first_aim_hold_activation_serial()
                .is_none_or(|aim_serial| action_serial <= aim_serial)
        })
    }

    /// Whether `action` transitioned on strictly before the first `REMOTE_ACTION_AIM_HOLD`
    /// release this frame for whoever holds `player`.
    pub fn was_activated_before_aim_release(
        &self,
        player: PlayerId,
        action: GameAction,
        input: &InputHandler,
        players: &InputSettings,
    ) -> bool {
        if self.is_local(player) {
            return players.was_activated_before_aim_release(player, action, input);
        }
        input.remote_players().player(player).is_some_and(|guest| {
            let Some(action_serial) = guest.first_action_activation_serial(action) else {
                return false;
            };
            guest
                .aim_release_serial()
                .is_none_or(|release_serial| action_serial < release_serial)
        })
    }

    /// Replay `action` toggles and `REMOTE_ACTION_AIM_HOLD` engagements/lifts chronologically
    /// from the start of the frame for whoever holds `player`.
    pub fn toggle_state_after_release(
        &self,
        player: PlayerId,
        action: GameAction,
        initial_state: (bool, bool),
        input: &InputHandler,
        players: &InputSettings,
    ) -> ToggleReplay {
        if self.is_local(player) {
            return players.toggle_state_after_release(player, action, initial_state, input);
        }
        input
            .remote_players()
            .player(player)
            .map_or(
                ToggleReplay {
                    closed: initial_state.0,
                    stick_closed: initial_state.1,
                    first_open_serial: None,
                    first_stick_open: false,
                },
                |guest| guest.toggle_state_after_release(action, initial_state),
            )
    }
}
