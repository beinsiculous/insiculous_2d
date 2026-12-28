//! Shared pause mechanism: state, toggle, and the standard pause menu.
//!
//! The engine owns the mechanism — Menu (Escape / any pad's Start) toggles,
//! [`MenuInput`] navigates, and the menu offers Resume / Restart / Quit to
//! Title / Exit Game. Games own the meaning: they decide which states are pausable,
//! call [`PauseMenu::update`] there, skip their entire gameplay update while
//! paused (no physics step, no timers), and map [`PauseAction::Restart`] /
//! [`PauseAction::QuitToTitle`] onto their own `start_game` / `reset_to_title`.
//!
//! ```
//! use engine_core::{PauseAction, PauseMenu};
//! use glam::Vec2;
//! use input::{InputHandler, InputSettings};
//!
//! let mut pause = PauseMenu::new();
//! let settings = InputSettings::default_two_player();
//! let input = InputHandler::new();
//! let window_size = Vec2::new(800.0, 600.0);
//!
//! // Each frame, from a pausable gameplay state:
//! match pause.update(&settings, &input, window_size) {
//!     PauseAction::Restart => { /* self.start_game(...) */ }
//!     PauseAction::QuitToTitle => { /* self.reset_to_title(...) */ }
//!     PauseAction::ExitGame => { /* ctx.request_exit() */ }
//!     PauseAction::Resumed => { /* skip this frame; unfreeze next */ }
//!     PauseAction::Idle => {}
//! }
//! // ctx.time_scale = pause.time_scale();   // freezes engine particles
//! if pause.is_active() { /* skip gameplay; draw the overlay in the UI pass */ }
//! ```
//!
//! The example uses the fixed four-row API. To add Players, use the
//! context-aware pair `update_with_settings` and `draw_with_settings`
//! and consume `take_players_request` before resuming play. A mode whose
//! actors wear no outfits turns the row off with `offer_players`.

use glam::Vec2;
use input::{GameAction, InputHandler, InputSettings};
use ui::{Color, Rect, UIContext, UiLayer};
use winit::keyboard::KeyCode;

use crate::contexts::GameContext;
use crate::menu_input::MenuInput;
use crate::menu_panel::{MenuPanel, MenuStyle};
use crate::settings_menu::{SettingsDescriptor, SettingsMenu};

/// Width of the pause window — `update` (hit-testing) and `draw_labeled`
/// (rendering) must agree on the same panel geometry.
const PANEL_WIDTH: f32 = 300.0;

/// What the pause menu decided this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PauseAction {
    /// Nothing changed: either not paused, or paused and still browsing.
    Idle,
    /// The player unpaused (toggle or the Resume item). Games should skip
    /// the rest of this frame's update so the resuming keypress can't leak
    /// into gameplay; the world unfreezes next frame.
    Resumed,
    /// The player picked Restart — restart the current match. Unpauses.
    Restart,
    /// The player picked Quit to Title. Unpauses.
    QuitToTitle,
    /// The player picked Exit Game — call `ctx.request_exit()` for a
    /// clean engine shutdown. Unpauses (moot once the loop exits).
    ExitGame,
}

/// The pause menu's item labels, in selection order.
const ITEMS: [&str; 4] = ["Resume", "Restart", "Quit to Title", "Exit Game"];

/// Default hint footer shown under the pause items.
const HINT: &str = "ESC resumes - SPACE/ENTER or click confirms";

/// Localizable label set for the pause menu. The defaults are the built-in
/// English labels, so `PauseMenu::draw` keeps working unchanged; localized
/// games build one per frame from `ctx.strings.tr(...)` and call
/// [`PauseMenu::draw_labeled`]. Item order matches the selection order:
/// Resume, Restart, Quit to Title, Exit Game.
#[derive(Debug, Clone, Copy)]
pub struct PauseMenuLabels<'a> {
    /// Panel title (default "PAUSED")
    pub title: &'a str,
    /// The four menu items in selection order
    pub items: [&'a str; 4],
    /// Hint footer under the items
    pub hint: &'a str,
}

impl Default for PauseMenuLabels<'_> {
    fn default() -> Self {
        Self {
            title: "PAUSED",
            items: ITEMS,
            hint: HINT,
        }
    }
}

/// A pause row a test taps.
#[cfg(any(test, feature = "test-support"))]
#[derive(Debug, Clone, Copy)]
pub(crate) enum PauseRow {
    Resume,
    Settings,
    Restart,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PauseItem {
    #[cfg(feature = "player-menu")]
    Players,
    Resume,
    Settings,
    Restart,
    QuitToTitle,
    ExitGame,
}

/// Pause state + menu. Embed one per game and drive it from the game's
/// pausable states (see the module docs for the frame pattern).
#[derive(Debug)]
pub struct PauseMenu {
    active: bool,
    selection: u8,
    items: Vec<PauseItem>,
    settings: Option<SettingsMenu>,
    #[cfg(feature = "player-menu")]
    players_requested: bool,
    #[cfg(feature = "player-menu")]
    players_label: (&'static str, &'static str),
    locale_changed: bool,
}

impl Default for PauseMenu {
    fn default() -> Self {
        Self::new()
    }
}

impl PauseMenu {
    pub fn new() -> Self {
        Self {
            active: false,
            selection: 0,
            items: vec![
                PauseItem::Resume,
                PauseItem::Restart,
                PauseItem::QuitToTitle,
                PauseItem::ExitGame,
            ],
            settings: None,
            #[cfg(feature = "player-menu")]
            players_requested: false,
            #[cfg(feature = "player-menu")]
            players_label: ("players.title", "Players"),
            locale_changed: false,
        }
    }

    /// Create a pause menu with an embedded shared [`SettingsMenu`] entry.
    #[must_use]
    pub fn with_settings(descriptor: SettingsDescriptor) -> Self {
        Self {
            active: false,
            selection: 0,
            items: vec![
                PauseItem::Resume,
                PauseItem::Settings,
                PauseItem::Restart,
                PauseItem::QuitToTitle,
                PauseItem::ExitGame,
            ],
            settings: Some(SettingsMenu::new(descriptor)),
            #[cfg(feature = "player-menu")]
            players_requested: false,
            #[cfg(feature = "player-menu")]
            players_label: ("players.title", "Players"),
            locale_changed: false,
        }
    }

    /// [`with_players`](Self::with_players) for a game whose players make a character before they
    /// play: the row reads Profile.
    #[cfg(feature = "player-menu")]
    #[must_use]
    pub fn with_profile(mut self) -> Self {
        self.players_label = ("players.profileTitle", "Profile");
        self.with_players()
    }

    /// Enable a local Players entry for [Self::update_with_settings] and
    /// [Self::draw_with_settings]. The four-row [Self::update] and [Self::draw]
    /// API has no local-only modal support and ignores optional entries.
    #[cfg(feature = "player-menu")]
    #[must_use]
    pub fn with_players(mut self) -> Self {
        self.offer_players(true);
        self
    }

    /// Show the Players entry or leave it out, for a mode whose actors wear no outfits.
    #[cfg(feature = "player-menu")]
    pub fn offer_players(&mut self, offered: bool) {
        match self.items.iter().position(|&item| item == PauseItem::Players) {
            None if offered => self.items.insert(1, PauseItem::Players),
            Some(index) if !offered => {
                self.items.remove(index);
            }
            _ => {}
        }
    }

    /// Consume this frame's request without changing the paused state.
    #[cfg(feature = "player-menu")]
    pub fn take_players_request(&mut self) -> bool {
        std::mem::take(&mut self.players_requested)
    }

    /// Drop the Restart and Quit to Title rows from a settings-enabled menu, for a game with
    /// no match to restart and no title screen to return to. [`update`](Self::update) and
    /// [`draw`](Self::draw) keep their fixed four rows.
    #[must_use]
    pub fn without_match_rows(mut self) -> Self {
        self.items.retain(|item| !matches!(item, PauseItem::Restart | PauseItem::QuitToTitle));
        self
    }

    /// Whether the game is currently paused.
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Close the pause overlay and any embedded Settings menu without emitting
    /// a transition action (used when the editor stops a play session).
    pub fn close(&mut self) {
        self.active = false;
        self.selection = 0;
        #[cfg(feature = "player-menu")]
        {
            self.players_requested = false;
        }
        self.locale_changed = false;
        if let Some(settings) = self.settings.as_mut() {
            settings.close();
        }
    }

    /// Whether the embedded Settings Menu overlay is currently open.
    #[must_use]
    pub fn settings_open(&self) -> bool {
        self.settings.as_ref().is_some_and(SettingsMenu::is_open)
    }

    /// Consume and return whether the player switched language inside the
    /// embedded Settings Menu since the last check.
    pub fn take_locale_changed(&mut self) -> bool {
        std::mem::take(&mut self.locale_changed)
    }

    /// `0.0` while paused, `1.0` otherwise — assign to `ctx.time_scale`
    /// every frame so engine-side particles freeze with the game.
    pub fn time_scale(&self) -> f32 {
        if self.active { 0.0 } else { 1.0 }
    }

    /// Advance the settings-enabled pause menu using full [`GameContext`]
    /// services: immutable emergency `Escape` / local `Start` pause entry,
    /// local-only ownership on both open and close (Party Room safe), modal
    /// input capture, UI-point hit-testing inside `ctx.game_ui_bounds()`, and
    /// embedded [`SettingsMenu`].
    pub fn update_with_settings(&mut self, ctx: &mut GameContext) -> PauseAction {
        ctx.at_menu_scale(|ctx| self.advance_with_settings(ctx))
    }

    fn advance_with_settings(&mut self, ctx: &mut GameContext) -> PauseAction {
        // Someone playing on a phone who switches away cannot hold the game with a key.
        let turned_locally = ctx.input.touches().turned()
            && !(0..input::MAX_REMOTE_SEATS).any(|seat| ctx.input.remote_players().seat_connected(input::PlayerId(seat as u8)));
        let left_the_screen = ctx.touch.is_shown() && (ctx.input.focus_lost() || turned_locally);
        let local_menu_pressed =
            local_menu_just_pressed(ctx.players, ctx.input) || (left_the_screen && !self.active);

        if !self.active {
            if local_menu_pressed {
                self.active = true;
                self.selection = 0;
                ctx.request_modal_input_capture();
            }
            return PauseAction::Idle;
        }

        ctx.request_modal_input_capture();
        if let Some(settings) = self.settings.as_mut() {
            if settings.is_open() {
                let outcome = settings.advance(ctx);
                self.locale_changed |= outcome.locale_changed;
                return PauseAction::Idle;
            }
        }

        let nav = MenuInput::read_local(ctx.input);
        if local_menu_pressed || nav.back {
            self.active = false;
            return PauseAction::Resumed;
        }

        self.selection = nav.navigate(self.selection, self.items.len() as u8);
        let bounds = ctx.game_ui_bounds();
        let panel = Self::panel_in("", bounds, self.items.len());
        let mouse_pos = ctx.ui.mouse_pos();
        let pointer_allowed = !ctx.ui.is_blocked_above(UiLayer::Modal, mouse_pos);
        let moved = ctx.input.mouse_movement_delta() != (0.0, 0.0);
        if pointer_allowed && moved {
            if let Some(hovered) = panel.row_at(mouse_pos) {
                self.selection = hovered;
            }
        }
        let clicked = if pointer_allowed && ctx.ui.mouse_just_pressed() {
            panel.row_at(mouse_pos)
        } else {
            None
        };

        if nav.confirm || clicked.is_some() {
            if let Some(clicked_row) = clicked {
                self.selection = clicked_row;
            }
            let chosen = self
                .items
                .get(self.selection as usize)
                .copied()
                .unwrap_or(PauseItem::Resume);
            return match chosen {
                #[cfg(feature = "player-menu")]
                PauseItem::Players => {
                    self.players_requested = true;
                    PauseAction::Idle
                }
                PauseItem::Settings => {
                    if let Some(settings) = self.settings.as_mut() {
                        settings.open();
                    }
                    PauseAction::Idle
                }
                PauseItem::Resume => {
                    self.active = false;
                    PauseAction::Resumed
                }
                PauseItem::Restart => {
                    self.active = false;
                    PauseAction::Restart
                }
                PauseItem::QuitToTitle => {
                    self.active = false;
                    PauseAction::QuitToTitle
                }
                // Still paused: a host may park the exit behind a prompt, and cancelling that
                // prompt must return to this menu, not to live gameplay.
                PauseItem::ExitGame => PauseAction::ExitGame,
            };
        }
        PauseAction::Idle
    }

    /// Advance the pause state machine one frame.
    ///
    /// Not paused: a Menu edge (Escape / any pad's Start, either player)
    /// pauses. Paused: Menu or back (Escape/Start/B) always resumes —
    /// the same button that pauses unpauses, predictably — confirm
    /// (Space/Enter/A) executes the highlighted item, hovering the mouse
    /// moves the highlight, and a left-click on a row executes that row.
    /// `window_size` locates the menu window for mouse hit-testing (the
    /// same geometry [`draw`](Self::draw) renders at); pass
    /// `ctx.window_size`. The mouse is read here, inside the paused branch
    /// only, so gameplay never sees the clicks.
    pub fn update(
        &mut self,
        players: &InputSettings,
        input: &InputHandler,
        window_size: Vec2,
    ) -> PauseAction {
        let menu_pressed = players.just_activated_any(GameAction::Menu, input);

        if !self.active {
            if menu_pressed {
                self.active = true;
                self.selection = 0;
            }
            return PauseAction::Idle;
        }

        let nav = MenuInput::read(input);
        // Toggle/back wins over confirm so pad Start (bound to both) always
        // resumes rather than executing whatever happens to be highlighted.
        if menu_pressed || nav.back {
            self.active = false;
            return PauseAction::Resumed;
        }

        self.selection = nav.navigate(self.selection, ITEMS.len() as u8);
        let mouse = Self::panel("", window_size).mouse_select(input);
        if let Some(hovered) = mouse.hovered {
            self.selection = hovered;
        }
        if nav.confirm || mouse.clicked.is_some() {
            if let Some(clicked) = mouse.clicked {
                self.selection = clicked;
            }
            self.active = false;
            return match self.selection {
                0 => PauseAction::Resumed,
                1 => PauseAction::Restart,
                2 => PauseAction::QuitToTitle,
                _ => PauseAction::ExitGame,
            };
        }
        PauseAction::Idle
    }

    /// The pause window's layout — shared by `update` (hit-testing) and
    /// `draw_labeled` (rendering) so clicks always land where rows draw.
    fn panel(title: &str, window_size: Vec2) -> MenuPanel {
        MenuPanel::new(title, window_size / 2.0, PANEL_WIDTH, ITEMS.len()).fitted_to(window_size.y)
    }

    /// Pause window layout centered inside `bounds` (UI points), clamped for
    /// compact viewports and shared by `update_with_settings` and
    /// `draw_labeled_with_settings`.
    fn panel_in(title: &str, bounds: Rect, row_count: usize) -> MenuPanel {
        let width = PANEL_WIDTH.min((bounds.width - 16.0).max(160.0));
        let center = Vec2::new(bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.5);
        MenuPanel::new(title, center, width, row_count).fitted_to(bounds.height)
    }

    /// The middle of the row for `action`'s entry in the game's window, for a test that taps it.
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) fn row_centre(&self, ctx: &mut GameContext, row: PauseRow) -> Vec2 {
        let item = match row {
            PauseRow::Resume => PauseItem::Resume,
            PauseRow::Settings => PauseItem::Settings,
            PauseRow::Restart => PauseItem::Restart,
        };
        let index = self.items.iter().position(|&listed| listed == item).expect("the menu lists the row");
        ctx.at_menu_scale(|ctx| {
            let row = Self::panel_in("", ctx.game_ui_bounds(), self.items.len()).row_rect(index);
            (row.position() + row.size() / 2.0) * ctx.ui.pixels_per_point()
        })
    }

    /// Draw the settings-enabled pause menu (or its embedded [`SettingsMenu`])
    /// inside `ctx.game_ui_bounds()` on [`UiLayer::Modal`].
    pub fn draw_with_settings(&self, ctx: &mut GameContext, style: &MenuStyle) {
        self.draw_labeled_with_settings(ctx, style, &PauseMenuLabels::default());
    }

    /// [`draw_with_settings`](Self::draw_with_settings) with caller-supplied
    /// localized labels; the Settings row resolves via `pause.settings`.
    pub fn draw_labeled_with_settings(
        &self,
        ctx: &mut GameContext,
        style: &MenuStyle,
        labels: &PauseMenuLabels<'_>,
    ) {
        if !self.active {
            return;
        }
        if let Some(settings) = self.settings.as_ref() {
            if settings.is_open() {
                settings.draw_in_context(ctx, style);
                return;
            }
        }
        ctx.at_menu_scale(|ctx| self.draw_rows(ctx, style, labels));
    }

    fn draw_rows(&self, ctx: &mut GameContext, style: &MenuStyle, labels: &PauseMenuLabels<'_>) {
        let bounds = ctx.game_ui_bounds();
        let panel = Self::panel_in(labels.title, bounds, self.items.len());
        let screen_points = ctx.ui.window_size();
        let screen = Rect::new(0.0, 0.0, screen_points.x.max(1.0), screen_points.y.max(1.0));
        let settings_label = ctx.strings.tr_or("pause.settings", "Settings").to_string();

        ctx.ui.begin_overlay_in(UiLayer::Modal, screen);
        let scrim = Color::new(0.0, 0.0, 0.0, 0.55);
        ctx.ui.panel_styled(screen, scrim, scrim, 0.0);
        let mut y = panel.begin(ctx.ui, style);
        for (index, &item) in self.items.iter().enumerate() {
            let text = match item {
                PauseItem::Resume => labels.items[0],
                #[cfg(feature = "player-menu")]
                PauseItem::Players => ctx
                    .strings
                    .tr_or(self.players_label.0, self.players_label.1),
                PauseItem::Settings => &settings_label,
                PauseItem::Restart => labels.items[1],
                PauseItem::QuitToTitle => labels.items[2],
                PauseItem::ExitGame => labels.items[3],
            };
            y = panel.item(ctx.ui, y, text, index as u8 == self.selection, style);
        }
        // The hint names keys, and each row here is its own button.
        panel.hint(ctx.ui, ctx.touch.wording(labels.hint, ""), style);
        ctx.ui.end_overlay();
    }

    /// Draw the standard pause overlay (input-blocking, dimmed backdrop,
    /// menu-panel chrome). Call from the game's UI pass while
    /// [`is_active`](Self::is_active); the frozen world stays visible
    /// beneath it.
    pub fn draw(&self, ui: &mut UIContext, window_size: Vec2, style: &MenuStyle) {
        self.draw_labeled(ui, window_size, style, &PauseMenuLabels::default());
    }

    /// [`draw`](Self::draw) with caller-supplied (typically localized)
    /// labels. Item order is fixed: Resume, Restart, Quit to Title, Exit.
    pub fn draw_labeled(
        &self,
        ui: &mut UIContext,
        window_size: Vec2,
        style: &MenuStyle,
        labels: &PauseMenuLabels<'_>,
    ) {
        let panel = Self::panel(labels.title, window_size);
        panel.draw_as_overlay(ui, window_size, style, |panel, ui, mut y| {
            for (i, item) in labels.items.iter().enumerate() {
                y = panel.item(ui, y, item, i as u8 == self.selection, style);
            }
            panel.hint(ui, labels.hint, style);
        });
    }
}

/// Local-only pause toggle check: emergency `Escape`, any local gamepad
/// `Start`, the on-screen Menu button, or any local keyboard/mouse/assigned-pad binding on
/// `GameAction::Menu`. Strictly excludes Party Room remote controllers so a
/// remote guest cannot pause a match they cannot unpause.
fn local_menu_just_pressed(players: &InputSettings, input: &InputHandler) -> bool {
    if input.is_key_just_pressed(KeyCode::Escape)
        || MenuInput::read_local_start_pressed(input)
        || input.touches().controls().is_action_just_activated(GameAction::Menu)
    {
        return true;
    }
    (0..players.player_count()).any(|slot_index| {
        let Some(bindings) = players.player(input::PlayerId(slot_index as u8)) else {
            return false;
        };
        let pad = bindings.pad();
        bindings.bindings(GameAction::Menu).iter().any(|&source| match source {
            input::PlayerSource::Keyboard(key) => input.is_key_just_pressed(key),
            input::PlayerSource::Mouse(button) => input.is_mouse_button_just_pressed(button),
            input::PlayerSource::PadButton(button) => pad.is_some_and(|pad_id| {
                input
                    .gamepads()
                    .get_gamepad(pad_id)
                    .is_some_and(|gamepad| gamepad.is_button_just_pressed(button))
            }),
            input::PlayerSource::PadAxis(axis, direction) => pad.is_some_and(|pad_id| {
                input
                    .gamepads()
                    .get_gamepad(pad_id)
                    .is_some_and(|gamepad| {
                        gamepad.axis_just_activated(axis, direction, input::AXIS_ACTIVATION_THRESHOLD)
                    })
            }),
        })
    })
}

#[cfg(test)]
#[path = "pause_tests.rs"]
mod tests;
