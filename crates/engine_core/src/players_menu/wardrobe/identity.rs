//! The code and color each local player is known by, and the question of whether they have them.
use super::Wardrobe;
use crate::{
    contexts::GameContext,
    players::Seat,
    players_menu::{Entry, PlayersMenu},
};
use input::PlayerId;

impl<Art> Wardrobe<Art> {
    /// Give players a code and a color, keep `ctx.identities` filled in with them, and let
    /// [`ready_to_play`](Self::ready_to_play) ask. The menu reads Profile. In a browser it does nothing
    /// unless the roster is the website's profiles, from
    /// [`Roster::for_player_profiles`](crate::players::Roster::for_player_profiles).
    #[must_use]
    pub fn with_codes(mut self) -> Self {
        // A page keeps codes and colors in its own profiles, never in this game's saved players.
        self.menu.has_codes = cfg!(not(target_arch = "wasm32")) || self.menu.roster.is_site();
        self
    }

    /// Ask before starting a match with these `humans`. When it is false a screen has opened for
    /// whoever has no code or color yet: stay where you are, and start once
    /// [`WardrobeUpdate::begin`](super::WardrobeUpdate::begin) says so. Cancelling starts nothing.
    ///
    /// Nobody is asked when the answer could not be saved, as in a test or the editor: they would be
    /// asked again at every launch.
    #[must_use]
    pub fn ready_to_play(&mut self, ctx: &mut GameContext, humans: [bool; 2]) -> bool {
        if self.menu.is_open() {
            return false;
        }
        let can_ask = self.menu.has_codes && self.menu.roster.can_save();
        !(can_ask && self.menu.open_first_play(ctx, humans))
    }

    /// Call as every match starts, a restart included, so codes changed since the last one show.
    pub fn begin_match(&mut self, ctx: &mut GameContext, humans: [bool; 2]) {
        self.local = PlayersMenu::local_seats(ctx, Entry::Pause(humans));
        self.seat_players(ctx, true);
    }

    pub(super) fn seat_players(&mut self, ctx: &mut GameContext, with_new_codes: bool) {
        if !self.menu.has_codes {
            return;
        }
        let players = [(Seat::One, PlayerId::P1), (Seat::Two, PlayerId::P2)];
        let identities = players.map(|(seat, player)| {
            let index = player.index();
            self.local[index].then(|| {
                let mut identity = self
                    .menu
                    .players()
                    .selected(seat)
                    .map(|profile| profile.identity())
                    .unwrap_or_default();
                if self.seated[index] && !with_new_codes {
                    identity.code = ctx
                        .identities
                        .identity(player)
                        .and_then(|current| current.code.clone());
                }
                identity
            })
        });
        // Both seats let go before either takes a color, or two players could never trade theirs.
        for (_, player) in players {
            let index = player.index();
            let is_held_by_guest = ctx.input.remote_players().seat_connected(player);
            if self.local[index] || (self.seated[index] && !is_held_by_guest) {
                ctx.identities.clear(player);
            }
            self.seated[index] = self.local[index];
        }
        for ((_, player), identity) in players.into_iter().zip(identities) {
            if let Some(identity) = identity {
                ctx.identities.set_local(player, identity);
            }
        }
    }
}
