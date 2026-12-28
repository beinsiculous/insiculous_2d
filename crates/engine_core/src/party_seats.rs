//! Who is playing in a party room, and how each player is told apart on screen.
//!
//! A party mode asks one [`PartySeats`] who is here instead of reading input for it: the host is
//! always player 1, a guest is here for as long as the room says so, and a second person at the
//! host's machine is here once they join. A guest who drops keeps the seat for
//! [`PARTY_SEAT_GRACE_SECONDS`], so a phone that blinks is not a player who left.
//!
//! What a player is called, and their color, come from [`SeatIdentities`]. No color stands alone:
//! every seat is also drawn with its label.

mod timeline;

use common::{Color, Rect};
use glam::Vec2;
use input::{GameAction, InputHandler, InputSettings, PlayerId};
use ui::{FontHandle, TextAlign, UIContext};

use crate::{
    players::{PlayerColor, SeatIdentities},
    room_cue::RoomCue,
};

/// Most players a party room holds, the host included.
pub const MAX_PARTY_SEATS: usize = input::MAX_REMOTE_SEATS;

/// How long a seat waits for a guest who dropped before the mode treats them as gone.
pub const PARTY_SEAT_GRACE_SECONDS: f32 = 3.0;

/// Near-black, for text on any seat's color.
const BADGE_INK: Color = Color::new(0.04, 0.04, 0.07, 1.0);
const BADGE_PADDING: Vec2 = Vec2::new(5.0, 3.0);
const BADGE_OUTLINE: f32 = 1.5;

/// The seats a game's one- and two-player modes, and the menus that lead to them, answer to. A
/// room for a larger mode seats more guests, who watch those.
pub const CLASSIC_SEATS: usize = 2;

const LOBBY_PANEL: Color = Color::new(0.075, 0.06, 0.12, 0.94);
const LOBBY_INK: Color = Color::new(1.0, 0.96, 0.82, 1.0);
const LOBBY_WIDTH: f32 = 620.0;
const LOBBY_BADGE_TEXT: f32 = 20.0;
const LOBBY_TEXT: f32 = 16.0;
const LOBBY_LINE_HEIGHT: f32 = 22.0;
const LOBBY_LINES: usize = 2;
/// How far the lobby grows with the menus on a small picture: any further and the menu above it
/// would have no room for its rows.
const LOBBY_LARGEST_SCALE: f32 = 1.5;

/// The short name of a seat whose player has no code: `P3`.
pub(crate) fn seat_label(player: PlayerId) -> String {
    format!("P{}", player.index() + 1)
}

/// How one player is told apart on the big screen: their label on their color, from
/// [`SeatIdentities::badge`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatBadge {
    pub label: String,
    pub color: PlayerColor,
}

/// Draw `badge` centered on `center`, in window pixels: its label, dark on its color. Returns the
/// box it covers. A game whose language can change its font passes one whose letters are plain.
pub fn draw_seat_badge(ui: &mut UIContext, center: Vec2, badge: &SeatBadge, text_size: f32, font: Option<FontHandle>) -> Rect {
    let size = badge_size(ui, &badge.label, text_size, font);
    let area = Rect::new(center.x - size.x / 2.0, center.y - size.y / 2.0, size.x, size.y);
    let outline = Vec2::splat(BADGE_OUTLINE);
    let behind = Rect::new(area.x - outline.x, area.y - outline.y, size.x + 2.0 * outline.x, size.y + 2.0 * outline.y);
    ui.rect_rounded(behind, BADGE_INK, 5.0);
    ui.rect_rounded(area, badge.color.color(), 4.0);
    match font {
        Some(font) => ui.label_in_bounds_with_font(&badge.label, area, TextAlign::Center, BADGE_INK, font, text_size),
        None => ui.label_in_bounds_styled(&badge.label, area, TextAlign::Center, BADGE_INK, text_size, 0.0),
    }
    area
}

/// How much room `label` takes as a badge drawn in this font.
pub fn badge_size(ui: &UIContext, label: &str, text_size: f32, font: Option<FontHandle>) -> Vec2 {
    let width = match font {
        Some(_) => ui.measure_text_with_font(label, text_size, font).x,
        None => ui.measure_text_styled(label, text_size).x,
    };
    Vec2::new(width, text_size) + 2.0 * BADGE_PADDING
}

fn party_lobby_area(window_size: Vec2, menu_scale: f32) -> (Rect, f32) {
    let scale = menu_scale.clamp(1.0, LOBBY_LARGEST_SCALE);
    let height = (LOBBY_BADGE_TEXT * 2.0 + LOBBY_LINE_HEIGHT * LOBBY_LINES as f32 + 12.0) * scale;
    let width = (LOBBY_WIDTH * scale).min(window_size.x - 16.0);
    (Rect::new((window_size.x - width) / 2.0, window_size.y - height - 8.0, width, height), scale)
}

/// The part of the window above the lobby. A mode's own menu is laid out in this in place of the
/// window's size, for its drawing and its hit-testing alike, so the lobby never covers a row.
pub fn window_above_party_lobby(window_size: Vec2, menu_scale: f32) -> Vec2 {
    Vec2::new(window_size.x, party_lobby_area(window_size, menu_scale).0.y)
}

/// Draw a party lobby along the bottom of the window, under the mode's own menu: a badge for
/// everyone here, and `lines` that say how to join and what is still missing. `menu_scale` is
/// `ctx.touch.menu_scale()`.
pub fn draw_party_lobby(
    ui: &mut UIContext,
    window_size: Vec2,
    menu_scale: f32,
    seats: &PartySeats,
    identities: &SeatIdentities,
    lines: [&str; LOBBY_LINES],
    font: Option<FontHandle>,
) {
    let (area, scale) = party_lobby_area(window_size, menu_scale);
    let (badge_text, line_height) = (LOBBY_BADGE_TEXT * scale, LOBBY_LINE_HEIGHT * scale);
    ui.rect_rounded(area, LOBBY_PANEL, 10.0);

    let badges: Vec<SeatBadge> = seats.present().map(|player| identities.badge(player)).collect();
    let widest = badges.iter().map(|badge| badge_size(ui, &badge.label, badge_text, font).x).fold(badge_text * 2.3, f32::max);
    // Eight wide codes on a narrow picture: all shrink alike, so none covers its neighbor. Only the
    // text shrinks; the padding round it does not.
    let padding = 2.0 * BADGE_PADDING.x;
    let text_step = widest - padding + badge_text * 0.5;
    let fit = ((area.width / badges.len() as f32 - padding) / text_step).min(1.0);
    let step = text_step * fit + padding;
    let first = area.center().x - step * (badges.len() as f32 - 1.0) / 2.0;
    for (index, badge) in badges.iter().enumerate() {
        let center = Vec2::new(first + step * index as f32, area.y + badge_text * 1.2);
        draw_seat_badge(ui, center, badge, badge_text * fit, font);
    }
    for (index, line) in lines.iter().enumerate() {
        let row = Rect::new(area.x, area.y + badge_text * 2.0 + line_height * index as f32, area.width, line_height);
        let text = LOBBY_TEXT * scale;
        let fitted = ((area.width - 24.0) / ui.measure_text_styled(line, text).x.max(1.0)).min(1.0) * text;
        ui.label_in_bounds_styled(line, row, TextAlign::Center, LOBBY_INK, fitted, 0.0);
    }
}

/// The cues that tell the seats from `first` on that this match has no part for them.
pub fn watching_cues(identities: &SeatIdentities, first: usize) -> Vec<RoomCue> {
    (first..MAX_PARTY_SEATS).map(|seat| identities.room_cue(PlayerId(seat as u8), "Watching")).collect()
}

/// How a party match ended. Everyone is named as they were at that moment: a winner who then
/// leaves is still the one who won, and whoever takes their seat did not.
#[derive(Debug, Clone)]
pub struct PartyResult {
    /// Nobody here is a draw.
    winners: Vec<PlayerId>,
    identities: SeatIdentities,
}

impl PartyResult {
    pub fn new(identities: &SeatIdentities, winners: impl IntoIterator<Item = PlayerId>) -> Self {
        Self {
            winners: winners.into_iter().collect(),
            identities: identities.clone(),
        }
    }

    /// What `player` was called when the match ended.
    pub fn label(&self, player: PlayerId) -> String {
        self.identities.label(player)
    }

    /// Who a match is drawn with: everyone in the room, or once it has a result, everyone as they
    /// were at its end. The board behind the result then agrees with it.
    pub fn shown<'a>(result: &'a Option<Self>, live: &'a SeatIdentities) -> &'a SeatIdentities {
        result.as_ref().map_or(live, |result| &result.identities)
    }

    /// The cue that tells `player`'s phone how the match ended.
    pub fn cue(&self, identities: &SeatIdentities, player: PlayerId) -> RoomCue {
        let names = self.winners.iter().map(|&winner| self.label(winner)).collect::<Vec<_>>().join(" & ");
        // Someone else may have the winner's seat by now. They go by other letters.
        let is_winner = self.winners.contains(&player) && identities.label(player) == self.label(player);
        let part = match (is_winner, self.winners.len()) {
            (_, 0) => "Draw".to_string(),
            (true, 1) => "You win!".to_string(),
            (true, _) => format!("Shared win: {names}"),
            (false, 1) => format!("{names} wins"),
            (false, _) => format!("{names} win"),
        };
        identities.room_cue(player, &part)
    }

    /// [`cue`](Self::cue) for every seat but the host's, whose screen says it.
    pub fn cues(&self, identities: &SeatIdentities, seats: &PartySeats) -> Vec<RoomCue> {
        seats.present().filter(|&player| player != PlayerId::P1).map(|player| self.cue(identities, player)).collect()
    }
}

/// Who holds each seat of a party mode, up to its capacity.
#[derive(Debug, Clone)]
pub struct PartySeats {
    capacity: usize,
    present: [bool; MAX_PARTY_SEATS],
    just_connected: [bool; MAX_PARTY_SEATS],
    /// Seats that stood empty at some moment since [`clear_lapses`](Self::clear_lapses).
    lapsed: [bool; MAX_PARTY_SEATS],
    /// What each player's phone last heard they are called.
    told: [Option<SeatBadge>; MAX_PARTY_SEATS],
    /// Someone at the host's own machine plays as player 2.
    local_partner: bool,
    /// Player 2's own Left or Right takes the seat, as of the last [`update`](Self::update).
    open_to_local_partner: bool,
}

/// Player 2's own actions that take the seat in the lobby.
const JOIN_ACTIONS: [GameAction; 2] = [GameAction::MoveLeft, GameAction::MoveRight];

fn guest_holds_seat(input: &InputHandler, player: PlayerId) -> bool {
    let room = input.remote_players();
    room.seat_connected(player)
        || room.seconds_since_seat_left(player).is_some_and(|seconds| seconds < PARTY_SEAT_GRACE_SECONDS)
}

/// Watchers outside the match cannot keep a local game running through a rotation.
pub(crate) fn has_playing_guest(input: &InputHandler, capacity: usize) -> bool {
    (0..capacity.min(input::MAX_REMOTE_SEATS)).any(|index| guest_holds_seat(input, PlayerId(index as u8)))
}

impl PartySeats {
    /// Seats for up to `capacity` players, the host's taken and the rest empty.
    pub fn new(capacity: usize) -> Self {
        let mut present = [false; MAX_PARTY_SEATS];
        present[0] = true;
        Self {
            capacity: capacity.clamp(1, MAX_PARTY_SEATS),
            present,
            just_connected: [false; MAX_PARTY_SEATS],
            lapsed: [false; MAX_PARTY_SEATS],
            told: Default::default(),
            local_partner: false,
            open_to_local_partner: false,
        }
    }

    /// Read who is here. Call it every frame of the party mode, paused or not.
    ///
    /// `lobby_open` is true while players may still join from the host's machine: there, player
    /// 2's own Left or Right takes the seat, which no menu listens to. A guest in that seat comes
    /// first, and their input is never mistaken for a local press.
    pub fn update(&mut self, input: &InputHandler, players: &InputSettings, lobby_open: bool) {
        let room = input.remote_players();
        let guest_has_the_seat = room.seat_connected(PlayerId::P2);
        self.open_to_local_partner = lobby_open && !guest_has_the_seat && room.player(PlayerId::P2).is_none();
        if guest_has_the_seat {
            self.local_partner = false;
        } else if self.open_to_local_partner {
            self.local_partner |= JOIN_ACTIONS
                .into_iter()
                .any(|action| players.just_activated(PlayerId::P2, action, input));
        }
        for index in 0..self.capacity {
            let player = PlayerId(index as u8);
            self.present[index] = player == PlayerId::P1
                || (player == PlayerId::P2 && self.local_partner)
                || guest_holds_seat(input, player);
            self.lapsed[index] |= !self.present[index];
            self.just_connected[index] |= player != PlayerId::P1 && room.seat_just_connected(player);
            self.just_connected[index] &= self.present[index];
        }
    }

    /// Let go of the second player at the host's machine. Call it when the mode is left.
    pub fn forget_local_partner(&mut self) {
        self.local_partner = false;
    }

    /// Whether `player` holds a seat, counting the grace after a dropped connection.
    pub fn is_present(&self, player: PlayerId) -> bool {
        self.present.get(player.index()).copied().unwrap_or(false)
    }

    /// Whether `player`'s seat has stood empty since the last [`clear_lapses`](Self::clear_lapses),
    /// even if someone has it again.
    pub fn has_lapsed(&self, player: PlayerId) -> bool {
        self.lapsed.get(player.index()).copied().unwrap_or(false)
    }

    /// Forget which seats stood empty. A match that treats whoever returns as someone new calls it
    /// as it starts and after each frame it has judged; a paused frame judges nobody.
    pub fn clear_lapses(&mut self) {
        self.lapsed = [false; MAX_PARTY_SEATS];
    }

    /// Whether `player` plays at the host's machine, and so sees the picture without delay.
    pub fn is_local(&self, player: PlayerId) -> bool {
        player == PlayerId::P1 || (player == PlayerId::P2 && self.local_partner)
    }

    /// Which of the two seats at the host's machine have a player there, as a
    /// [`Wardrobe`](crate::players_menu::Wardrobe) asks.
    pub fn local_humans(&self) -> [bool; 2] {
        [true, self.local_partner]
    }

    /// The players at the host's machine, for the keys a page must leave to the game.
    pub fn local_players(&self) -> &'static [PlayerId] {
        if self.local_partner { &[PlayerId::P1, PlayerId::P2] } else { &[PlayerId::P1] }
    }

    /// What Tab does in the lobby: it is the game's only when it is the key that takes player 2's
    /// seat, and only while someone here may take it.
    #[cfg(feature = "player-menu")]
    pub fn lobby_tab_use(&self, players: &InputSettings) -> crate::players_menu::TabUse<'static> {
        let tab = input::PlayerSource::Keyboard(winit::keyboard::KeyCode::Tab);
        let joins = players.player(PlayerId::P2).is_some_and(|bindings| {
            bindings.all_bindings().any(|(action, sources)| JOIN_ACTIONS.contains(&action) && sources.contains(&tab))
        });
        if self.open_to_local_partner && joins {
            crate::players_menu::TabUse::Custom
        } else {
            crate::players_menu::TabUse::Menu
        }
    }

    /// Whether `player` holds `action`, read only from whoever has the seat: the phone for a
    /// guest, the host's machine for a local player. A keyboard still bound to a guest's seat
    /// cannot steer it.
    pub fn is_active(&self, player: PlayerId, action: GameAction, input: &InputHandler, players: &InputSettings) -> bool {
        if self.is_local(player) {
            return players.is_active(player, action, input);
        }
        input.remote_players().player(player).is_some_and(|guest| guest.is_action_active(action))
    }

    /// Whether `action` was held at the end of the previous frame by whoever holds `player`.
    pub fn was_active(&self, player: PlayerId, action: GameAction, input: &InputHandler, players: &InputSettings) -> bool {
        if self.is_local(player) {
            return players.was_active(player, action, input);
        }
        input.remote_players().player(player).is_some_and(|guest| guest.was_action_active(action))
    }

    /// [`is_active`](Self::is_active), on the frame it begins.
    pub fn just_activated(&self, player: PlayerId, action: GameAction, input: &InputHandler, players: &InputSettings) -> bool {
        if self.is_local(player) {
            return players.just_activated(player, action, input);
        }
        input.remote_players().player(player).is_some_and(|guest| guest.is_action_just_activated(action))
    }

    /// Where whoever has the seat steers, right and up positive, each axis within one.
    pub fn movement(&self, player: PlayerId, input: &InputHandler, players: &InputSettings) -> Vec2 {
        if self.is_local(player) {
            return Vec2::new(players.move_x(player, input), players.move_y(player, input));
        }
        input.remote_players().player(player).map_or(Vec2::ZERO, |guest| {
            let (x, y) = guest.movement();
            Vec2::new(x.clamp(-1.0, 1.0), y.clamp(-1.0, 1.0))
        })
    }

    /// Everyone here, lowest seat first.
    pub fn present(&self) -> impl Iterator<Item = PlayerId> + '_ {
        (0..self.capacity).filter(|&index| self.present[index]).map(|index| PlayerId(index as u8))
    }

    /// How many are here.
    pub fn count(&self) -> usize {
        self.present().count()
    }

    /// Everyone here, to be told who they are as a match starts.
    pub fn tell_everyone(&mut self, identities: &SeatIdentities) -> Vec<PlayerId> {
        self.told = Default::default();
        self.to_tell(identities)
    }

    /// Whoever has to be told who they are: a guest who has connected since the last call, since a cue
    /// reaches only a phone that is there when it is sent, and anyone whose label or color has changed.
    /// Another player's choice can do that, by taking a color this one had only been lent.
    pub fn to_tell(&mut self, identities: &SeatIdentities) -> Vec<PlayerId> {
        let here: Vec<PlayerId> = self.present().collect();
        here.into_iter()
            .filter(|player| {
                let badge = Some(identities.badge(*player));
                let is_news = self.told[player.index()] != badge;
                self.told[player.index()] = badge;
                let has_arrived = std::mem::take(&mut self.just_connected[player.index()]);
                is_news || has_arrived
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "party_seats_tests.rs"]
mod tests;
