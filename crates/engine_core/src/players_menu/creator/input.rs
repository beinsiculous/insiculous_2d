//! Turning a frame's taps, keys and assistive commands into choices.
use super::{player, Control, Step, HOP_SECONDS};
use crate::{
    contexts::GameContext,
    menu_input::MenuInput,
    players::{EditError, PlayerCode, PlayerColor, Profile, SaveStatus, Seat},
    players_menu::{access::Command, controls::Row, cycle, Entry, Outcome, PlayersMenu, Screen},
};
use glam::{vec2, Vec2};
use winit::keyboard::KeyCode;

/// Keys that move or confirm in a menu and are letters while somebody types.
const TYPING_KEYS: [KeyCode; 5] = [KeyCode::KeyW, KeyCode::KeyS, KeyCode::KeyA, KeyCode::KeyD, KeyCode::Space];

impl PlayersMenu {
    /// Whether the creator is on screen, and not the list of a game without codes or a question
    /// about a save.
    pub(in crate::players_menu) fn is_creating(&self) -> bool {
        self.has_codes && self.is_open() && self.screen == Screen::Main
    }

    /// The screens have just opened. Leaving them saves nothing unless somebody changes this.
    pub(in crate::players_menu) fn begin_creating(&mut self, ctx: &mut GameContext, seat: Seat) {
        // A title tap can open the creator one frame before its first update.
        ctx.cover_screen();
        self.creator.is_pointing = ctx.touch.is_shown() && !self.gamepad_hint;
        self.creator.opened_as = self.draft.clone();
        self.guest_codes = ctx.identities.guest_codes();
        self.ask(seat);
    }

    pub(in crate::players_menu) fn has_begun_creating(&self) -> bool {
        self.creator.opened_as.is_some()
    }

    pub(in crate::players_menu) fn set_in_view(&mut self, top: f32, bottom: f32) {
        self.creator.in_view = (top.clamp(0., 1.), bottom.clamp(0., 1.));
    }

    pub(super) fn go_to(&mut self, step: Step) {
        self.creator.step = step;
        // A finger opens the keyboard by touching the box itself, which a phone insists on.
        self.creator.focus = match step {
            Step::Letters if self.spells_with_buttons() => Control::Letter('A'),
            Step::Letters if !self.creator.is_pointing => Control::Field,
            _ => Control::Next,
        };
    }

    pub(in crate::players_menu) fn update_creator(&mut self, ctx: &mut GameContext, command: Option<Command>) -> Outcome {
        self.guest_codes = ctx.identities.guest_codes();
        self.creator.hop = (self.creator.hop - ctx.delta_time).max(0.);
        let input = ctx.input;
        let is_typing = self.creator.step == Step::Letters;
        let clicked = (self.armed && ctx.ui.mouse_just_pressed()).then(|| self.creator_hit(ctx)).flatten();
        // A click puts the cursor in the box. Enter in it moves on.
        let mut pressed = clicked.filter(|control| *control != Control::Field);
        let mut is_leaving = false;

        if is_typing {
            let typed = ctx.player_access.take_text();
            if !typed.is_empty() {
                let text = format!("{}{typed}", self.creator.letters);
                self.type_letters(&text);
            }
            if input.is_key_just_pressed(KeyCode::Backspace) {
                self.erase_letter();
            }
        }
        let nav = MenuInput::read_local(input);
        is_leaving |= nav.back;
        if self.armed && MenuInput::read_local_start_pressed(input) {
            pressed = pressed.or(Some(Control::Next));
        }
        let mut along = MenuInput::read_local_tab_delta(input);
        let mut toward = Vec2::ZERO;
        if !is_typing || !TYPING_KEYS.iter().any(|key| input.is_key_just_pressed(*key)) {
            toward = vec2(f32::from(MenuInput::read_local_horizontal(input)), f32::from(i8::from(nav.down) - i8::from(nav.up)));
            if self.armed && nav.confirm {
                // Enter on what is already chosen goes on, so pressing it again and again gets there.
                pressed = pressed.or(Some(match self.creator.focus {
                    Control::Choice(choice) if self.is_chosen(choice) => Control::Next,
                    focus => focus,
                }));
            }
        }
        let all = self.controls();
        let layout = self.creator_layout(ctx, &all);
        // A phone's keyboard can leave room for the letters and the big button only.
        let controls = layout.shown(&all);
        if !controls.contains(&self.creator.focus) {
            self.creator.focus = Control::Next;
        }
        match command {
            Some(Command::Press(index)) => pressed = pressed.or(controls.get(index).copied()),
            Some(Command::Focus(index)) => {
                if let Some(&control) = controls.get(index) {
                    self.creator.focus = control;
                }
            }
            Some(Command::Back) => is_leaving = true,
            Some(Command::Navigate(step)) => along = step,
            Some(Command::Move(across, down)) => toward = vec2(f32::from(across), f32::from(down)),
            Some(Command::Replace(text)) if is_typing => self.type_letters(&text),
            Some(Command::Done) if is_typing => pressed = pressed.or(Some(Control::Next)),
            Some(Command::InView(top, bottom)) => self.set_in_view(top, bottom),
            _ => {}
        }

        if along != 0 || toward != Vec2::ZERO {
            self.creator.is_pointing = false;
        }
        if let Some(control) = clicked {
            self.creator.is_pointing = true;
            self.creator.focus = control;
        }
        if along != 0 {
            let position = controls.iter().position(|control| *control == self.creator.focus).unwrap_or(0);
            self.creator.focus = controls[cycle(position, along, controls.len())];
        } else if toward != Vec2::ZERO {
            // Down before across, when a stick gives both.
            let direction = if toward.y == 0. { toward } else { vec2(0., toward.y) };
            if let Some(next) = layout.neighbor(self.creator.focus, direction) {
                self.creator.focus = next;
            }
        }
        let outcome = if is_leaving {
            self.press(ctx, if all.contains(&Control::Back) { Control::Back } else { Control::Close })
        } else if let Some(control) = pressed {
            self.press(ctx, control)
        } else {
            Outcome::Editing
        };
        // A change of device or a choice can take the focused control away.
        if self.is_creating() && !self.controls().contains(&self.creator.focus) {
            self.creator.focus = Control::Next;
        }
        outcome
    }

    fn press(&mut self, ctx: &mut GameContext, control: Control) -> Outcome {
        self.error = None;
        self.creator.focus = control;
        match control {
            Control::Field | Control::Next => return self.next(ctx),
            Control::Letter(letter) => {
                let text = format!("{}{letter}", self.creator.letters);
                self.type_letters(&text);
            }
            Control::Erase => self.erase_letter(),
            Control::Choice(choice) => {
                if !self.is_chosen(choice) {
                    self.choose(choice);
                }
            }
            Control::Delete => self.show(Screen::Confirm(Row::Remove)),
            Control::Back => {
                let steps = self.steps();
                let position = steps.iter().position(|step| *step == self.creator.step).unwrap_or(0);
                self.go_to(steps[position.saturating_sub(1)]);
            }
            Control::Tab(step) => {
                self.go_to(step);
                self.creator.focus = control;
            }
            Control::Seat(seat) => {
                if seat != self.seat {
                    self.drop_what_nobody_chose();
                    self.ask(seat);
                    self.creator.focus = control;
                }
            }
            Control::Close => return self.leave(ctx),
        }
        Outcome::Editing
    }

    /// The big button.
    fn next(&mut self, ctx: &mut GameContext) -> Outcome {
        let steps = self.steps();
        let position = steps.iter().position(|step| *step == self.creator.step).unwrap_or(0);
        if let Some(&step) = steps.get(position + 1) {
            self.go_to(step);
            return Outcome::Editing;
        }
        if let Some(seat) = self.seat_sharing_code() {
            return self.refuse_shared_code(seat);
        }
        if matches!(self.entry, Entry::FirstPlay(_)) {
            if let Some(next) = self.draft.as_ref().and_then(|draft| player::unready_seat(draft, self.local, &self.guest_codes)) {
                self.ask(next);
                return Outcome::Editing;
            }
        }
        self.activate(ctx, Row::Apply, 1)
    }

    /// The way out. Before a match it starts nothing and keeps nothing. From Profile it keeps what
    /// was changed, since every change was somebody's choice.
    fn leave(&mut self, ctx: &mut GameContext) -> Outcome {
        self.drop_what_nobody_chose();
        if matches!(self.entry, Entry::FirstPlay(_)) || self.draft == self.creator.opened_as {
            return self.finish(ctx, Outcome::Cancelled);
        }
        if let Some(seat) = self.seat_sharing_code() {
            return self.refuse_shared_code(seat);
        }
        self.activate(ctx, Row::Apply, 1)
    }

    /// Who has to change their letters, starting with the player on screen.
    fn seat_sharing_code(&self) -> Option<Seat> {
        [self.seat, Seat::One, Seat::Two]
            .into_iter()
            .find(|&seat| player::shares_code(self.draft.as_ref(), self.local, &self.guest_codes, seat))
    }

    fn refuse_shared_code(&mut self, seat: Seat) -> Outcome {
        if seat != self.seat {
            self.ask(seat);
        }
        self.go_to(Step::Letters);
        self.refuse(EditError::SharedCode)
    }

    fn choose(&mut self, choice: usize) {
        let place = match self.creator.step {
            Step::Gear(index) => self.catalog.places().nth(index).and_then(|(place, _)| place),
            _ => None,
        };
        let gear = choice.checked_sub(1).and_then(|index| self.gear_here().get(index).copied());
        let earlier = choice.checked_sub(self.catalog.bases.len()).and_then(|index| self.earlier_looks().into_iter().nth(index));
        let person = self.people().get(choice).copied();
        let seat = self.seat;
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        let look = self.catalog.look(draft, seat);
        let result = match self.creator.step {
            Step::Letters => return,
            Step::Who => {
                if let Some(person) = person {
                    self.pick_person(person);
                }
                self.hop();
                return;
            }
            Step::Color => match (draft.selected(seat).map(Profile::id), PlayerColor::ALL.get(choice)) {
                (Some(id), Some(&color)) => draft.set_color(id, color),
                _ => Err(EditError::Missing),
            },
            Step::Look => {
                let next = match earlier {
                    Some((_, outfit)) => outfit,
                    None => self.catalog.with_base(look, choice),
                };
                draft.equip(seat, next)
            }
            Step::Gear(_) => {
                let next = self.catalog.with_piece(look, place, gear.map(|gear| gear.id));
                draft.equip(seat, next)
            }
        };
        self.error = result.err();
        self.hop();
    }

    fn hop(&mut self) {
        if self.motion {
            self.creator.hop = HOP_SECONDS;
        }
    }

    fn erase_letter(&mut self) {
        let mut text = self.creator.letters.clone();
        text.pop();
        self.type_letters(&text);
    }

    /// Take what the box holds now. With nothing in it the player goes by the code they were given.
    pub(in crate::players_menu) fn type_letters(&mut self, text: &str) {
        let typed: String = text.split_whitespace().collect();
        let code = match (typed.is_empty(), PlayerCode::parse(&typed)) {
            (true, _) => self.creator.given_code.clone(),
            (false, Some(code)) => Some(code),
            (false, None) => {
                self.error = Some(EditError::Code);
                return;
            }
        };
        let (Some(code), Some(draft)) = (code, self.draft.as_mut()) else {
            return;
        };
        let Some(id) = draft.selected(self.seat).map(Profile::id) else {
            return;
        };
        self.creator.letters = if typed.is_empty() { String::new() } else { code.as_str().to_owned() };
        self.error = draft.set_code(id, code).err();
        self.hop();
    }

    /// Whether the save needs a word before anything is edited over it.
    pub(in crate::players_menu) fn has_trouble(&self) -> bool {
        !matches!(self.status, SaveStatus::Ready | SaveStatus::Saved | SaveStatus::Saving)
    }
}
