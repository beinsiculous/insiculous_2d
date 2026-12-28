//! Who is playing in a party room, and how each player is told apart on screen.
//!
//! A party mode asks one [`PartySeats`] who is here instead of reading input for it: the host is
//! always player 1, a guest is here for as long as the room says so, and a second person at the
//! host's machine is here once they join. A guest who drops keeps the seat for
//! [`PARTY_SEAT_GRACE_SECONDS`], so a phone that blinks is not a player who left.
//!
//! The eight seat colors are [`PlayerColor::ALL`], the same as `DEFAULT_SEAT_PALETTE` in the site's
//! `src/lib/party-room/controller-layouts.js`, which paints them on the phones: change one, change
//! the other. No color stands alone: every seat is also drawn with its number.

mod timeline;

use common::{Color, Rect};
use glam::Vec2;
use input::{GameAction, InputHandler, InputSettings, PlayerId};
use ui::{FontHandle, TextAlign, UIContext};

use crate::{players::PlayerColor, room_cue::RoomCue};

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

/// The color `player` has on the host's screen and on their own phone.
pub fn seat_color(player: PlayerId) -> Color {
    PlayerColor::ALL[player.index() % MAX_PARTY_SEATS].color()
}

/// [`seat_color`] as an identity cue carries it, `"#RRGGBB"`.
pub fn seat_color_hex(player: PlayerId) -> &'static str {
    PlayerColor::ALL[player.index() % MAX_PARTY_SEATS].hex()
}

/// The short name on a seat's badge: `P3`.
pub fn seat_label(player: PlayerId) -> String {
    format!("P{}", player.index() + 1)
}

/// Draw `player`'s badge centered on `center`, in window pixels: the seat's number, dark on its
/// color. Returns the box it covers. A game whose language can change its font passes one whose
/// digits are plain.
pub fn draw_seat_badge(ui: &mut UIContext, center: Vec2, player: PlayerId, text_size: f32, font: Option<FontHandle>) -> Rect {
    let label = seat_label(player);
    let size = Vec2::new(ui.measure_text_styled(&label, text_size).x, text_size) + 2.0 * BADGE_PADDING;
    let badge = Rect::new(center.x - size.x / 2.0, center.y - size.y / 2.0, size.x, size.y);
    let outline = Vec2::splat(BADGE_OUTLINE);
    let behind = Rect::new(badge.x - outline.x, badge.y - outline.y, size.x + 2.0 * outline.x, size.y + 2.0 * outline.y);
    ui.rect_rounded(behind, BADGE_INK, 5.0);
    ui.rect_rounded(badge, seat_color(player), 4.0);
    match font {
        Some(font) => ui.label_in_bounds_with_font(&label, badge, TextAlign::Center, BADGE_INK, font, text_size),
        None => ui.label_in_bounds_styled(&label, badge, TextAlign::Center, BADGE_INK, text_size, 0.0),
    }
    badge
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
    lines: [&str; LOBBY_LINES],
    font: Option<FontHandle>,
) {
    let (area, scale) = party_lobby_area(window_size, menu_scale);
    let (badge_text, line_height) = (LOBBY_BADGE_TEXT * scale, LOBBY_LINE_HEIGHT * scale);
    ui.rect_rounded(area, LOBBY_PANEL, 10.0);

    let step = badge_text * 2.8;
    let first = area.x + (area.width - step * (seats.count() as f32 - 1.0)) / 2.0;
    for (index, player) in seats.present().enumerate() {
        let center = Vec2::new(first + step * index as f32, area.y + badge_text * 1.2);
        draw_seat_badge(ui, center, player, badge_text, font);
    }
    for (index, line) in lines.iter().enumerate() {
        let row = Rect::new(area.x, area.y + badge_text * 2.0 + line_height * index as f32, area.width, line_height);
        let text = LOBBY_TEXT * scale;
        let fitted = ((area.width - 24.0) / ui.measure_text_styled(line, text).x.max(1.0)).min(1.0) * text;
        ui.label_in_bounds_styled(line, row, TextAlign::Center, LOBBY_INK, fitted, 0.0);
    }
}

/// The cue that tells `player`'s phone who it is in this mode: "Player 3 — Top Tong".
pub fn seat_cue(player: PlayerId, role: &str) -> RoomCue {
    RoomCue::identity(player, format!("Player {} — {role}", player.index() + 1), seat_color_hex(player))
}

/// The cues that tell the seats from `first` on that this match has no part for them.
pub fn watching_cues(first: usize) -> Vec<RoomCue> {
    (first..MAX_PARTY_SEATS).map(|seat| seat_cue(PlayerId(seat as u8), "Watching")).collect()
}

/// The cue that tells `player`'s phone how the match ended. Nobody in `winners` is a draw.
pub fn result_cue(player: PlayerId, winners: &[PlayerId]) -> RoomCue {
    let names: Vec<String> = winners.iter().map(|winner| (winner.index() + 1).to_string()).collect();
    let role = match (winners.contains(&player), winners.len()) {
        (_, 0) => "Draw".to_string(),
        (true, 1) => "You win!".to_string(),
        (true, _) => format!("Shared win: {}", names.join(" & ")),
        (false, 1) => format!("Player {} wins", names[0]),
        (false, _) => format!("Players {} win", names.join(" & ")),
    };
    seat_cue(player, &role)
}

/// [`result_cue`] for every seat but the host's, whose screen says it.
pub fn result_cues(seats: &PartySeats, winners: &[PlayerId]) -> Vec<RoomCue> {
    seats.present().filter(|&player| player != PlayerId::P1).map(|player| result_cue(player, winners)).collect()
}

/// Who holds each seat of a party mode, up to its capacity.
#[derive(Debug, Clone)]
pub struct PartySeats {
    capacity: usize,
    present: [bool; MAX_PARTY_SEATS],
    just_connected: [bool; MAX_PARTY_SEATS],
    /// Seats that stood empty at some moment since [`clear_lapses`](Self::clear_lapses).
    lapsed: [bool; MAX_PARTY_SEATS],
    /// Someone at the host's own machine plays as player 2.
    local_partner: bool,
    /// Player 2's own Left or Right takes the seat, as of the last [`update`](Self::update).
    open_to_local_partner: bool,
}

/// Player 2's own actions that take the seat in the lobby.
const JOIN_ACTIONS: [GameAction; 2] = [GameAction::MoveLeft, GameAction::MoveRight];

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
            let in_grace = room
                .seconds_since_seat_left(player)
                .is_some_and(|seconds| seconds < PARTY_SEAT_GRACE_SECONDS);
            self.present[index] = player == PlayerId::P1
                || (player == PlayerId::P2 && self.local_partner)
                || room.seat_connected(player)
                || in_grace;
            self.lapsed[index] |= !self.present[index];
            self.just_connected[index] = player != PlayerId::P1 && room.seat_just_connected(player);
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

    /// Guests who connected this frame. A cue reaches only whoever is there when it is sent, so
    /// these are the ones to tell who they are.
    pub fn just_connected(&self) -> impl Iterator<Item = PlayerId> + '_ {
        (0..self.capacity).filter(|&index| self.just_connected[index]).map(|index| PlayerId(index as u8))
    }
}

#[cfg(test)]
#[path = "party_seats_tests.rs"]
mod tests;
