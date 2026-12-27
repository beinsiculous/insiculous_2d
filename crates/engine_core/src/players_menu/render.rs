//! One layout for pointer hits and the visible, focus-following list.
use super::{access::View, names::Label, PlayersMenu, Preview, Row, Screen};
use crate::contexts::GameContext;
use ui::{Color, Rect, TextAlign, UIContext, UiLayer};

#[cfg(test)]
mod touch_tests;

const BACKGROUND: Color = Color::new(0.067, 0.059, 0.106, 1.);
const CARD: Color = Color::new(0.132, 0.116, 0.187, 1.);
const INK: Color = Color::new(1., 0.968, 0.887, 1.);
const ACCENT: Color = Color::new(1., 0.791, 0.397, 1.);
const MINT: Color = Color::new(0.48, 0.914, 0.842, 1.);
const ROW_HEIGHT: f32 = 34.;

pub(super) enum Hit {
    Page(usize),
    Row(usize),
}

struct Layout {
    panel: Rect,
    preview: Rect,
    rows: Rect,
    first: usize,
    count: usize,
    total: usize,
}

impl Layout {
    fn new(bounds: Rect, total: usize, focus: usize) -> Self {
        let width = (bounds.width - 12.).clamp(1., 660.);
        let height = (bounds.height - 12.).clamp(1., 540.);
        let panel = Rect::centered(bounds.center(), glam::vec2(width, height));
        let left = if width >= 440. {
            (width * 0.36).floor()
        } else {
            (width * 0.29).floor()
        };
        let top = panel.y + 52.;
        let body = (height - 105.).max(1.);
        let preview = Rect::new(panel.x + 10., top, (left - 16.).max(1.), body);
        let rows = Rect::new(panel.x + left + 4., top, (width - left - 16.).max(1.), body);
        // Keep each row still across repeated taps. A short screen can have
        // only a horizontal game pad, so every page needs a touch target.
        let capacity = ((body / ROW_HEIGHT).floor() as usize).max(1);
        let first = focus / capacity * capacity;
        let count = capacity.min(total.saturating_sub(first));
        Self {
            panel,
            preview,
            rows,
            first,
            count,
            total,
        }
    }

    fn page_buttons(&self) -> impl Iterator<Item = (Rect, usize, f32)> {
        let panel = self.panel;
        // Reserve a gap even on a narrow resize. Drawing and hit testing use the same limits.
        let inset = if panel.width >= 92. { 8. } else { 2. };
        let width = (panel.width * 0.5 - inset - 2.).min(36.);
        let height = (panel.height - 14.).min(36.);
        let next = self.first + self.count;
        [
            self.first
                .checked_sub(1)
                .map(|index| (panel.x + inset, index, -1.)),
            (next < self.total).then_some((panel.right() - inset - width, next, 1.)),
        ]
        .into_iter()
        .flatten()
        .filter(move |_| width >= 12. && height >= 12.)
        .map(move |(x, index, direction)| {
            (Rect::new(x, panel.y + 7., width, height), index, direction)
        })
    }

    fn heading(&self, ui: &mut UIContext) -> Rect {
        for (button, _, direction) in self.page_buttons() {
            ui.rect_rounded(button, CARD, 6.);
            let center = button.center();
            let arm = (button.width.min(button.height) * 0.5 - 2.).min(8.);
            let rise = arm * 0.5 * direction;
            let tip = center + glam::vec2(0., rise);
            for side in [-arm, arm] {
                ui.line(center + glam::vec2(side, -rise), tip, ACCENT, 3.);
            }
        }
        let reserve = if self.count < self.total { 48. } else { 8. };
        let inset = ((self.panel.width - 1.) * 0.5).min(reserve);
        Rect::new(
            self.panel.x + inset,
            self.panel.y + 4.,
            (self.panel.width - 2. * inset).max(1.),
            42.,
        )
    }

    fn visible(&self) -> std::ops::Range<usize> {
        self.first..self.first + self.count
    }
    fn row(&self, index: usize) -> Rect {
        Rect::new(
            self.rows.x,
            self.rows.y + (index - self.first) as f32 * ROW_HEIGHT,
            self.rows.width,
            ROW_HEIGHT - 2.,
        )
    }
}

fn label(ui: &mut UIContext, text: &str, bounds: Rect, color: Color, size: f32, kind: Label) {
    let available = (bounds.width - 10.).max(0.);
    let (text, size) = super::names::fit_label(ui, text, available, size, kind);
    ui.label_in_bounds_styled(&text, bounds, TextAlign::Center, color, size, 0.);
}

impl PlayersMenu {
    /// Omit the local nickname from shared pixels. Keep the seat number and
    /// equipped portrait visible even when this returns None. Pass None for
    /// computers and remote controllers, just as with [Self::look].
    pub fn hud_label(&self, seat: Option<crate::players::Seat>) -> Option<String> {
        #[cfg(any(target_arch = "wasm32", test))]
        if super::access::sharing_picture() {
            return None;
        }
        // A profile's name can say who someone is, and is too long for a game's corner. They play
        // under their code.
        if self.roster.is_site() {
            return None;
        }
        self.players()
            .selected(seat?)
            .map(|profile| match self.has_codes {
                // The code beside it already tells two players of one name apart.
                true => profile.name().to_owned(),
                false => profile.label(),
            })
    }

    pub(super) fn pointer(&self, ctx: &GameContext, rows: &[Row]) -> Option<Hit> {
        let position = ctx.ui.mouse_pos();
        if !ctx.ui.mouse_just_pressed() || ctx.ui.is_blocked_above(UiLayer::Modal, position) {
            return None;
        }
        let layout = Layout::new(ctx.game_ui_bounds(), rows.len(), self.focus);
        for (button, index, _) in layout.page_buttons() {
            if button.contains(position) {
                return Some(Hit::Page(index));
            }
        }
        layout
            .visible()
            .find(|&index| layout.row(index).contains(position))
            .map(Hit::Row)
    }

    /// Draw above the title or pause menu. The game supplies its actual pose renderer.
    pub fn draw(
        &self,
        ctx: &mut GameContext,
        draw_preview: impl FnOnce(&mut UIContext, Preview<'_>),
    ) {
        if self.is_open() {
            ctx.at_menu_scale(|ctx| self.draw_panel(ctx, draw_preview));
        }
    }

    fn draw_panel(
        &self,
        ctx: &mut GameContext,
        draw_preview: impl FnOnce(&mut UIContext, Preview<'_>),
    ) {
        let Some(draft) = &self.draft else { return };
        let labels = self.labels(ctx.strings);
        let rows = self.rows();
        let layout = Layout::new(ctx.game_ui_bounds(), rows.len(), self.focus);
        let panel = layout.panel;
        let title = match self.has_codes {
            true => ctx.strings.tr_or("players.profileTitle", "Profile"),
            false => ctx.strings.tr_or("players.title", "Players"),
        };
        let identity = self.identity(ctx.strings);
        let message = self.message(ctx.strings, ctx.touch.is_shown());
        let naming = self.is_typing();
        let heading = if self.screen == Screen::Code {
            ctx.strings.tr_or("players.code", "Code").to_owned()
        } else if naming {
            ctx.strings.tr_or("players.name", "Name").to_owned()
        } else if self.fresh.is_some() {
            ctx.strings
                .tr_or("players.make", "Make your player")
                .to_owned()
        } else {
            format!("{title}     {identity}")
        };
        let ui = &mut ctx.ui;
        let size = ui.window_size();
        let screen = Rect::new(0., 0., size.x, size.y);
        ui.begin_overlay_in(UiLayer::Modal, screen);
        ui.rect(screen, Color::new(0., 0., 0., 0.69));
        ui.push_clip_rect(panel);
        ui.panel_styled(panel, BACKGROUND, ACCENT, 2.);
        let header = layout.heading(ui);
        let heading_kind = if naming {
            Label::Ordinary
        } else {
            Label::Identity
        };
        label(ui, &heading, header, INK, 21., heading_kind);
        let preview = layout.preview;
        ui.rect_rounded(preview, CARD, 8.);
        let viewport = Rect::new(
            preview.x + 4.,
            preview.y + 30.,
            (preview.width - 8.).max(1.),
            (preview.height - 66.).max(1.),
        );
        ui.push_clip_rect(viewport);
        draw_preview(
            ui,
            Preview {
                seat: self.seat,
                look: self.catalog.look(draft, self.seat),
                pose: self.catalog.poses[self.pose],
                seconds: self.seconds,
                frame_offset: self.frame_offset,
                bounds: viewport,
            },
        );
        ui.pop_clip_rect();
        let pose = self.catalog.poses[self.pose].text(ctx.strings);
        label(
            ui,
            pose,
            Rect::new(
                preview.x,
                preview.y + preview.height - 36.,
                preview.width,
                32.,
            ),
            MINT,
            16.,
            Label::Ordinary,
        );
        label(
            ui,
            &self.seat_label(),
            Rect::new(preview.x, preview.y, preview.width, 32.),
            ACCENT,
            17.,
            Label::Ordinary,
        );
        ui.push_clip_rect(layout.rows);
        for index in layout.visible() {
            let selected = index == self.focus;
            let bounds = layout.row(index);
            let (fill, text) = if selected {
                (ACCENT, BACKGROUND)
            } else {
                (CARD, INK)
            };
            ui.rect_rounded(bounds, fill, 4.);
            let value = if selected && rows[index].cycles() {
                format!("<  {}  >", labels[index])
            } else if selected {
                format!(">  {}", labels[index])
            } else {
                labels[index].clone()
            };
            let kind = if rows[index] == Row::Profile {
                Label::Identity
            } else {
                Label::Ordinary
            };
            label(ui, &value, bounds, text, 17., kind);
            if let Some(color) = self
                .chosen_color(draft)
                .filter(|_| rows[index] == Row::Color)
            {
                let swatch = Rect::new(
                    bounds.x + 6.,
                    bounds.y + 6.,
                    bounds.height - 12.,
                    bounds.height - 12.,
                );
                ui.rect_rounded(swatch, BACKGROUND, 4.);
                ui.rect_rounded(swatch.expand(-2.), color.color(), 3.);
            }
        }
        ui.pop_clip_rect();
        if labels.len() > layout.count {
            let unit = layout.rows.height / labels.len() as f32;
            ui.rect(
                Rect::new(
                    panel.x + panel.width - 8.,
                    layout.rows.y + layout.first as f32 * unit,
                    3.,
                    layout.count as f32 * unit,
                ),
                MINT,
            );
        }
        let footer = Rect::new(
            panel.x + 6.,
            panel.y + panel.height - 48.,
            panel.width - 12.,
            42.,
        );
        label(
            ui,
            &message,
            footer,
            if self.error.is_some() { ACCENT } else { INK },
            15.,
            Label::Ordinary,
        );
        ui.pop_clip_rect();
        ui.end_overlay();
        ctx.player_access.present(View {
            heading,
            labels,
            focus: self.focus,
            message,
            name: naming.then(|| self.name.clone()),
        });
    }
}
