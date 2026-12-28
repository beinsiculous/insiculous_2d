//! The screens where players make their character: letters, a color, a look and gear, each picked
//! from pictures on a screen of its own. A game with codes opens them before a player's first match
//! and from Profile.
//!
//! - `player` is what a seat starts from: who sits there, and whatever they lack filled in;
//! - `input` moves between the choices and makes them;
//! - `layout` says where everything is, for drawing, for taps and for the arrow keys;
//! - `draw` draws it, and tells the browser or the platform what is on screen.
mod draw;
mod input;
mod layout;
mod player;

use super::{Entry, PlayersMenu};
use crate::{
    localization::Strings,
    players::{PlayerCode, PlayerColor, Players, Profile, ProfileId, Seat, PROFILE_LIMIT},
};

/// One question, with a screen to itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Who,
    Letters,
    Color,
    Look,
    /// One place gear is worn, by its position in the catalog's list.
    Gear(usize),
}

/// Everything that can be chosen on a screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Control {
    /// Where the letters are typed.
    Field,
    Letter(char),
    Erase,
    /// One of the step's pictures or colors.
    Choice(usize),
    /// Delete the player shown.
    Delete,
    Next,
    Back,
    Tab(Step),
    /// Edit the player in this seat instead.
    Seat(Seat),
    Close,
}

/// What the screens keep between frames.
pub(super) struct Creator {
    pub(super) step: Step,
    pub(super) focus: Control,
    /// The letters typed so far. Empty while the player keeps the code they were given.
    pub(super) letters: String,
    /// The code they have if they type nothing.
    given_code: Option<PlayerCode>,
    /// The profile made for this seat, dropped if they pick a saved one.
    pub(super) fresh: Option<ProfileId>,
    /// The draft before anything was filled in for this seat.
    before_filling: Option<Players>,
    /// The draft once it was. While it still is, nobody has chosen anything here.
    as_filled: Option<Players>,
    /// The draft as the screens opened, to tell whether anything was changed.
    opened_as: Option<Players>,
    /// Seconds left of the hop that answers a choice.
    hop: f32,
    /// The part of the screen a phone's own keyboard leaves in view, from 0 at the top to 1.
    in_view: (f32, f32),
    /// The last thing used was a finger or a mouse, which needs no ring round what has focus.
    is_pointing: bool,
}

const HOP_SECONDS: f32 = 0.35;
/// What a controller spells with. A code can hold more, for whoever has a keyboard.
const LETTERS: std::ops::RangeInclusive<char> = 'A'..='Z';

impl Default for Creator {
    fn default() -> Self {
        Self {
            step: Step::Letters,
            focus: Control::Next,
            letters: String::new(),
            given_code: None,
            fresh: None,
            before_filling: None,
            as_filled: None,
            opened_as: None,
            hop: 0.,
            in_view: (0., 1.),
            is_pointing: false,
        }
    }
}

impl PlayersMenu {
    fn draft_profile(&self) -> Option<&Profile> {
        self.draft.as_ref()?.selected(self.seat)
    }

    /// The other seat, when someone at this machine is in it.
    fn partner(&self) -> Option<Seat> {
        (self.local == [true, true]).then(|| self.seat.other())
    }

    /// The screens in order. A place this look has no gear for is passed over.
    pub(super) fn steps(&self) -> Vec<Step> {
        let mut steps = Vec::new();
        if self.people().len() > 1 {
            steps.push(Step::Who);
        }
        steps.extend([Step::Letters, Step::Color]);
        if self.catalog.bases.len() > 1 {
            steps.push(Step::Look);
        }
        if let Some(draft) = &self.draft {
            let base = self.catalog.base_index(self.catalog.look(draft, self.seat));
            let places = self.catalog.places().enumerate();
            steps.extend(
                places
                    .filter(|(_, (place, _))| self.catalog.gear(base, *place).next().is_some())
                    .map(|(index, _)| Step::Gear(index)),
            );
        }
        steps
    }

    /// Who can be picked for this seat: the saved players, then none of them for somebody new.
    /// Empty where the game is already being played.
    fn people(&self) -> Vec<Option<ProfileId>> {
        let Some(before) = self.creator.before_filling.as_ref().filter(|_| !matches!(self.entry, Entry::Pause(_)))
        else {
            return vec![];
        };
        // The website makes profiles, except for somebody who is about to play.
        let can_add = matches!(self.entry, Entry::FirstPlay(_)) || !self.roster.is_site();
        let has_room = before.profiles().len() < PROFILE_LIMIT;
        let saved = player::saved_players(before, self.seat).into_iter().map(Some);
        saved.chain((can_add && has_room).then_some(None)).collect()
    }

    /// Everything on this screen, in the order Tab goes through it.
    pub(super) fn controls(&self) -> Vec<Control> {
        let Some(draft) = &self.draft else {
            return vec![];
        };
        let mut controls = Vec::new();
        match self.creator.step {
            Step::Who => {
                controls.extend((0..self.people().len()).map(Control::Choice));
                let is_saved = draft.selected(self.seat).is_some() && self.creator.fresh.is_none();
                if is_saved && matches!(self.entry, Entry::Title) && !self.roster.is_site() {
                    controls.push(Control::Delete);
                }
            }
            Step::Letters => {
                controls.push(Control::Field);
                if self.spells_with_buttons() {
                    controls.extend(LETTERS.map(Control::Letter));
                    controls.push(Control::Erase);
                }
            }
            Step::Color => {
                let taken = self.partner().and_then(|seat| draft.selected(seat)).and_then(Profile::color);
                let free = PlayerColor::ALL.iter().enumerate().filter(|(_, color)| Some(**color) != taken);
                controls.extend(free.map(|(index, _)| Control::Choice(index)));
            }
            Step::Look => {
                let count = self.catalog.bases.len() + self.earlier_looks().len();
                controls.extend((0..count).map(Control::Choice));
            }
            // The first choice is to wear nothing there.
            Step::Gear(_) => controls.extend((0..=self.gear_here().len()).map(Control::Choice)),
        }
        controls.push(Control::Next);
        let steps = self.steps();
        if steps.first() != Some(&self.creator.step) {
            controls.push(Control::Back);
        }
        controls.extend(steps.into_iter().map(Control::Tab));
        if self.shows_both_seats() {
            controls.extend([Seat::One, Seat::Two].map(Control::Seat));
        }
        controls.push(Control::Close);
        controls
    }

    /// Both players can be edited in one visit. The title offers the second only once somebody has
    /// sat there, and before a match they are asked in turn instead.
    fn shows_both_seats(&self) -> bool {
        let is_seated = match self.entry {
            Entry::FirstPlay(_) => false,
            Entry::Title => self.draft.as_ref().is_some_and(|draft| draft.selected(Seat::Two).is_some()),
            Entry::Pause(_) => true,
        };
        self.local == [true, true] && is_seated
    }

    /// A controller has no keys, and an Android game's window has no keyboard of its own to open.
    fn spells_with_buttons(&self) -> bool {
        self.gamepad_hint || cfg!(target_os = "android")
    }

    /// The pieces this look has for the place the screen is about.
    fn gear_here(&self) -> Vec<super::Choice> {
        let (Step::Gear(index), Some(draft)) = (self.creator.step, &self.draft) else {
            return vec![];
        };
        let base = self.catalog.base_index(self.catalog.look(draft, self.seat));
        match self.catalog.places().nth(index) {
            Some((place, _)) => self.catalog.gear(base, place).collect(),
            None => vec![],
        }
    }

    pub(super) fn is_chosen(&self, choice: usize) -> bool {
        let Some(draft) = &self.draft else {
            return false;
        };
        let look = self.catalog.look(draft, self.seat);
        match self.creator.step {
            Step::Who => {
                let shown = draft.selected(self.seat).map(Profile::id).filter(|id| Some(*id) != self.creator.fresh);
                self.people().get(choice) == Some(&shown)
            }
            Step::Letters => false,
            Step::Color => draft.selected(self.seat).and_then(Profile::color) == PlayerColor::ALL.get(choice).copied(),
            Step::Look => {
                let earlier = self.earlier_looks();
                let is_earlier = earlier.iter().any(|(_, outfit)| outfit == look);
                match choice.checked_sub(self.catalog.bases.len()) {
                    None => !is_earlier && self.catalog.base_index(look) == choice,
                    Some(index) => earlier.get(index).is_some_and(|(_, outfit)| outfit == look),
                }
            }
            Step::Gear(index) => {
                let place = self.catalog.places().nth(index).and_then(|(place, _)| place);
                let gear = self.gear_here();
                look.piece_in(place) == choice.checked_sub(1).and_then(|index| gear.get(index)).map(|gear| gear.id)
            }
        }
    }

    /// What the screen asks.
    fn question(&self, strings: &Strings) -> String {
        match self.creator.step {
            Step::Who => strings.tr_or("players.ask.who", "Who is playing?").to_owned(),
            Step::Letters => strings.tr_or("players.ask.letters", "Pick 1 to 3 letters").to_owned(),
            Step::Color => strings.tr_or("players.ask.color", "Pick your color").to_owned(),
            Step::Look => strings.tr_or("players.ask.look", "Pick your look").to_owned(),
            Step::Gear(index) => {
                let name = self.catalog.places().nth(index).map_or("", |(_, name)| name.text(strings));
                strings.tr_or("players.ask.gear", "Pick your {gear}").replace("{gear}", &name.to_lowercase())
            }
        }
    }

    /// What the letters are for, said under them. The other choices are pictures of themselves.
    fn explanation<'a>(&self, strings: &'a Strings) -> Option<&'a str> {
        (self.creator.step == Step::Letters)
            .then(|| strings.tr_or("players.why.letters", "They show who you are in multiplayer"))
    }

    fn step_name(&self, step: Step, strings: &Strings) -> String {
        match step {
            Step::Who => strings.tr_or("players.profile", "Player").to_owned(),
            Step::Letters => strings.tr_or("players.letters", "Letters").to_owned(),
            Step::Color => strings.tr_or("players.color", "Color").to_owned(),
            Step::Look => strings.tr_or("players.look", "Look").to_owned(),
            Step::Gear(index) => self.catalog.places().nth(index).map_or("", |(_, name)| name.text(strings)).to_owned(),
        }
    }

    /// What a control is called by whatever reads the screen aloud.
    fn control_name(&self, control: Control, strings: &Strings) -> String {
        match control {
            Control::Field => self.question(strings),
            Control::Letter(letter) => letter.to_string(),
            Control::Erase => strings.tr_or("players.erase", "Erase").to_owned(),
            Control::Choice(choice) => self.choice_name(choice, strings),
            Control::Delete => strings.tr_or("players.remove", "Delete player").to_owned(),
            Control::Next => self.next_name(strings).to_owned(),
            Control::Back => strings.tr_or("players.back", "Back").to_owned(),
            Control::Tab(step) => self.step_name(step, strings),
            Control::Seat(seat) => {
                let code = player::seat_code(self.draft.as_ref(), seat);
                format!("{} {} ({code})", strings.tr_or("players.profile", "Player"), seat as usize + 1)
            }
            Control::Close => strings.tr_or("players.close", "Close").to_owned(),
        }
    }

    pub(super) fn choice_name(&self, choice: usize, strings: &Strings) -> String {
        match self.creator.step {
            Step::Who => match self.people().get(choice).copied().flatten() {
                Some(id) => self.saved_name(id),
                None => strings.tr_or("players.new", "New player").to_owned(),
            },
            Step::Letters => String::new(),
            Step::Color => PlayerColor::ALL.get(choice).map_or("", |color| player::color_name(*color, strings)).to_owned(),
            Step::Look => match choice.checked_sub(self.catalog.bases.len()) {
                None => self.catalog.bases[choice].choice.text(strings).to_owned(),
                Some(index) => self.earlier_looks().get(index).map_or(String::new(), |(name, _)| name.clone()),
            },
            Step::Gear(_) => match choice.checked_sub(1).and_then(|index| self.gear_here().get(index).copied()) {
                Some(gear) => gear.text(strings).to_owned(),
                None => strings.tr_or("players.bare", "None").to_owned(),
            },
        }
    }

    /// What a saved player is called on their card, seen or read aloud: their code, or their name
    /// from before they had one. Two of the same are told apart by number.
    fn saved_name(&self, id: ProfileId) -> String {
        let players = || self.creator.before_filling.iter().flat_map(|before| before.profiles());
        let name = |player: &Profile| player.code().map_or(player.name(), |code| code.as_str()).to_owned();
        let Some(player) = players().find(|player| player.id() == id) else {
            return String::new();
        };
        let shown = name(player);
        if players().filter(|other| name(other) == shown).count() == 1 {
            return shown;
        }
        format!("{shown} ({id})")
    }

    /// The word on the big button.
    fn next_name<'a>(&self, strings: &'a Strings) -> &'a str {
        let is_last = self.steps().last() == Some(&self.creator.step);
        match (is_last, self.entry) {
            (false, _) => strings.tr_or("players.next", "Next"),
            (true, Entry::FirstPlay(_)) => strings.tr_or("players.play", "Play"),
            (true, _) => strings.tr_or("players.finished", "Done"),
        }
    }
}
