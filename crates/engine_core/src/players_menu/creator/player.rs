//! Who a seat's screens are about, and what is filled in for them, so that the big button alone gets
//! a player to their game.
use super::{Creator, Step};
use crate::{
    contexts::GameContext,
    localization::Strings,
    players::{EditError, Outfit, PlayerCode, PlayerColor, Players, Profile, ProfileId, Seat},
    players_menu::{Entry, Outcome, PlayersMenu, Screen},
};

impl PlayersMenu {
    /// Open for the first of `humans` who cannot play yet. False when they all can.
    pub(in crate::players_menu) fn open_first_play(&mut self, ctx: &mut GameContext, humans: [bool; 2]) -> bool {
        let entry = Entry::FirstPlay(humans);
        let local = Self::local_seats(ctx, entry);
        let guests = ctx.identities.guest_codes();
        let Some(seat) = unready_seat(self.players(), local, &guests) else {
            return false;
        };
        if !self.open(ctx, entry) {
            return false;
        }
        self.begin_creating(ctx, seat);
        true
    }

    /// Show `seat` with everything it lacks already filled in, on the first screen it needs.
    pub(in crate::players_menu) fn ask(&mut self, seat: Seat) {
        self.seat = seat;
        self.show(Screen::Main);
        self.creator = Creator {
            opened_as: self.creator.opened_as.take(),
            is_pointing: self.creator.is_pointing,
            in_view: self.creator.in_view,
            before_filling: self.draft.clone(),
            ..Creator::default()
        };
        let mut is_known = true;
        if self.draft_profile().is_none() {
            // The website already knows people here, and its second player is never remembered.
            let known = self.draft.as_ref().and_then(|draft| saved_players(draft, seat).first().copied());
            is_known = false;
            match (known.filter(|_| self.roster.is_site()), self.draft.as_mut()) {
                (Some(id), Some(draft)) => self.error = draft.select(seat, Some(id)).err(),
                _ => self.make_new(),
            }
        }
        let first_missing = self.first_missing(is_known);
        self.fill_in();
        self.creator.as_filled = self.draft.clone();
        let steps = self.steps();
        let step = first_missing.filter(|step| steps.contains(step)).unwrap_or(Step::Letters);
        self.go_to(step);
        if shares_code(self.draft.as_ref(), self.local, &self.guest_codes, seat) {
            self.go_to(Step::Letters);
            self.error = Some(EditError::SharedCode);
        }
    }

    fn first_missing(&self, is_known: bool) -> Option<Step> {
        if !is_known && self.people().len() > 1 {
            return Some(Step::Who);
        }
        let profile = self.draft_profile()?;
        if profile.code().is_none() {
            Some(Step::Letters)
        } else if profile.color().is_none() {
            Some(Step::Color)
        } else {
            (!profile.has_look()).then_some(Step::Look)
        }
    }

    pub(super) fn make_new(&mut self) {
        let seat = self.seat;
        let site_look = self.roster.is_site().then(|| self.first_look());
        if let Some(draft) = self.draft.as_mut() {
            let look = site_look.unwrap_or_else(|| self.catalog.look(draft, seat).clone());
            let name = (seat as usize + 1..)
                .map(|number| format!("Player {number}"))
                .find(|name| draft.profiles().iter().all(|profile| profile.name() != name));
            match draft.create(&name.unwrap_or_default(), look) {
                Ok(id) => {
                    self.creator.fresh = Some(id);
                    self.error = draft.select(seat, Some(id)).err();
                }
                // No room for another: offer the saved players instead.
                Err(_) => {
                    let saved = saved_players(draft, seat).first().copied();
                    self.error = draft.select(seat, saved).err();
                }
            }
        }
    }

    pub(super) fn fill_in(&mut self) {
        let partner = self.partner();
        let look = self.first_look();
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        let Some(profile) = draft.selected(self.seat) else {
            return;
        };
        let id = profile.id();
        let look = (!profile.has_look()).then_some(look);
        self.creator.letters = profile.code().map_or(String::new(), |code| code.as_str().to_owned());
        let code = profile.code().cloned().unwrap_or_else(|| {
            let known = draft.profiles().iter().filter_map(|other| other.code());
            let taken: Vec<_> = known.chain(&self.guest_codes).cloned().collect();
            PlayerCode::suggest(profile.name(), &taken)
        });
        self.creator.given_code = Some(code.clone());
        let color = profile.color().or_else(|| {
            let taken = partner.and_then(|seat| draft.selected(seat)).and_then(Profile::color);
            PlayerColor::ALL.into_iter().find(|color| Some(*color) != taken)
        });
        let result = draft
            .set_code(id, code)
            .and_then(|()| color.map_or(Ok(()), |color| draft.set_color(id, color)))
            .and_then(|()| look.map_or(Ok(()), |look| draft.equip(self.seat, look)));
        if let Err(error) = result {
            self.error = Some(error);
        }
    }

    /// What a website profile new to this game starts in: whatever this seat last wore here.
    fn first_look(&self) -> Outfit {
        match self.roster.earlier().filter(|earlier| earlier.selected(self.seat).is_some()) {
            Some(earlier) => self.catalog.look(earlier, self.seat).clone(),
            None => self.catalog.starting_look(self.seat).unwrap_or(&self.catalog.default).clone(),
        }
    }

    /// What the players saved in this game before the website held them wore, where it is more than
    /// a look already on offer. Only for somebody who had no look here when the screens opened.
    pub(super) fn earlier_looks(&self) -> Vec<(String, Outfit)> {
        let mut looks: Vec<(String, Outfit)> = Vec::new();
        for player in self.roster.earlier().filter(|_| self.had_no_look()).iter().flat_map(|earlier| earlier.profiles()) {
            let Some(outfit) = self.catalog.find(player.outfit()) else {
                continue;
            };
            if outfit.pieces().next().is_some() && looks.iter().all(|(_, other)| other != outfit) {
                looks.push((player.name().to_owned(), outfit.clone()));
            }
        }
        looks
    }

    fn had_no_look(&self) -> bool {
        let selected = self.draft_profile().map(Profile::id);
        let before = self.creator.before_filling.iter().flat_map(|before| before.profiles());
        self.creator.fresh.is_some() || before.filter(|profile| Some(profile.id()) == selected).any(|profile| !profile.has_look())
    }

    /// Sit somebody else here. Whoever was only looked at keeps what they had, so nobody is given a
    /// code they never saw.
    pub(super) fn pick_person(&mut self, id: Option<ProfileId>) {
        let was_ready = self.creator.fresh.is_none()
            && self.creator.before_filling.as_ref().and_then(|before| before.selected(self.seat)).is_some_and(is_ready);
        let kept = if was_ready { self.draft.clone() } else { self.creator.before_filling.clone() };
        let Some(mut draft) = kept else {
            return;
        };
        self.creator.fresh = None;
        self.error = draft.select(self.seat, id).err();
        self.creator.before_filling = Some(draft.clone());
        self.draft = Some(draft);
        if id.is_none() {
            self.make_new();
        }
        self.fill_in();
        // Somebody new was asked for, so they are kept as they were filled in.
        self.creator.as_filled = self.draft.clone().filter(|_| id.is_some());
    }

    /// Filling in is for whoever goes on to play or to choose. Looking at a player, or closing after
    /// deleting one, must not save a code, a color or a whole player nobody asked for.
    pub(super) fn drop_what_nobody_chose(&mut self) {
        if self.creator.as_filled.is_some() && self.draft == self.creator.as_filled {
            self.draft = self.creator.before_filling.clone();
        }
    }

    /// Leave the result of a save without choosing Continue. The edit stands either way, but a
    /// match starts only when a player says so.
    pub(in crate::players_menu) fn leave_notice(&mut self, ctx: &mut GameContext) -> Outcome {
        let outcome = match self.entry {
            Entry::FirstPlay(_) => Outcome::Cancelled,
            Entry::Title | Entry::Pause(_) => Outcome::Applied,
        };
        self.finish(ctx, outcome)
    }

    /// What this seat is called on the screen: its code, or its number without one.
    pub(in crate::players_menu) fn seat_label(&self) -> String {
        seat_code(self.draft.as_ref().filter(|_| self.has_codes), self.seat)
    }
}

pub(super) fn seat_code(draft: Option<&Players>, seat: Seat) -> String {
    match draft.and_then(|draft| draft.selected(seat)).and_then(Profile::code) {
        Some(code) => code.as_str().to_owned(),
        None => crate::party_seats::seat_label(input::PlayerId(seat as u8)),
    }
}

/// Everyone who could sit in `seat`: all but the player in the other one.
pub(super) fn saved_players(draft: &Players, seat: Seat) -> Vec<ProfileId> {
    let taken = draft.selected(seat.other()).map(Profile::id);
    draft.profiles().iter().map(Profile::id).filter(|id| Some(*id) != taken).collect()
}

/// Whether `seat` is played here under a code that the other player here, or a guest, also has.
pub(super) fn shares_code(draft: Option<&Players>, local: [bool; 2], guests: &[PlayerCode], seat: Seat) -> bool {
    let code = |seat: Seat| {
        draft.filter(|_| local[seat as usize]).and_then(|draft| draft.selected(seat)).and_then(Profile::code)
    };
    code(seat).is_some_and(|own| code(seat.other()) == Some(own) || guests.contains(own))
}

fn is_ready(profile: &Profile) -> bool {
    profile.code().is_some() && profile.color().is_some() && profile.has_look()
}

pub(super) fn unready_seat(players: &Players, local: [bool; 2], guests: &[PlayerCode]) -> Option<Seat> {
    [Seat::One, Seat::Two]
        .into_iter()
        .find(|&seat| local[seat as usize] && !players.selected(seat).is_some_and(is_ready))
        .or_else(|| [Seat::Two, Seat::One].into_iter().find(|&seat| shares_code(Some(players), local, guests, seat)))
}

pub(super) fn color_name(color: PlayerColor, strings: &Strings) -> &str {
    let (key, name) = match color {
        PlayerColor::Green => ("players.color.green", "Green"),
        PlayerColor::Gold => ("players.color.gold", "Gold"),
        PlayerColor::Sky => ("players.color.sky", "Sky"),
        PlayerColor::Pink => ("players.color.pink", "Pink"),
        PlayerColor::Violet => ("players.color.violet", "Violet"),
        PlayerColor::Orange => ("players.color.orange", "Orange"),
        PlayerColor::Mint => ("players.color.mint", "Mint"),
        PlayerColor::Lemon => ("players.color.lemon", "Lemon"),
    };
    strings.tr_or(key, name)
}
