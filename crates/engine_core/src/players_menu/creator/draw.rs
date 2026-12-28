//! The creator on screen, in pictures: what it says in words is for whoever reads it aloud.
use std::f32::consts::PI;

use glam::{vec2, Vec2};
use ui::{Color, Rect, UIContext, UiLayer};

use super::{layout::Layout, player, Control, Step, HOP_SECONDS};
use crate::{
    contexts::GameContext,
    players::{Outfit, PlayerColor, Profile, Seat},
    players_menu::{access::View, names::Label, render::label, PlayersMenu, Preview},
};

const BACKGROUND: Color = Color::new(0.067, 0.059, 0.106, 1.);
const CARD: Color = Color::new(0.165, 0.145, 0.251, 1.);
const CHOSEN: Color = Color::new(0.29, 0.255, 0.44, 1.);
const INK: Color = Color::new(1., 0.968, 0.887, 1.);
const GOLD: Color = Color::new(1., 0.792, 0.396, 1.);
const GO: Color = Color::new(0.239, 0.98, 0.494, 1.);
const DARK: Color = Color::new(0.043, 0.09, 0.06, 1.);
const CORNER: f32 = 14.;
const HOP_HEIGHT: f32 = 14.;

/// The game's own drawing of a character in an outfit.
type DrawPreview<'a> = &'a mut dyn FnMut(&mut UIContext, Preview<'_>);

impl PlayersMenu {
    pub(super) fn creator_layout(&self, ctx: &mut GameContext, controls: &[Control]) -> Layout {
        ctx.at_menu_scale(|ctx| self.lay_out(ctx, controls))
    }

    fn lay_out(&self, ctx: &GameContext, controls: &[Control]) -> Layout {
        let screen = ctx.screen_bounds();
        let (top, bottom) = self.creator.in_view;
        let in_view = Rect::new(screen.x, screen.y + screen.height * top, screen.width, screen.height * (bottom - top).max(0.1));
        Layout::new(in_view, self.creator.step, controls)
    }

    /// What a click this frame landed on.
    pub(super) fn creator_hit(&self, ctx: &mut GameContext) -> Option<Control> {
        ctx.at_menu_scale(|ctx| {
            let position = ctx.ui.mouse_pos();
            if ctx.ui.is_blocked_above(UiLayer::Modal, position) {
                return None;
            }
            self.lay_out(ctx, &self.controls()).hit(position)
        })
    }

    /// Draw the whole screen, at menu scale.
    pub(in crate::players_menu) fn draw_creator(&self, ctx: &mut GameContext, draw_preview: DrawPreview<'_>) {
        let Some(draft) = &self.draft else {
            return;
        };
        let all = self.controls();
        let layout = self.lay_out(ctx, &all);
        let controls = layout.shown(&all);
        let screen = ctx.screen_bounds();
        let look = self.catalog.look(draft, self.seat);
        let color = draft.selected(self.seat).and_then(Profile::color).unwrap_or(PlayerColor::Green).color();
        let heading = self.question(ctx.strings);
        let explanation = self.explanation(ctx.strings);
        let lacks_art = self.catalog.missing && matches!(self.creator.step, Step::Look | Step::Gear(_));
        let trouble = (self.error.is_some() || lacks_art).then(|| self.message(ctx.strings, false));
        let is_touched = ctx.touch.is_shown();

        let ui = &mut *ctx.ui;
        ui.begin_overlay_in(UiLayer::Modal, screen);
        ui.push_clip_rect(screen);
        ui.rect(screen, BACKGROUND);
        self.draw_character(ui, &layout, look, color, draw_preview);
        label(ui, trouble.as_deref().unwrap_or(&heading), layout.heading, if trouble.is_some() { GOLD } else { INK }, 20., Label::Ordinary);
        if let Some(explanation) = explanation.filter(|_| layout.explanation.height > 0.) {
            label(ui, explanation, layout.explanation, INK, 16., Label::Ordinary);
        }
        for &(control, bounds) in &layout.places {
            let is_chosen = self.is_shown_chosen(control);
            match control {
                Control::Next => self.draw_next(ui, bounds, self.next_name(ctx.strings)),
                Control::Back => {
                    ui.rect_rounded(bounds, CARD, CORNER);
                    chevron(ui, bounds.center(), -1., 9., INK);
                }
                Control::Close => {
                    ui.rect_rounded(bounds, CARD, CORNER);
                    cross(ui, bounds.center(), 8., INK);
                }
                Control::Field => {
                    let hint = if is_touched { ctx.strings.tr_or("players.tapHere", "Tap here") } else { ctx.strings.tr_or("players.typeHere", "Type here") };
                    self.draw_field(ui, bounds, hint);
                }
                Control::Tab(step) => {
                    card(ui, bounds, is_chosen);
                    self.draw_tab(ui, bounds, step, look, color, draw_preview);
                }
                Control::Seat(seat) => self.draw_seat(ui, bounds, seat, is_chosen),
                Control::Choice(choice) if self.creator.step == Step::Color => {
                    draw_color(ui, bounds, choice, &self.choice_name(choice, ctx.strings), is_chosen);
                }
                Control::Choice(choice) => self.draw_choice(ui, bounds, choice, is_chosen, look, draw_preview),
                Control::Letter(_) | Control::Erase | Control::Delete => {
                    card(ui, bounds, false);
                    label(ui, &self.control_name(control, ctx.strings), bounds, INK, 20., Label::Ordinary);
                }
            }
            if control == self.creator.focus && !self.creator.is_pointing {
                ui.rect_border(bounds.expand(4.), Color::WHITE, 3., CORNER + 3.);
            }
        }
        ui.pop_clip_rect();
        ui.end_overlay();

        let steps = self.steps();
        let position = steps.iter().position(|step| *step == self.creator.step).map_or(1, |index| index + 1);
        let view = View {
            labels: controls.iter().map(|control| self.control_name(*control, ctx.strings)).collect(),
            pressed: controls.iter().map(|control| is_toggle(*control).then(|| self.is_shown_chosen(*control))).collect(),
            focus: controls.iter().position(|control| *control == self.creator.focus).unwrap_or(0),
            message: trouble.unwrap_or_else(|| {
                let explanation = explanation.map_or(String::new(), |words| format!("{words}.  "));
                format!("{heading}  {explanation}{position}/{}", steps.len())
            }),
            heading,
            name: (self.creator.step == Step::Letters).then(|| self.creator.letters.clone()),
            field: layout.of(Control::Field).map(|bounds| ctx.share_of_screen(bounds)),
            letters: crate::players::CODE_LIMIT,
            is_grid: true,
            has_pictures: true,
        };
        ctx.player_access.present(view);
    }

    fn is_shown_chosen(&self, control: Control) -> bool {
        match control {
            Control::Choice(choice) => self.is_chosen(choice),
            Control::Tab(step) => step == self.creator.step,
            Control::Seat(seat) => seat == self.seat,
            _ => false,
        }
    }

    fn preview(&self, look: &Outfit, bounds: Rect, is_moving: bool, ui: &mut UIContext, draw_preview: DrawPreview<'_>) {
        ui.push_clip_rect(bounds);
        draw_preview(
            ui,
            Preview {
                seat: self.seat,
                look,
                pose: self.catalog.poses[0],
                seconds: if is_moving { self.seconds } else { 0. },
                frame_offset: 0,
                bounds,
            },
        );
        ui.pop_clip_rect();
    }

    fn draw_character(&self, ui: &mut UIContext, layout: &Layout, look: &Outfit, color: Color, draw_preview: DrawPreview<'_>) {
        let area = layout.character;
        if area.height < 24. {
            return;
        }
        let radius = area.width.min(area.height) / 2.;
        for (share, alpha) in [(1., 0.10), (0.8, 0.12), (0.6, 0.14)] {
            ui.circle(area.center(), radius * share, color.with_alpha(alpha));
        }
        let height = (PI * self.creator.hop / HOP_SECONDS).sin() * HOP_HEIGHT;
        // Room to rise into, so a hop is not cut off at the head.
        let stand = Rect::new(area.x, area.y + HOP_HEIGHT - height, area.width, area.height - HOP_HEIGHT);
        self.preview(look, stand, true, ui, draw_preview);
        if layout.tag.width > 0. {
            tag(ui, layout.tag, &self.seat_label(), color);
        }
    }

    fn draw_seat(&self, ui: &mut UIContext, bounds: Rect, seat: Seat, is_chosen: bool) {
        let profile = self.draft.as_ref().and_then(|draft| draft.selected(seat));
        let color = profile.and_then(Profile::color).unwrap_or(PlayerColor::Green).color();
        let code = player::seat_code(self.draft.as_ref(), seat);
        if is_chosen {
            tag(ui, bounds, &code, color);
        } else {
            ui.rect_rounded(bounds, CARD, CORNER);
            label(ui, &code, bounds, color, 22., Label::Ordinary);
        }
    }

    fn draw_next(&self, ui: &mut UIContext, bounds: Rect, word: &str) {
        ui.rect_rounded(bounds, GO, CORNER);
        let size = (bounds.height * 0.44).clamp(20., 30.);
        let width = ui.measure_text_styled(word, size).x;
        let middle = bounds.center();
        let words = Rect::new(bounds.x, bounds.y, bounds.width - 30., bounds.height);
        label(ui, word, words, DARK, size, Label::Ordinary);
        chevron(ui, vec2(middle.x + width / 2. + 6., middle.y), 1., size * 0.34, DARK);
    }

    fn draw_field(&self, ui: &mut UIContext, bounds: Rect, hint: &str) {
        let is_typing = self.creator.focus == Control::Field;
        ui.rect_rounded(bounds, CARD, CORNER);
        ui.rect_border(bounds, GOLD, 3., CORNER);
        let letters = &self.creator.letters;
        let size = (bounds.height * 0.5).min(36.);
        match (letters.is_empty(), is_typing) {
            (true, false) => label(ui, hint, bounds, INK, size * 0.75, Label::Ordinary),
            (true, true) if !self.creator.is_pointing => label(ui, hint, bounds, INK, size * 0.75, Label::Ordinary),
            (_, true) => label(ui, &format!("{letters}_"), bounds, INK, size, Label::Ordinary),
            (false, false) => label(ui, letters, bounds, INK, size, Label::Ordinary),
        }
    }

    fn draw_tab(&self, ui: &mut UIContext, bounds: Rect, step: Step, look: &Outfit, color: Color, draw_preview: DrawPreview<'_>) {
        let middle = bounds.center();
        let picture = bounds.expand(-4.);
        match step {
            Step::Who => person(ui, middle, bounds.height * 0.3, INK),
            Step::Letters => label(ui, "ABC", bounds, INK, (bounds.width * 0.36).min(19.), Label::Ordinary),
            Step::Color => {
                ui.circle(middle, 13., INK);
                ui.circle(middle, 11., color);
            }
            Step::Look => self.preview(&Outfit::new(&look.base, None), picture, false, ui, draw_preview),
            Step::Gear(index) => {
                // Something is always shown worn here, or it would look like the tab before it.
                let place = self.catalog.places().nth(index).and_then(|(place, _)| place);
                let base = self.catalog.base_index(look);
                let first = self.catalog.gear(base, place).next().map(|gear| gear.id);
                let bare = Outfit::new(&look.base, None);
                let shown = self.catalog.with_piece(&bare, place, look.piece_in(place).or(first));
                self.preview(&shown, picture, false, ui, draw_preview);
            }
        }
    }

    fn draw_choice(&self, ui: &mut UIContext, bounds: Rect, choice: usize, is_chosen: bool, look: &Outfit, draw_preview: DrawPreview<'_>) {
        card(ui, bounds, is_chosen);
        let picture = bounds.expand(-5.);
        match self.creator.step {
            Step::Who => self.draw_person(ui, picture, choice, draw_preview),
            Step::Look => match choice.checked_sub(self.catalog.bases.len()) {
                None => self.preview(&self.catalog.with_base(look, choice), picture, false, ui, draw_preview),
                Some(index) => {
                    if let Some((_, outfit)) = self.earlier_looks().get(index) {
                        self.preview(outfit, picture, false, ui, draw_preview);
                    }
                }
            },
            Step::Gear(index) => {
                let place = self.catalog.places().nth(index).and_then(|(place, _)| place);
                let gear = self.gear_here();
                let piece = choice.checked_sub(1).and_then(|index| gear.get(index)).map(|gear| gear.id);
                self.preview(&self.catalog.with_piece(look, place, piece), picture, false, ui, draw_preview);
            }
            Step::Letters | Step::Color => {}
        }
    }

    /// A saved player over their letters, or a plus for somebody new.
    fn draw_person(&self, ui: &mut UIContext, bounds: Rect, choice: usize, draw_preview: DrawPreview<'_>) {
        let person = self.people().get(choice).copied().flatten();
        let players = self.creator.before_filling.as_ref();
        let Some(player) = person.and_then(|id| players?.profiles().iter().find(|player| player.id() == id)) else {
            let arm = (bounds.width.min(bounds.height) * 0.28).min(16.);
            for way in [vec2(arm, 0.), vec2(0., arm)] {
                ui.line(bounds.center() - way, bounds.center() + way, GO, 6.);
            }
            return;
        };
        let words = (bounds.height * 0.3).clamp(12., 24.);
        let picture = Rect::new(bounds.x, bounds.y, bounds.width, bounds.height - words);
        self.preview(self.catalog.find(player.outfit()).unwrap_or(&self.catalog.default), picture, false, ui, draw_preview);
        let name = self.saved_name(player.id());
        let color = player.color().map_or(INK, PlayerColor::color);
        label(ui, &name, Rect::new(bounds.x, picture.bottom(), bounds.width, words), color, words * 0.8, Label::Identity);
    }
}

/// A color with its name on it, for whoever cannot tell it from the next one by sight.
fn draw_color(ui: &mut UIContext, bounds: Rect, choice: usize, name: &str, is_chosen: bool) {
    let Some(color) = PlayerColor::ALL.get(choice) else {
        return;
    };
    ui.rect_rounded(bounds, color.color(), CORNER);
    let mut words = bounds.expand(-4.);
    if is_chosen {
        ui.rect_border(bounds, INK, 4., CORNER);
        // The check stands over the name, so both are read at a glance.
        let mark = words.height * 0.5;
        check(ui, vec2(words.center().x, words.y + mark * 0.6), DARK);
        words = Rect::new(words.x, words.y + mark, words.width, words.height - mark);
    }
    label(ui, name, words, DARK, (words.height * 0.7).clamp(11., 18.), Label::Ordinary);
}

fn is_toggle(control: Control) -> bool {
    matches!(control, Control::Choice(_) | Control::Tab(_) | Control::Seat(_))
}

fn card(ui: &mut UIContext, bounds: Rect, is_chosen: bool) {
    ui.rect_rounded(bounds, if is_chosen { CHOSEN } else { CARD }, CORNER);
    if is_chosen {
        ui.rect_border(bounds, GOLD, 4., CORNER);
    }
}

fn tag(ui: &mut UIContext, bounds: Rect, code: &str, color: Color) {
    ui.rect_rounded(bounds, color, CORNER);
    label(ui, code, bounds, DARK, (bounds.height * 0.7).min(28.), Label::Ordinary);
}

fn person(ui: &mut UIContext, middle: Vec2, radius: f32, ink: Color) {
    ui.circle(middle - vec2(0., radius * 0.55), radius * 0.5, ink);
    ui.rect_rounded(Rect::new(middle.x - radius * 0.8, middle.y + radius * 0.1, radius * 1.6, radius * 0.9), ink, radius * 0.4);
}

/// An arrow head pointing right for 1 and left for -1. Strokes, as a game's font may have none.
fn chevron(ui: &mut UIContext, middle: Vec2, way: f32, reach: f32, ink: Color) {
    let tip = middle + vec2(reach * 0.5 * way, 0.);
    for side in [-reach, reach] {
        ui.line(middle + vec2(-reach * 0.5 * way, side), tip, ink, 5.);
    }
}

fn cross(ui: &mut UIContext, middle: Vec2, reach: f32, ink: Color) {
    for way in [vec2(reach, reach), vec2(reach, -reach)] {
        ui.line(middle - way, middle + way, ink, 4.);
    }
}

fn check(ui: &mut UIContext, middle: Vec2, ink: Color) {
    let foot = middle + vec2(-4., 8.);
    ui.line(middle + vec2(-13., 0.), foot, ink, 6.);
    ui.line(foot, middle + vec2(13., -9.), ink, 6.);
}
