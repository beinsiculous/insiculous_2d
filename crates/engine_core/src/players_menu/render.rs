//! One layout for pointer hits and the visible, focus-following list.
use super::{access::View, names::Label, PlayersMenu, Preview, Row, Screen};
use crate::contexts::GameContext;
use ui::{Color, Rect, TextAlign, UIContext, UiLayer};

const BACKGROUND: Color = Color::new(0.067, 0.059, 0.106, 1.);
const CARD: Color = Color::new(0.132, 0.116, 0.187, 1.);
const INK: Color = Color::new(1., 0.968, 0.887, 1.);
const ACCENT: Color = Color::new(1., 0.791, 0.397, 1.);
const MINT: Color = Color::new(0.48, 0.914, 0.842, 1.);
const ROW_HEIGHT: f32 = 34.;

struct Layout {
    panel: Rect,
    preview: Rect,
    rows: Rect,
    first: usize,
    count: usize,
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
        let count = ((body / ROW_HEIGHT).floor() as usize).max(1).min(total);
        let first = focus
            .saturating_sub(count / 2)
            .min(total.saturating_sub(count));
        Self {
            panel,
            preview,
            rows,
            first,
            count,
        }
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
        self.players()
            .selected(seat?)
            .map(|profile| profile.label())
    }

    pub(super) fn pointer(&self, ctx: &GameContext, rows: &[Row]) -> Option<usize> {
        let position = ctx.ui.mouse_pos();
        if !ctx.ui.mouse_just_pressed() || ctx.ui.is_blocked_above(UiLayer::Modal, position) {
            return None;
        }
        let layout = Layout::new(ctx.game_ui_bounds(), rows.len(), self.focus);
        layout
            .visible()
            .find(|&index| layout.row(index).contains(position))
    }

    /// Draw above the title or pause menu. The game supplies its actual pose renderer.
    pub fn draw(
        &self,
        ctx: &mut GameContext,
        draw_preview: impl FnOnce(&mut UIContext, Preview<'_>),
    ) {
        let Some(draft) = &self.draft else { return };
        let labels = self.labels(ctx.strings);
        let rows = self.rows();
        let layout = Layout::new(ctx.game_ui_bounds(), rows.len(), self.focus);
        let panel = layout.panel;
        let title = ctx.strings.tr_or("players.title", "Players");
        let identity = self.identity(ctx.strings);
        let message = self.message(ctx.strings);
        let naming = matches!(self.screen, Screen::Name(_));
        let heading = if naming {
            ctx.strings.tr_or("players.name", "Name").to_owned()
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
        let header = Rect::new(panel.x + 8., panel.y + 4., panel.width - 16., 42.);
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
        let badge = if self.seat == crate::players::Seat::One {
            "P1"
        } else {
            "P2"
        };
        label(
            ui,
            badge,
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
