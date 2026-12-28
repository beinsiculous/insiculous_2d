//! Who holds each seat, as everyone in the room sees them: a short code, a color and a look.
//!
//! The code rule and the color ids have a twin in the site's `src/lib/shared/player-code.js`, which
//! checks what a phone sends before the game hears of it: change one, change the other. Both read
//! `fixtures/player-identity-v1/codes.json`.

use common::Color;
use input::{PlayerId, RemotePlayerManager, MAX_REMOTE_SEATS};
use serde::{Deserialize, Serialize};

use super::{Outfit, NAME_CHARACTERS};
use crate::party_seats::SeatBadge;

/// Longest code, in characters.
pub const CODE_LIMIT: usize = 3;

/// How long a guest's code and look outlast their connection, so a phone that blinks is still them.
const GUEST_GRACE_SECONDS: f32 = crate::party_seats::PARTY_SEAT_GRACE_SECONDS;

/// The one to three characters a player goes by. Always uppercase, so `em` and `EM` are equal.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PlayerCode(String);

impl TryFrom<String> for PlayerCode {
    type Error = &'static str;
    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::parse(&text).ok_or("not a player code")
    }
}

impl From<PlayerCode> for String {
    fn from(code: PlayerCode) -> Self {
        code.0
    }
}

impl PlayerCode {
    /// Read a typed code. `None` when it is empty, too long, or holds a space or a character the
    /// arcade fonts lack once it is uppercase.
    pub fn parse(typed: &str) -> Option<Self> {
        let code = typed.trim().to_uppercase();
        let is_short = (1..=CODE_LIMIT).contains(&code.chars().count());
        let is_drawable = code.chars().all(|letter| letter != ' ' && NAME_CHARACTERS.contains(letter));
        (is_short && is_drawable).then_some(Self(code))
    }

    /// A code for a player called `name` that none of `taken` has: their initials, or an initial and
    /// a number.
    pub fn suggest(name: &str, taken: &[Self]) -> Self {
        let initials: String = name
            .split([' ', '-'])
            .filter_map(|word| word.chars().next())
            .take(CODE_LIMIT)
            .collect();
        let first = name.chars().next().map(String::from).unwrap_or_default();
        std::iter::once(initials)
            .chain((2..=99).map(|number| format!("{first}{number}")))
            .chain((1..=99).map(|number| format!("P{number}")))
            .filter_map(|text| Self::parse(&text))
            .find(|code| !taken.contains(code))
            .unwrap_or_else(|| Self("P".to_owned()))
    }

    /// The code as it is drawn.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A color a player can choose. Every one is light enough to carry near-black text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlayerColor {
    /// Green.
    Green,
    /// Gold.
    Gold,
    /// Sky.
    Sky,
    /// Pink.
    Pink,
    /// Violet.
    Violet,
    /// Orange.
    Orange,
    /// Mint.
    Mint,
    /// Lemon.
    Lemon,
}

impl PlayerColor {
    /// Every color, in the order the seats start with them. `DEFAULT_SEAT_PALETTE` in the site's
    /// `src/lib/party-room/controller-layouts.js` paints a phone the same until it is told who it is:
    /// change one, change the other.
    pub const ALL: [Self; MAX_REMOTE_SEATS] = [
        Self::Green,
        Self::Gold,
        Self::Sky,
        Self::Pink,
        Self::Violet,
        Self::Orange,
        Self::Mint,
        Self::Lemon,
    ];

    const fn row(self) -> (&'static str, u32, &'static str) {
        match self {
            Self::Green => ("green", 0x3DFA7E, "#3DFA7E"),
            Self::Gold => ("gold", 0xF5C451, "#F5C451"),
            Self::Sky => ("sky", 0x64D2FF, "#64D2FF"),
            Self::Pink => ("pink", 0xFF7AA2, "#FF7AA2"),
            Self::Violet => ("violet", 0xC49BFF, "#C49BFF"),
            Self::Orange => ("orange", 0xFF9E64, "#FF9E64"),
            Self::Mint => ("mint", 0x80ED99, "#80ED99"),
            Self::Lemon => ("lemon", 0xFFE066, "#FFE066"),
        }
    }

    /// The id a save or a message carries.
    pub const fn id(self) -> &'static str {
        self.row().0
    }

    /// As a phone cue carries it, `"#RRGGBB"`.
    pub const fn hex(self) -> &'static str {
        self.row().2
    }

    /// The color to draw with.
    pub fn color(self) -> Color {
        let packed = self.row().1;
        let channel = |shift: u32| ((packed >> shift) & 0xFF) as f32 / 255.0;
        Color::new(channel(16), channel(8), channel(0), 1.0)
    }

    /// The color with this [`id`](Self::id).
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|color| color.id() == id)
    }
}

/// What one player chose. Anything missing falls back: the code to `P<n>`, the color to the seat's
/// own, the outfit to the game's default.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayerIdentity {
    /// Shown wherever the player is labelled.
    pub code: Option<PlayerCode>,
    /// The color asked for, which another player may already have.
    pub color: Option<PlayerColor>,
    /// The look for the game being played.
    pub outfit: Option<Outfit>,
}

impl PlayerIdentity {
    /// Read what a page sends as plain text, where an empty string is a choice not made. A value
    /// that breaks its rule is dropped alone, so a bad color never costs a player their code.
    ///
    /// `look` is one game's saved look as the page keeps it, in JSON: `{"base":"grape","head":"crown"}`.
    pub fn from_text(code: &str, color: &str, look: &str) -> Self {
        let look = serde_json::from_str(look).unwrap_or_default();
        Self {
            code: PlayerCode::parse(code),
            color: PlayerColor::from_id(color),
            outfit: Outfit::read(&look),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Holder {
    #[default]
    Nobody,
    Local,
    Guest,
}

#[derive(Clone, Debug, Default)]
struct SeatHolder {
    identity: PlayerIdentity,
    kind: Holder,
    /// Whether nobody else can take this seat's color. Apart from the color asked for, since a
    /// refused request must not give up the color the seat keeps.
    keeps_color: bool,
}

/// The identity in every seat of the room. One per running game, at `ctx.identities`.
#[derive(Clone, Debug)]
pub struct SeatIdentities {
    holders: [SeatHolder; MAX_REMOTE_SEATS],
    /// Always all eight colors, one to a seat, so no two seats can be drawn alike.
    colors: [PlayerColor; MAX_REMOTE_SEATS],
}

impl Default for SeatIdentities {
    fn default() -> Self {
        Self { holders: Default::default(), colors: PlayerColor::ALL }
    }
}

impl SeatIdentities {
    /// Seat a player at this machine. Returns whether they got the color they asked for: one that
    /// another player chose first stays with them, and this seat keeps the color it has.
    pub fn set_local(&mut self, player: PlayerId, identity: PlayerIdentity) -> bool {
        self.set(player, identity, Holder::Local)
    }

    /// [`set_local`](Self::set_local) for a guest, who is forgotten once they have left.
    pub fn set_guest(&mut self, player: PlayerId, identity: PlayerIdentity) -> bool {
        self.set(player, identity, Holder::Guest)
    }

    fn set(&mut self, player: PlayerId, identity: PlayerIdentity, kind: Holder) -> bool {
        let seat = player.index();
        if seat >= MAX_REMOTE_SEATS {
            return false;
        }
        let wanted = identity.color;
        self.holders[seat] = SeatHolder { identity, kind, keeps_color: wanted.is_some() };
        let Some(wanted) = wanted else { return true };
        let Some(owner) = self.colors.iter().position(|&color| color == wanted) else { return false };
        if owner != seat && self.holders[owner].keeps_color {
            return false;
        }
        self.colors.swap(seat, owner);
        true
    }

    /// Forget who held `player`'s seat.
    pub fn clear(&mut self, player: PlayerId) {
        if let Some(holder) = self.holders.get_mut(player.index()) {
            *holder = SeatHolder::default();
        }
    }

    /// Forget guests who have gone, and whoever held a seat before the guest who just took it.
    /// Runs before a frame's new identities are set, or it would forget those.
    pub(crate) fn follow_room(&mut self, room: &RemotePlayerManager) {
        for seat in 0..MAX_REMOTE_SEATS {
            let player = PlayerId(seat as u8);
            // A seat with no departure to time was never taken, so its guest is not coming back.
            let has_left = self.holders[seat].kind == Holder::Guest
                && !room.seat_connected(player)
                && room.seconds_since_seat_left(player).is_none_or(|seconds| seconds >= GUEST_GRACE_SECONDS);
            if has_left || room.seat_just_connected(player) {
                self.clear(player);
            }
        }
    }

    /// What `player` chose.
    pub fn identity(&self, player: PlayerId) -> Option<&PlayerIdentity> {
        self.holders.get(player.index()).map(|holder| &holder.identity)
    }

    /// The short name on a badge or a scoreboard: the player's code, or `P3` without one.
    pub fn label(&self, player: PlayerId) -> String {
        self.identity(player)
            .and_then(|identity| identity.code.as_ref())
            .map_or_else(|| crate::party_seats::seat_label(player), |code| code.as_str().to_owned())
    }

    /// The color `player` is drawn in, which no other seat has.
    pub fn color(&self, player: PlayerId) -> PlayerColor {
        self.colors[player.index() % MAX_REMOTE_SEATS]
    }

    /// `player` as the big screen shows them.
    pub fn badge(&self, player: PlayerId) -> SeatBadge {
        SeatBadge { label: self.label(player), color: self.color(player) }
    }

    /// What `player`'s phone shows: their label with the part they play, on their color.
    pub fn room_cue(&self, player: PlayerId, part: &str) -> crate::room_cue::RoomCue {
        let label = format!("{} — {part}", self.label(player));
        crate::room_cue::RoomCue::identity(player, label, self.color(player).hex())
    }

    /// What guests are labelled, a `P4` without a code included. Nobody at this machine may take one.
    pub fn guest_codes(&self) -> Vec<PlayerCode> {
        self.held_by(Holder::Guest).filter_map(|player| PlayerCode::parse(&self.label(player))).collect()
    }

    /// Everyone playing at this machine.
    pub fn local_players(&self) -> impl Iterator<Item = PlayerId> + '_ {
        self.held_by(Holder::Local)
    }

    fn held_by(&self, kind: Holder) -> impl Iterator<Item = PlayerId> + '_ {
        let seats = self.holders.iter().enumerate();
        seats.filter(move |(_, holder)| holder.kind == kind).map(|(seat, _)| PlayerId(seat as u8))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::players::GearSlot;

    fn named(code: &str, color: Option<PlayerColor>) -> PlayerIdentity {
        PlayerIdentity { code: PlayerCode::parse(code), color, outfit: None }
    }

    #[test]
    fn codes_follow_the_fixture_the_site_reads_too() {
        #[derive(serde::Deserialize)]
        struct Case {
            typed: String,
            code: Option<String>,
        }
        let cases: Vec<Case> =
            serde_json::from_str(include_str!("../../fixtures/player-identity-v1/codes.json")).unwrap();
        assert!(cases.len() > 10);
        for Case { typed, code } in cases {
            let parsed = PlayerCode::parse(&typed);
            assert_eq!(parsed.as_ref().map(PlayerCode::as_str), code.as_deref(), "{typed:?}");
        }
    }

    #[test]
    fn a_suggested_code_is_the_initials_until_someone_has_them() {
        let suggest = |name, taken: &[&str]| {
            let taken: Vec<_> = taken
                .iter()
                .filter_map(|code| PlayerCode::parse(code))
                .collect();
            PlayerCode::suggest(name, &taken).as_str().to_owned()
        };
        assert_eq!(suggest("Jelly Bean", &[]), "JB");
        assert_eq!(suggest("brave-little-big-toaster", &[]), "BLB");
        assert_eq!(suggest("Jelly Bean", &["jb"]), "J2");
        assert_eq!(suggest("Jelly Bean", &["jb", "j2"]), "J3");
        assert_eq!(suggest("' '", &["''", "'2"]), "'3");
        assert_eq!(
            suggest("", &["p1"]),
            "2",
            "a name that offers nothing still gets a code"
        );
    }

    #[test]
    fn every_color_is_found_by_its_id_and_none_repeats() {
        for (index, color) in PlayerColor::ALL.into_iter().enumerate() {
            assert_eq!(PlayerColor::from_id(color.id()), Some(color));
            assert_eq!(serde_json::to_value(color).unwrap(), color.id());
            assert!(PlayerColor::ALL[..index].iter().all(|other| other.hex() != color.hex()));
            let [red, green, blue] = [1, 3, 5].map(|at| u8::from_str_radix(&color.hex()[at..at + 2], 16).unwrap());
            assert_eq!(color.color(), Color::from_rgba8(red, green, blue, 255));
        }
        assert_eq!(PlayerColor::from_id("beige"), None);
    }

    #[test]
    fn a_seat_reads_its_number_until_a_code_is_set_and_again_once_it_is_cleared() {
        let mut seats = SeatIdentities::default();
        assert_eq!(seats.label(PlayerId(2)), "P3");
        seats.set_local(PlayerId(2), named("em", None));
        assert_eq!(seats.label(PlayerId(2)), "EM");
        seats.clear(PlayerId(2));
        assert_eq!(seats.label(PlayerId(2)), "P3");
        assert!(!seats.set_local(PlayerId(200), named("em", None)));
        assert_eq!(seats.label(PlayerId(200)), "P201");
    }

    #[test]
    fn a_chosen_color_moves_an_unclaimed_one_aside_and_never_takes_a_claimed_one() {
        let mut seats = SeatIdentities::default();
        assert!(seats.set_local(PlayerId(0), named("a", Some(PlayerColor::Pink))));
        assert_eq!(seats.color(PlayerId(0)), PlayerColor::Pink);
        assert_eq!(seats.color(PlayerId(3)), PlayerColor::Green, "the seat that had it takes the one given up");

        let before = seats.color(PlayerId(1));
        assert!(!seats.set_guest(PlayerId(1), named("b", Some(PlayerColor::Pink))));
        assert_eq!(seats.color(PlayerId(1)), before);
        assert_eq!(seats.color(PlayerId(0)), PlayerColor::Pink);

        seats.clear(PlayerId(0));
        assert!(seats.set_guest(PlayerId(1), named("b", Some(PlayerColor::Pink))));
        for color in PlayerColor::ALL {
            assert_eq!((0..8).filter(|&seat| seats.color(PlayerId(seat)) == color).count(), 1);
        }
    }

    #[test]
    fn choosing_the_same_color_again_keeps_it() {
        let mut seats = SeatIdentities::default();
        for _ in 0..2 {
            assert!(seats.set_local(PlayerId(0), named("a", Some(PlayerColor::Sky))));
            assert_eq!(seats.color(PlayerId(0)), PlayerColor::Sky);
        }
    }

    #[test]
    fn a_guest_keeps_their_code_through_a_blink_and_loses_it_once_gone() {
        let mut room = RemotePlayerManager::new();
        let mut seats = SeatIdentities::default();
        room.set_connected_seats(0b10);
        seats.follow_room(&room);
        seats.set_guest(PlayerId::P2, named("em", None));
        room.clear_frame_state();

        room.set_connected_seats(0);
        room.advance_timeouts(GUEST_GRACE_SECONDS / 2.0);
        seats.follow_room(&room);
        assert_eq!(seats.label(PlayerId::P2), "EM");
        room.advance_timeouts(GUEST_GRACE_SECONDS);
        seats.follow_room(&room);
        assert_eq!(seats.label(PlayerId::P2), "P2");

        seats.set_local(PlayerId::P2, named("jo", None));
        seats.follow_room(&room);
        assert_eq!(seats.label(PlayerId::P2), "JO", "an old departure says nothing about a local player");
        room.set_connected_seats(0b10);
        seats.follow_room(&room);
        assert_eq!(seats.label(PlayerId::P2), "P2", "the guest has not said who they are");
    }

    #[test]
    fn each_bad_value_from_a_page_is_dropped_alone() {
        let whole = PlayerIdentity::from_text("em", "sky", r#"{"base":"grape","head":"crown","neck":"gingham"}"#);
        assert_eq!(whole.code, PlayerCode::parse("EM"));
        assert_eq!(whole.color, Some(PlayerColor::Sky));
        let worn = Outfit::new("grape", None).with(GearSlot::Head, Some("crown")).with(GearSlot::Neck, Some("gingham"));
        assert_eq!(whole.outfit, Some(worn));
        assert_eq!(PlayerIdentity::from_text("em", "sky", r#"{"base":"grape","accessory":null}"#).outfit, Some(Outfit::new("grape", None)));
        assert_eq!(PlayerIdentity::from_text("", "", ""), PlayerIdentity::default());
        let partial = PlayerIdentity::from_text("toolong", "sky", r#"{"base":"../grape"}"#);
        assert_eq!(partial, PlayerIdentity { color: Some(PlayerColor::Sky), ..Default::default() });
    }

    #[test]
    fn players_here_and_guests_are_told_apart() {
        let mut seats = SeatIdentities::default();
        assert_eq!(seats.local_players().count(), 0);
        seats.set_local(PlayerId(0), named("em", None));
        seats.set_local(PlayerId(1), named("", None));
        seats.set_guest(PlayerId(3), named("jo", None));
        seats.set_guest(PlayerId(4), named("", None));
        assert_eq!(seats.local_players().collect::<Vec<_>>(), [PlayerId(0), PlayerId(1)]);
        assert_eq!(seats.guest_codes(), ["JO", "P5"].map(|code| PlayerCode::parse(code).unwrap()));
        seats.clear(PlayerId(0));
        seats.clear(PlayerId(3));
        seats.clear(PlayerId(4));
        assert_eq!(seats.local_players().collect::<Vec<_>>(), [PlayerId(1)]);
        assert!(seats.guest_codes().is_empty());
    }

    #[test]
    fn a_refused_color_costs_a_player_nothing_they_had() {
        let mut seats = SeatIdentities::default();
        assert!(seats.set_guest(PlayerId(1), named("b", Some(PlayerColor::Gold))));
        assert!(seats.set_local(PlayerId(0), named("a", Some(PlayerColor::Pink))));
        assert!(!seats.set_guest(PlayerId(1), named("b", Some(PlayerColor::Pink))));
        assert!(!seats.set_guest(PlayerId(2), named("c", Some(PlayerColor::Gold))), "still the second seat's");
        assert_eq!(seats.color(PlayerId(1)), PlayerColor::Gold);
    }

    #[test]
    fn a_guest_in_a_seat_nobody_took_is_forgotten() {
        let mut seats = SeatIdentities::default();
        seats.set_guest(PlayerId(6), named("zed", Some(PlayerColor::Pink)));
        seats.follow_room(&RemotePlayerManager::new());
        assert_eq!(seats.label(PlayerId(6)), "P7");
        assert!(seats.set_local(PlayerId(0), named("a", Some(PlayerColor::Pink))));
    }
}
