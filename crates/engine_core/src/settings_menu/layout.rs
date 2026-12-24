//! Single-source-of-truth geometry for [`SettingsMenu`](super::SettingsMenu).
//!
//! Both pointer hit-testing and rendering compute a [`SettingsLayout`] from the
//! active `game_ui_bounds` rect (in UI points), guaranteeing clicks, slider
//! drags, scrollbars, and drawn chrome never disagree on desktop, web, compact
//! windows, or narrow Editor Play viewports.

use glam::Vec2;
use ui::Rect;

use super::descriptor::SettingsTab;

const MAX_PANEL_WIDTH: f32 = 580.0;
const MAX_PANEL_HEIGHT: f32 = 460.0;
const OUTER_MARGIN: f32 = 12.0;
const COMPACT_WIDTH_THRESHOLD: f32 = 400.0;
const COMPACT_HEIGHT_THRESHOLD: f32 = 320.0;
const SCROLLBAR_WIDTH: f32 = 6.0;
const SCROLLBAR_GAP: f32 = 6.0;

/// Computed layout rectangles in UI points for one frame of the Settings Menu.
#[derive(Debug, Clone)]
pub struct SettingsLayout {
    pub panel: Rect,
    pub compact: bool,
    pub padding: f32,
    pub title_rect: Rect,
    pub tab_rects: [Rect; 4],
    pub banner_rect: Option<Rect>,
    pub banner_action_rect: Option<Rect>,
    pub body_viewport: Rect,
    pub scrollbar_track: Option<Rect>,
    pub footer_rect: Rect,
    pub back_button_rect: Rect,
    pub row_height: f32,
    pub row_gap: f32,
    pub title_font_size: f32,
    pub tab_font_size: f32,
    pub row_font_size: f32,
    pub footer_font_size: f32,
}

impl SettingsLayout {
    /// Compute panel, tab strip, optional banner, scrollable body viewport,
    /// scrollbar, and footer geometry clamped inside `bounds` (UI points).
    #[must_use]
    pub fn compute(
        bounds: Rect,
        has_banner: bool,
        has_banner_action: bool,
        row_count: usize,
    ) -> Self {
        let safe_width = bounds.width.max(1.0);
        let safe_height = bounds.height.max(1.0);
        let margin_x = if safe_width > 240.0 { OUTER_MARGIN } else { 4.0 };
        let margin_y = if safe_height > 200.0 { OUTER_MARGIN } else { 4.0 };

        let panel_width = (safe_width - 2.0 * margin_x)
            .clamp(safe_width.min(180.0), MAX_PANEL_WIDTH)
            .min(safe_width);
        let panel_height = (safe_height - 2.0 * margin_y)
            .clamp(safe_height.min(140.0), MAX_PANEL_HEIGHT)
            .min(safe_height);
        let panel = Rect::new(
            bounds.x + (safe_width - panel_width) * 0.5,
            bounds.y + (safe_height - panel_height) * 0.5,
            panel_width,
            panel_height,
        );

        let compact = panel.width < COMPACT_WIDTH_THRESHOLD
            || panel.height < COMPACT_HEIGHT_THRESHOLD;
        let base_padding: f32 = if compact { 8.0 } else { 16.0 };
        let padding = base_padding.min((panel.height * 0.06).max(2.0)).min((panel.width * 0.06).max(2.0));
        let inner_x = panel.x + padding;
        let inner_width = (panel.width - 2.0 * padding).max(40.0);
        let inner_height = (panel.height - 2.0 * padding).max(16.0);

        let base_title_h = if compact { 24.0 } else { 32.0 };
        let base_tab_h = if compact { 24.0 } else { 28.0 };
        // Tall enough that the buttons inset in them are 24 points high.
        let base_banner_h = if has_banner {
            if compact { 30.0 } else { 32.0 }
        } else {
            0.0
        };
        let base_footer_h = if compact { 28.0 } else { 32.0 };
        let base_gap = if compact { 6.0 } else { 10.0 };
        let base_title_gap = base_gap * 0.6;
        let base_tab_gap = base_gap;
        let base_banner_gap = if has_banner { base_gap * 0.7 } else { 0.0 };
        let base_footer_gap = base_gap * 0.7;
        let base_row_h = if compact { 26.0 } else { 32.0 };
        let base_row_gap = if compact { 3.0 } else { 5.0 };

        // Budget header, tabs, optional banner, scrollable body, and footer
        // together so interactive regions never overlap even in tiny viewports.
        // The title and the gaps give way first: what is pressed keeps its size while it can.
        let pressed_height = base_tab_h + base_banner_h + base_footer_h;
        let spare_height = base_title_h + base_title_gap + base_tab_gap + base_banner_gap + base_footer_gap;
        let min_body_h = (inner_height * 0.28).min(base_row_h).max(inner_height.min(18.0));
        let chrome_height = (inner_height - min_body_h).max(0.0);
        let chrome_scale = ((chrome_height - pressed_height) / spare_height).clamp(0.2, 1.0);
        let pressed_scale = ((chrome_height - spare_height * chrome_scale) / pressed_height).clamp(0.2, 1.0);

        let title_height = base_title_h * chrome_scale;
        let title_gap = base_title_gap * chrome_scale;
        let tab_height = base_tab_h * pressed_scale;
        let tab_gap = base_tab_gap * chrome_scale;
        let banner_height = base_banner_h * pressed_scale;
        let banner_gap = base_banner_gap * chrome_scale;
        let footer_gap = base_footer_gap * chrome_scale;
        let footer_height = base_footer_h * pressed_scale;
        let row_height = (base_row_h * pressed_scale.max(0.65)).max(16.0);
        let row_gap = (base_row_gap * chrome_scale).max(1.0);

        let mut cursor_y = panel.y + padding;
        let title_rect = Rect::new(inner_x, cursor_y, inner_width, title_height);
        cursor_y += title_height + title_gap;

        let tab_col_gap = if compact { 4.0 } else { 6.0 };
        let tab_width = ((inner_width - 3.0 * tab_col_gap) / 4.0).max(16.0);
        let tab_rects = [
            Rect::new(inner_x, cursor_y, tab_width, tab_height),
            Rect::new(inner_x + (tab_width + tab_col_gap), cursor_y, tab_width, tab_height),
            Rect::new(inner_x + 2.0 * (tab_width + tab_col_gap), cursor_y, tab_width, tab_height),
            Rect::new(inner_x + 3.0 * (tab_width + tab_col_gap), cursor_y, tab_width, tab_height),
        ];
        cursor_y += tab_height + tab_gap;

        let (banner_rect, banner_action_rect) = if has_banner {
            let rect = Rect::new(inner_x, cursor_y, inner_width, banner_height);
            let inset_y = (banner_height * 0.1).min(3.0);
            let action_rect = if has_banner_action {
                let button_width = (inner_width * 0.34).clamp(56.0, 152.0).min(inner_width * 0.48);
                Some(Rect::new(
                    rect.x + rect.width - button_width - 3.0,
                    rect.y + inset_y,
                    button_width,
                    (rect.height - 2.0 * inset_y).max(8.0),
                ))
            } else {
                None
            };
            cursor_y += banner_height + banner_gap;
            (Some(rect), action_rect)
        } else {
            (None, None)
        };

        let footer_rect = Rect::new(
            inner_x,
            panel.y + panel.height - padding - footer_height,
            inner_width,
            footer_height,
        );
        let back_width = (if compact { 58.0_f32 } else { 78.0_f32 }).min(inner_width * 0.45);
        let back_inset_y = (footer_height * 0.08).min(2.0);
        let back_button_rect = Rect::new(
            footer_rect.x + footer_rect.width - back_width,
            footer_rect.y + back_inset_y,
            back_width,
            (footer_rect.height - 2.0 * back_inset_y).max(8.0),
        );

        let body_bottom = (footer_rect.y - footer_gap).max(cursor_y);
        let body_height = (body_bottom - cursor_y).max(0.0);

        let content_height = Self::content_height_for(row_count, row_height, row_gap);
        let needs_scroll = content_height > body_height + 0.5 && body_height > 0.0;
        let (body_width, scrollbar_track) = if needs_scroll {
            let track_x = inner_x + inner_width - SCROLLBAR_WIDTH;
            (
                (inner_width - SCROLLBAR_WIDTH - SCROLLBAR_GAP).max(32.0),
                Some(Rect::new(track_x, cursor_y, SCROLLBAR_WIDTH, body_height)),
            )
        } else {
            (inner_width, None)
        };
        let body_viewport = Rect::new(inner_x, cursor_y, body_width, body_height);

        Self {
            panel,
            compact,
            padding,
            title_rect,
            tab_rects,
            banner_rect,
            banner_action_rect,
            body_viewport,
            scrollbar_track,
            footer_rect,
            back_button_rect,
            row_height,
            row_gap,
            title_font_size: (if compact { 15.0 } else { 20.0 } * chrome_scale.max(0.65)).max(9.0),
            tab_font_size: (if compact { 11.0 } else { 14.0 } * pressed_scale.max(0.75)).max(8.0),
            row_font_size: (if compact { 12.0 } else { 15.0 } * pressed_scale.max(0.75)).max(9.0),
            footer_font_size: (if compact { 10.0 } else { 12.0 } * pressed_scale.max(0.75)).max(8.0),
        }
    }

    fn content_height_for(row_count: usize, row_height: f32, row_gap: f32) -> f32 {
        if row_count == 0 {
            0.0
        } else {
            row_count as f32 * row_height + (row_count - 1) as f32 * row_gap
        }
    }

    /// Vertical stride between adjacent rows.
    #[must_use]
    pub fn row_step(&self) -> f32 {
        self.row_height + self.row_gap
    }

    /// Total content height of `row_count` rows.
    #[must_use]
    pub fn content_height(&self, row_count: usize) -> f32 {
        Self::content_height_for(row_count, self.row_height, self.row_gap)
    }

    /// Maximum valid scroll offset (`0.0` when all rows fit).
    #[must_use]
    pub fn max_scroll(&self, row_count: usize) -> f32 {
        (self.content_height(row_count) - self.body_viewport.height).max(0.0)
    }

    /// Clamp a scroll offset to valid bounds for `row_count`.
    #[must_use]
    pub fn clamp_scroll(&self, scroll_offset: f32, row_count: usize) -> f32 {
        scroll_offset.clamp(0.0, self.max_scroll(row_count))
    }

    /// Adjust `scroll_offset` minimally so `selected_index` is fully visible.
    #[must_use]
    pub fn ensure_visible(&self, selected_index: usize, scroll_offset: f32, row_count: usize) -> f32 {
        if row_count == 0 {
            return 0.0;
        }
        let clamped_index = selected_index.min(row_count - 1);
        let row_top = clamped_index as f32 * self.row_step();
        let row_bottom = row_top + self.row_height;
        let mut next = self.clamp_scroll(scroll_offset, row_count);
        if row_top < next {
            next = row_top;
        } else if row_bottom > next + self.body_viewport.height {
            next = row_bottom - self.body_viewport.height;
        }
        self.clamp_scroll(next, row_count)
    }

    /// Unclipped bounds of row `index` at `scroll_offset`.
    #[must_use]
    pub fn row_rect(&self, index: usize, scroll_offset: f32) -> Rect {
        Rect::new(
            self.body_viewport.x,
            self.body_viewport.y + index as f32 * self.row_step() - scroll_offset,
            self.body_viewport.width,
            self.row_height,
        )
    }

    /// Interactive slider track rectangle inside a slider row.
    #[must_use]
    pub fn slider_track_rect(&self, row_rect: Rect) -> Rect {
        let value_label_width = if self.compact { 38.0 } else { 48.0 };
        let track_width = (row_rect.width * 0.34).clamp(56.0, 170.0);
        let track_height = if self.compact { 12.0 } else { 14.0 };
        let track_x = (row_rect.x + row_rect.width - value_label_width - track_width - 8.0)
            .max(row_rect.x + row_rect.width * 0.45);
        Rect::new(
            track_x,
            row_rect.y + (row_rect.height - track_height) * 0.5,
            track_width.min((row_rect.x + row_rect.width - value_label_width - 8.0 - track_x).max(24.0)),
            track_height,
        )
    }

    /// Scrollbar thumb rectangle inside `scrollbar_track` when scrolling is needed.
    #[must_use]
    pub fn scrollbar_thumb(&self, scroll_offset: f32, row_count: usize) -> Option<Rect> {
        let track = self.scrollbar_track?;
        let content = self.content_height(row_count);
        if content <= self.body_viewport.height {
            return None;
        }
        let ratio = (self.body_viewport.height / content).clamp(0.12, 1.0);
        let thumb_height = (track.height * ratio).max(16.0);
        let max_scroll = self.max_scroll(row_count);
        let fraction = if max_scroll > 0.0 {
            (scroll_offset / max_scroll).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let thumb_y = track.y + fraction * (track.height - thumb_height);
        Some(Rect::new(track.x, thumb_y, track.width, thumb_height))
    }

    /// Hit-test which tab contains `pos` (UI points).
    #[must_use]
    pub fn tab_at(&self, pos: Vec2) -> Option<SettingsTab> {
        SettingsTab::ALL
            .into_iter()
            .find(|tab| self.tab_rects[tab.index()].contains(pos))
    }

    /// Hit-test which visible row inside `body_viewport` contains `pos` (UI points).
    #[must_use]
    pub fn row_at(&self, pos: Vec2, scroll_offset: f32, row_count: usize) -> Option<usize> {
        if !self.body_viewport.contains(pos) {
            return None;
        }
        (0..row_count).find(|&index| self.row_rect(index, scroll_offset).contains(pos))
    }
}
