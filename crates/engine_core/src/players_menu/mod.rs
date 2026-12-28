//! Local-only character editing. The game owns its catalog, gameplay role and sprite mapping.
//! Drive this modal before dispatching game input, including while paused.
pub(crate) mod access;
mod catalog;
mod controls;
mod creator;
mod dressed;
mod listing;
pub mod markers;
pub mod names;
mod render;
mod tab;
mod wardrobe;
#[cfg(not(target_arch = "wasm32"))]
pub use listing::WardrobeExportError;
pub use listing::{ListedCell, ListedGear, ListedLayer, ListedLook, WardrobeListing};
pub use tab::{route_page_tab, TabUse};
pub use wardrobe::{SheetLook, Wardrobe, WardrobeUpdate};
#[cfg(test)]
mod tests;
use crate::{
    contexts::GameContext,
    menu_input::MenuInput,
    players::{EditError, Outfit, Players, ProfileId, Roster, SaveStatus, Seat, NAME_CHARACTERS, NAME_LIMIT},
};
pub use dressed::draw_dressed_cell;
pub use catalog::{matching_sheet, wear, Base, Catalog, Choice, GearRules, Preview, Slot};
use controls::Row;
use input::{GamepadButton, PlayerId};
use winit::keyboard::KeyCode;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Main,
    Name(Option<ProfileId>),
    /// Something is wrong with the saved players, said before a game with codes edits them.
    Trouble,
    Confirm(Row),
    Notice,
    Saving,
}

/// Host policy for identity changes. Pause masks out CPU and unused seats.
#[derive(Clone, Copy)]
pub enum Entry {
    /// All local profile operations.
    Title,
    /// Only appearance changes for these human seats.
    Pause([bool; 2]),
    /// Whoever among these human seats has no code or color yet, before a match starts.
    FirstPlay([bool; 2]),
}

/// Result for the game to consume before its next simulation tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// No session was open. Continue normal input dispatch.
    Inactive,
    /// Keep the game frozen.
    Editing,
    /// Refresh the active actors and HUD without recreating them.
    Applied,
    /// Restore focus to the previous menu.
    Cancelled,
}

/// Shared title and pause editor. Own one per game instance.
pub struct PlayersMenu {
    roster: Roster,
    catalog: Catalog,
    draft: Option<Players>,
    entry: Entry,
    local: [bool; 2],
    /// Letters already spoken for by guests, as of this frame.
    guest_codes: Vec<crate::players::PlayerCode>,
    seat: Seat,
    screen: Screen,
    focus: usize,
    armed: bool,
    gamepad_hint: bool,
    pose: usize,
    seconds: f32,
    frame_offset: i32,
    motion: bool,
    name: String,
    character: usize,
    error: Option<EditError>,
    status: SaveStatus,
    /// Players have codes and colors, and make them before they play.
    has_codes: bool,
    creator: creator::Creator,
}

impl PlayersMenu {
    /// Construct after the game has validated its wardrobe assets.
    pub fn new(mut roster: Roster, catalog: Catalog) -> Self {
        let status = roster.poll();
        Self {
            roster,
            catalog,
            draft: None,
            entry: Entry::Title,
            local: [true; 2],
            guest_codes: Vec::new(),
            seat: Seat::One,
            screen: Screen::Main,
            focus: 0,
            armed: false,
            gamepad_hint: false,
            pose: 0,
            seconds: 0.,
            frame_offset: 0,
            // Winit has no portable motion preference. Start still and retain explicit opt-in.
            motion: cfg!(target_arch = "wasm32"),
            name: String::new(),
            character: 0,
            error: None,
            status,
            has_codes: false,
            creator: creator::Creator::default(),
        }
    }

    /// Committed local identities. Use [Self::hud_label] for a game HUD so
    /// nicknames stay on the host when the picture is shared.
    pub fn players(&self) -> &Players {
        self.roster.players()
    }
    /// Resolve the committed look for a human seat. Pass None for CPU or remote actors.
    pub fn look(&self, seat: Option<Seat>) -> &Outfit {
        seat.map_or(&self.catalog.default, |seat| {
            self.catalog.look(self.players(), seat)
        })
    }
    /// Whether the caller must route the frame exclusively to the modal.
    pub fn is_open(&self) -> bool {
        self.draft.is_some()
    }

    /// A room guest still owns their seat between input packets. Use this mask for
    /// both the equipped actors and the Players editor. It never holds a button down.
    pub fn local_seats(ctx: &GameContext, entry: Entry) -> [bool; 2] {
        let allowed = match entry {
            Entry::Title => [true; 2],
            Entry::Pause(seats) | Entry::FirstPlay(seats) => seats,
        };
        [0, 1].map(|index| {
            let player = PlayerId(index as u8);
            allowed[index]
                && !ctx.input.remote_players().seat_connected(player)
                && ctx.input.remote_players().player(player).is_none()
        })
    }

    /// Call only on local title confirmation or the pause menu's Players request.
    pub fn open(&mut self, ctx: &mut GameContext, entry: Entry) -> bool {
        if self.is_open() {
            return false;
        }
        self.local = Self::local_seats(ctx, entry);
        if !self.local.contains(&true) {
            return false;
        }
        self.entry = entry;
        self.gamepad_hint = MenuInput::gamepad_hint(ctx.input, false);
        self.seat = if self.local[0] { Seat::One } else { Seat::Two };
        self.draft = Some(self.players().clone());
        self.status = self.roster.poll();
        self.seconds = 0.;
        self.frame_offset = 0;
        self.pose = 0;
        ctx.player_access.clear_input();
        if ctx.player_access.reduced_motion()
            || ctx.settings.effective().screen_shake != crate::user_settings::ScreenShakeLevel::Full
        {
            self.motion = false;
        }
        self.show(Screen::Main);
        if self.has_codes && !matches!(entry, Entry::FirstPlay(_)) {
            if matches!(entry, Entry::Title) && self.has_trouble() {
                self.show(Screen::Trouble);
            } else {
                self.begin_creating(ctx, self.seat);
            }
        }
        ctx.request_modal_input_capture();
        true
    }

    fn show(&mut self, screen: Screen) {
        self.screen = screen;
        self.focus = 0;
        self.armed = false;
        self.error = None;
    }

    fn finish(&mut self, ctx: &mut GameContext, outcome: Outcome) -> Outcome {
        self.draft = None;
        self.creator = creator::Creator::default();
        self.name.clear();
        ctx.player_access.close();
        outcome
    }

    /// Close the player editor and discard any unapplied draft (used when the
    /// editor stops a play session).
    pub fn close(&mut self, ctx: &mut GameContext) {
        if self.is_open() {
            self.finish(ctx, Outcome::Cancelled);
        }
    }

    fn saved(&mut self, ctx: &mut GameContext) -> Outcome {
        if self.status == SaveStatus::Saving {
            self.show(Screen::Saving);
            return Outcome::Editing;
        }
        // Children should not have to read that all is well.
        if self.status == SaveStatus::Ready || (self.has_codes && self.status == SaveStatus::Saved) {
            return self.finish(ctx, Outcome::Applied);
        }
        // Keep the result visible until acknowledged, including fast browser writes.
        self.draft = Some(self.players().clone());
        self.show(Screen::Notice);
        Outcome::Editing
    }

    /// Consume this frame. Call even when gameplay time is frozen.
    pub fn update(&mut self, ctx: &mut GameContext) -> Outcome {
        if !self.is_open() {
            return Outcome::Inactive;
        }
        self.gamepad_hint = MenuInput::gamepad_hint(ctx.input, self.gamepad_hint);
        let previous = self.screen;
        let outcome = self.update_open(ctx);
        // Cover is applied after this update, before the next frame reads fresh contacts.
        if self.is_creating() {
            ctx.cover_screen();
        }
        if self.screen != previous {
            // Drop commands for the old controls before presenting their replacements.
            ctx.player_access.clear_input();
        }
        outcome
    }

    fn update_open(&mut self, ctx: &mut GameContext) -> Outcome {
        ctx.request_modal_input_capture();
        ctx.set_idle_throttle_ok(false);
        if self.screen == Screen::Saving {
            self.status = self.roster.poll();
            if self.status == SaveStatus::Saving {
                return Outcome::Editing;
            }
            if self.local != Self::local_seats(ctx, self.entry) {
                return self.leave_notice(ctx);
            }
            return self.saved(ctx);
        }
        if self.screen == Screen::Notice && self.local != Self::local_seats(ctx, self.entry) {
            return self.leave_notice(ctx);
        }
        if self.local != Self::local_seats(ctx, self.entry) {
            return self.finish(ctx, Outcome::Cancelled);
        }
        if self.motion {
            self.seconds += ctx.delta_time;
        }
        let input = ctx.input;
        if !self.armed {
            self.armed = !input.is_key_pressed(KeyCode::Enter)
                && !input.is_key_pressed(KeyCode::NumpadEnter)
                && !input.is_key_pressed(KeyCode::Space)
                && !ctx.ui.mouse_just_pressed()
                && !input.gamepads().iter().any(|(_, pad)| {
                    pad.is_button_pressed(GamepadButton::A)
                        || pad.is_button_pressed(GamepadButton::Start)
                });
        }
        let command = ctx.player_access.command();
        if self.is_creating() {
            return self.update_creator(ctx, command);
        }
        let rows = self.rows();
        // Hit-test the list that was drawn, before navigation can scroll it.
        let clicked = ctx
            .at_menu_scale(|ctx| self.pointer(ctx, &rows))
            .filter(|_| self.armed);
        self.handle_input(ctx, &rows, clicked, command)
    }

    fn handle_input(
        &mut self,
        ctx: &mut GameContext,
        rows: &[Row],
        clicked: Option<render::Hit>,
        command: Option<access::Command>,
    ) -> Outcome {
        let input = ctx.input;
        let nav = MenuInput::read_local(input);
        let naming = matches!(self.screen, Screen::Name(_));
        let mut activate = false;
        let mut change = 0;
        let mut back = nav.back || (self.armed && MenuInput::read_local_start_pressed(input));
        if naming {
            let typed = ctx.player_access.take_text();
            if !typed.is_empty() {
                self.focus = 0;
                self.append(&typed);
            }
            if input.is_key_just_pressed(KeyCode::Backspace) {
                self.name.pop();
                self.error = None;
            }
            if self.armed
                && clicked.is_none()
                && self.focus == 0
                && (input.is_key_just_pressed(KeyCode::Enter)
                    || input.is_key_just_pressed(KeyCode::NumpadEnter))
            {
                return self.activate(ctx, Row::Done, 1);
            }
        }
        let mut movement = MenuInput::read_local_tab_delta(input);
        if !naming
            || ![
                KeyCode::KeyW,
                KeyCode::KeyS,
                KeyCode::KeyA,
                KeyCode::KeyD,
                KeyCode::Space,
            ]
            .iter()
            .any(|key| input.is_key_just_pressed(*key))
        {
            if nav.up {
                movement = -1;
            } else if nav.down {
                movement = 1;
            }
            // Vertical navigation wins on co-edge frames so moving focus never steps the new row.
            if movement == 0 {
                change = MenuInput::read_local_horizontal(input);
            }
            activate = self.armed && nav.confirm;
        }
        self.focus = cycle(self.focus, movement, rows.len());
        if let Some(command) = command {
            // Restoring a tab or an accessibility cursor moves focus without a keypress.
            if !matches!(command, access::Command::Focus(_)) {
                self.gamepad_hint = false;
            }
            match command {
                access::Command::Press(index) if index < rows.len() => {
                    self.focus = index;
                    activate = true;
                }
                access::Command::Focus(index) if index < rows.len() => self.focus = index,
                access::Command::Back => back = true,
                access::Command::Navigate(step) => self.focus = cycle(self.focus, step, rows.len()),
                access::Command::Adjust(step) => change = step,
                access::Command::Done if naming && clicked.is_none() => {
                    return self.activate(ctx, Row::Done, 1);
                }
                access::Command::Replace(text) if naming => {
                    let old = std::mem::take(&mut self.name);
                    self.append(&text);
                    if self.error.is_some() {
                        self.name = old;
                    }
                }
                _ => {}
            }
        }
        if back {
            return self.activate(ctx, Row::Cancel, 1);
        }
        // A pending focus change must never turn a click on Cancel into Confirm.
        match clicked {
            Some(render::Hit::Page(index)) => {
                self.focus = index;
                return Outcome::Editing;
            }
            Some(render::Hit::Row(index)) => {
                self.focus = index;
                return self.activate(ctx, rows[index], 1);
            }
            None => {}
        }
        if let Some(&row) = rows.get(self.focus) {
            if activate || (change != 0 && row.cycles()) {
                return self.activate(ctx, row, if change < 0 { -1 } else { 1 });
            }
        }
        Outcome::Editing
    }

    fn append(&mut self, text: &str) {
        if text.chars().all(|letter| NAME_CHARACTERS.contains(letter))
            && self.name.chars().count() + text.chars().count() <= NAME_LIMIT
        {
            self.name.push_str(text);
            self.error = None;
        } else {
            self.error = Some(EditError::Name);
        }
    }

    fn activate(&mut self, ctx: &mut GameContext, row: Row, step: i8) -> Outcome {
        self.error = None;
        let Some(draft) = self.draft.as_mut() else {
            return Outcome::Cancelled;
        };
        let profile = draft.selected(self.seat);
        let selected = profile.map(|player| player.id());
        let result = match row {
            Row::Seat => {
                self.seat = if self.seat == Seat::One {
                    Seat::Two
                } else {
                    Seat::One
                };
                Ok(())
            }
            Row::Profile => {
                let options: Vec<_> = std::iter::once(None)
                    .chain(draft.profiles().iter().map(|profile| Some(profile.id())))
                    .collect();
                let current = options.iter().position(|id| *id == selected).unwrap_or(0);
                draft.select_with_guest_base(
                    self.seat,
                    options[cycle(current, step, options.len())],
                    self.catalog.starting_look(self.seat),
                )
            }
            Row::New | Row::Rename => {
                if row == Row::New && draft.profiles().len() >= crate::players::PROFILE_LIMIT {
                    return self.refuse(EditError::Full);
                }
                self.name = if row == Row::New {
                    String::new()
                } else {
                    profile.map_or(String::new(), |player| player.name().to_owned())
                };
                self.character = 0;
                self.show(Screen::Name(if row == Row::New { None } else { selected }));
                Ok(())
            }
            Row::Name => Ok(()),
            Row::Letter => {
                self.character = cycle(self.character, step, NAME_CHARACTERS.chars().count());
                Ok(())
            }
            Row::Insert => {
                if let Some(letter) = NAME_CHARACTERS.chars().nth(self.character) {
                    self.append(&letter.to_string());
                }
                Ok(())
            }
            Row::Erase => {
                self.name.pop();
                Ok(())
            }
            Row::Done => {
                let edit = match self.screen {
                    Screen::Name(Some(id)) => draft.rename(id, &self.name),
                    Screen::Name(None) => draft
                        .create(&self.name, self.catalog.look(draft, self.seat).clone())
                        .and_then(|id| draft.select(self.seat, Some(id))),
                    _ => return Outcome::Editing,
                };
                if edit.is_ok() {
                    self.show(Screen::Main);
                }
                edit
            }
            Row::Base | Row::Gear(_) => {
                let current = self.catalog.look(draft, self.seat);
                let base = self.catalog.base_index(current);
                let next = if let Row::Gear(index) = row {
                    let place = self.catalog.places().nth(index).and_then(|(place, _)| place);
                    let gear: Vec<_> = self.catalog.gear(base, place).map(|gear| gear.id).collect();
                    let worn = gear.iter().position(|id| Some(*id) == current.piece_in(place));
                    let position = cycle(worn.map_or(0, |index| index + 1), step, gear.len() + 1);
                    let piece = position.checked_sub(1).map(|index| gear[index]);
                    self.catalog.with_piece(current, place, piece)
                } else {
                    self.catalog.with_base(current, cycle(base, step, self.catalog.bases.len()))
                };
                if next == *current {
                    return Outcome::Editing;
                }
                draft.equip(self.seat, next)
            }
            Row::Motion => {
                self.motion = !self.motion;
                Ok(())
            }
            Row::Pose => {
                self.pose = cycle(self.pose, step, self.catalog.poses.len());
                self.seconds = 0.;
                self.frame_offset = 0;
                Ok(())
            }
            Row::Step => {
                self.motion = false;
                self.frame_offset = self.frame_offset.wrapping_add(i32::from(step));
                Ok(())
            }
            Row::Remove | Row::Reload | Row::Recover => {
                self.show(Screen::Confirm(row));
                Ok(())
            }
            Row::Confirm => {
                match self.screen {
                    Screen::Confirm(Row::Remove) => {
                        if let Some(id) = selected {
                            if let Err(error) = draft.remove_confirmed(id) {
                                return self.refuse(error);
                            }
                            if self.has_codes {
                                self.ask(self.seat);
                                return Outcome::Editing;
                            }
                        }
                    }
                    Screen::Confirm(Row::Reload) => {
                        self.status = self.roster.reload_confirmed();
                        self.draft = Some(self.players().clone());
                        if self.status == SaveStatus::Ready {
                            return self.finish(ctx, Outcome::Applied);
                        }
                        if self.has_codes {
                            return self.saved(ctx);
                        }
                    }
                    Screen::Confirm(Row::Recover) => {
                        self.status = self.roster.recover_confirmed();
                        return self.saved(ctx);
                    }
                    _ => {}
                }
                self.show(Screen::Main);
                if self.has_codes {
                    self.begin_creating(ctx, self.seat);
                }
                Ok(())
            }
            Row::Retry => {
                self.status = self.roster.retry();
                return self.saved(ctx);
            }
            Row::Apply => match self.roster.apply(draft) {
                Ok(status) => {
                    self.status = status;
                    if status == SaveStatus::Ready {
                        return self.finish(ctx, Outcome::Applied);
                    }
                    return self.saved(ctx);
                }
                Err(error) => Err(error),
            },
            Row::Continue if self.screen == Screen::Trouble => {
                self.show(Screen::Main);
                self.begin_creating(ctx, self.seat);
                return Outcome::Editing;
            }
            Row::Continue => return self.finish(ctx, Outcome::Applied),
            Row::Cancel if self.screen == Screen::Notice => return self.leave_notice(ctx),
            Row::Cancel => {
                if matches!(self.screen, Screen::Main | Screen::Trouble) {
                    return self.finish(ctx, Outcome::Cancelled);
                }
                // A question about the save goes back to what offered it: the creator may not have begun.
                self.show(match self.screen {
                    Screen::Confirm(Row::Reload | Row::Recover) if self.has_codes => {
                        if self.has_begun_creating() { Screen::Notice } else { Screen::Trouble }
                    }
                    _ => Screen::Main,
                });
                Ok(())
            }
        };
        if let Err(error) = result {
            return self.refuse(error);
        }
        self.focus = self.focus.min(self.rows().len().saturating_sub(1));
        Outcome::Editing
    }

    fn refuse(&mut self, error: EditError) -> Outcome {
        self.error = Some(error);
        Outcome::Editing
    }
}

fn cycle(index: usize, step: i8, count: usize) -> usize {
    (index as isize + step as isize).rem_euclid(count as isize) as usize
}
