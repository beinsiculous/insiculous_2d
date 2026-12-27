//! A player's code and color, and the screen that asks for them before their first match.
use super::{controls::Row, cycle, Entry, Outcome, PlayersMenu, Screen};
use crate::{
    contexts::GameContext,
    localization::Strings,
    players::{
        EditError, PlayerCode, PlayerColor, Players, Profile, ProfileId, Seat, CODE_LIMIT,
        NAME_LIMIT, PROFILE_LIMIT,
    },
};

impl PlayersMenu {
    /// Open for the first of `humans` who cannot play yet. False when they all can.
    pub(super) fn open_first_play(&mut self, ctx: &mut GameContext, humans: [bool; 2]) -> bool {
        let entry = Entry::FirstPlay(humans);
        let local = Self::local_seats(ctx, entry);
        let Some(seat) = unready_seat(self.players(), local) else {
            return false;
        };
        if !self.open(ctx, entry) {
            return false;
        }
        self.ask(seat);
        true
    }

    /// Show `seat` with everything it lacks already filled in, so Play alone skips the choices.
    fn ask(&mut self, seat: Seat) {
        self.seat = seat;
        self.fresh = None;
        self.show(Screen::Main);
        self.before_filling = self.draft.clone();
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        if draft.selected(seat).is_none() {
            let look = self.catalog.look(draft, seat).clone();
            let name = (1..).map(|number| format!("Player {number}"));
            let name = name.into_iter().find(|name| {
                draft
                    .profiles()
                    .iter()
                    .all(|profile| profile.name() != name)
            });
            match draft.create(&name.unwrap_or_default(), look) {
                Ok(id) => {
                    self.fresh = Some(id);
                    self.error = draft.select(seat, Some(id)).err();
                }
                // No room for another: offer the saved players instead.
                Err(_) => {
                    let saved = saved_players(draft, seat).first().copied();
                    self.error = draft.select(seat, saved).err();
                }
            }
        }
        self.fill_in();
        if shares_code(self.draft.as_ref(), self.local) {
            self.error = Some(EditError::SharedCode);
        }
    }

    fn fill_in(&mut self) {
        let partner = self.partner();
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        let Some(profile) = draft.selected(self.seat) else {
            return;
        };
        let id = profile.id();
        let code = profile.code().is_none().then(|| {
            let taken: Vec<_> = draft
                .profiles()
                .iter()
                .filter_map(|other| other.code().cloned())
                .collect();
            PlayerCode::suggest(profile.name(), &taken)
        });
        let color = profile.color().is_none().then(|| {
            let partner = partner
                .and_then(|seat| draft.selected(seat))
                .and_then(Profile::color);
            PlayerColor::ALL
                .into_iter()
                .find(|color| Some(*color) != partner)
        });
        let result = code
            .map_or(Ok(()), |code| draft.set_code(id, code))
            .and_then(|()| {
                color
                    .flatten()
                    .map_or(Ok(()), |color| draft.set_color(id, color))
            });
        if let Err(error) = result {
            self.error = Some(error);
        }
    }

    /// Leave the result of a save without choosing Continue. The edit stands either way, but a
    /// match starts only when a player says so.
    pub(super) fn leave_notice(&mut self, ctx: &mut GameContext) -> Outcome {
        let outcome = match self.entry {
            Entry::FirstPlay(_) => Outcome::Cancelled,
            Entry::Title | Entry::Pause(_) => Outcome::Applied,
        };
        self.finish(ctx, outcome)
    }

    /// The other seat, when someone at this machine is in it.
    fn partner(&self) -> Option<Seat> {
        (self.local == [true, true]).then_some(if self.seat == Seat::One {
            Seat::Two
        } else {
            Seat::One
        })
    }

    pub(super) fn first_play_rows(&self, draft: &Players) -> Vec<Row> {
        let mut rows = Vec::new();
        if !saved_players(draft, self.seat)
            .iter()
            .all(|id| Some(*id) == self.fresh)
        {
            rows.push(Row::Profile);
        }
        if self.fresh.is_some() {
            rows.push(Row::Rename);
        }
        rows.extend([Row::Code, Row::Color]);
        if self.fresh.is_some() {
            rows.extend([Row::Base, Row::Gear]);
        }
        rows.extend([Row::Play, Row::Cancel]);
        rows
    }

    /// What this seat is called on the screen: its code, or its number without one.
    pub(super) fn seat_label(&self) -> String {
        let code = self
            .draft
            .as_ref()
            .and_then(|draft| draft.selected(self.seat))
            .and_then(Profile::code);
        match code.filter(|_| self.has_codes) {
            Some(code) => code.as_str().to_owned(),
            None => crate::party_seats::seat_label(input::PlayerId(self.seat as u8)),
        }
    }

    pub(super) fn chosen_color(&self, draft: &Players) -> Option<PlayerColor> {
        draft.selected(self.seat).and_then(Profile::color)
    }

    pub(super) fn color_name<'a>(&self, draft: &Players, strings: &'a Strings) -> &'a str {
        let (key, name) = match self.chosen_color(draft) {
            None => return "-",
            Some(PlayerColor::Green) => ("players.color.green", "Green"),
            Some(PlayerColor::Gold) => ("players.color.gold", "Gold"),
            Some(PlayerColor::Sky) => ("players.color.sky", "Sky"),
            Some(PlayerColor::Pink) => ("players.color.pink", "Pink"),
            Some(PlayerColor::Violet) => ("players.color.violet", "Violet"),
            Some(PlayerColor::Orange) => ("players.color.orange", "Orange"),
            Some(PlayerColor::Mint) => ("players.color.mint", "Mint"),
            Some(PlayerColor::Lemon) => ("players.color.lemon", "Lemon"),
        };
        strings.tr_or(key, name)
    }

    pub(super) fn is_typing(&self) -> bool {
        matches!(self.screen, Screen::Name(_) | Screen::Code)
    }

    pub(super) fn typing_limit(&self) -> usize {
        if self.screen == Screen::Code {
            CODE_LIMIT
        } else {
            NAME_LIMIT
        }
    }

    pub(super) fn typing_error(&self) -> EditError {
        if self.screen == Screen::Code {
            EditError::Code
        } else {
            EditError::Name
        }
    }

    /// The rows only a menu with codes has, and the ones it answers differently.
    pub(super) fn activate_identity(
        &mut self,
        ctx: &mut GameContext,
        row: Row,
        step: i8,
    ) -> Option<Outcome> {
        if !self.has_codes {
            return None;
        }
        let is_first_play = matches!(self.entry, Entry::FirstPlay(_));
        let partner = self.partner();
        let draft = self.draft.as_mut()?;
        let selected = draft.selected(self.seat).map(Profile::id);
        match (row, selected) {
            (Row::Code, Some(_)) => {
                self.name = draft
                    .selected(self.seat)
                    .and_then(Profile::code)
                    .map_or(String::new(), |code| code.as_str().to_owned());
                self.character = 0;
                self.show(Screen::Code);
            }
            (Row::Done, Some(id)) if self.screen == Screen::Code => {
                let Some(code) = PlayerCode::parse(&self.name) else {
                    return Some(self.refuse(EditError::Code));
                };
                if let Err(error) = draft.set_code(id, code) {
                    return Some(self.refuse(error));
                }
                self.show(Screen::Main);
                self.focus_on(Row::Code);
            }
            (Row::Done, Some(id)) if is_first_play && self.fresh == selected => {
                let taken: Vec<_> = draft
                    .profiles()
                    .iter()
                    .filter(|other| other.id() != id)
                    .filter_map(|other| other.code().cloned())
                    .collect();
                let old_name = draft.selected(self.seat).map_or("", Profile::name);
                let is_code_untouched = draft.selected(self.seat).and_then(Profile::code)
                    == Some(&PlayerCode::suggest(old_name, &taken));
                let mut result = draft.rename(id, &self.name);
                if is_code_untouched && result.is_ok() {
                    result = draft.set_code(id, PlayerCode::suggest(self.name.trim(), &taken));
                }
                if let Err(error) = result {
                    return Some(self.refuse(error));
                }
                self.show(Screen::Main);
                self.focus_on(Row::Rename);
            }
            (Row::Color, Some(id)) => {
                let taken = partner
                    .and_then(|seat| draft.selected(seat))
                    .and_then(Profile::color);
                let free: Vec<_> = PlayerColor::ALL
                    .into_iter()
                    .filter(|color| Some(*color) != taken)
                    .collect();
                let current = draft.selected(self.seat).and_then(Profile::color);
                let next = match free.iter().position(|color| Some(*color) == current) {
                    Some(index) => cycle(index, step, free.len()),
                    None => 0,
                };
                if let Err(error) = draft.set_color(id, free[next]) {
                    return Some(self.refuse(error));
                }
            }
            (Row::Profile, _) if is_first_play => self.cycle_saved(step),
            (Row::Play | Row::Apply, _) if shares_code(Some(&*draft), self.local) => {
                self.focus_on(Row::Code);
                return Some(self.refuse(EditError::SharedCode));
            }
            (Row::Play, _) => match unready_seat(draft, self.local) {
                Some(next) => self.ask(next),
                None => return Some(self.activate(ctx, Row::Apply, 1)),
            },
            _ => return None,
        }
        Some(Outcome::Editing)
    }

    fn focus_on(&mut self, row: Row) {
        self.focus = self
            .rows()
            .iter()
            .position(|&shown| shown == row)
            .unwrap_or(self.focus);
    }

    /// Step through the saved players and the new one. Whoever was only looked at keeps what they
    /// had, so nobody is given a code they never saw.
    fn cycle_saved(&mut self, step: i8) {
        let current = self
            .draft
            .as_ref()
            .and_then(|draft| draft.selected(self.seat))
            .map(Profile::id)
            .filter(|id| Some(*id) != self.fresh);
        let Some(mut draft) = self.before_filling.clone() else {
            return;
        };
        let has_room = draft.profiles().len() < PROFILE_LIMIT;
        let options: Vec<Option<ProfileId>> = has_room
            .then_some(None)
            .into_iter()
            .chain(saved_players(&draft, self.seat).into_iter().map(Some))
            .collect();
        let position = options.iter().position(|id| *id == current).unwrap_or(0);
        let next = options[cycle(position, step, options.len())];
        self.fresh = None;
        self.error = draft.select(self.seat, next).err();
        self.draft = Some(draft);
        if next.is_none() {
            self.ask(self.seat);
        } else {
            self.fill_in();
        }
        self.focus_on(Row::Profile);
    }
}

/// Everyone who could sit in `seat`: all but the player in the other one.
fn saved_players(draft: &Players, seat: Seat) -> Vec<ProfileId> {
    let other = if seat == Seat::One {
        Seat::Two
    } else {
        Seat::One
    };
    let taken = draft.selected(other).map(Profile::id);
    draft
        .profiles()
        .iter()
        .map(Profile::id)
        .filter(|id| Some(*id) != taken)
        .collect()
}

fn shares_code(draft: Option<&Players>, local: [bool; 2]) -> bool {
    let code = |seat| {
        draft
            .and_then(|draft| draft.selected(seat))
            .and_then(Profile::code)
    };
    local == [true, true] && code(Seat::One).is_some() && code(Seat::One) == code(Seat::Two)
}

fn unready_seat(players: &Players, local: [bool; 2]) -> Option<Seat> {
    let is_unready = |seat: Seat| {
        local[seat as usize]
            && players
                .selected(seat)
                .is_none_or(|profile| profile.code().is_none() || profile.color().is_none())
    };
    [Seat::One, Seat::Two]
        .into_iter()
        .find(|&seat| is_unready(seat))
        .or_else(|| shares_code(Some(players), local).then_some(Seat::Two))
}
