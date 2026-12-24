//! What a panel shows when it has nothing to show: what is missing, and what to do next.

use ui::{Rect, TextAlign, UIContext};

use crate::conductor::sidebar::wrap_to_width;
use crate::layout::{LINE_HEIGHT, PADDING, ROW_HEIGHT};
use crate::theme::EditorTheme;

/// Draw `title` over `hint` at the top of a panel's content `bounds`, the hint wrapped to
/// the panel's width.
pub fn draw_empty_state(ui: &mut UIContext, theme: &EditorTheme, bounds: Rect, title: &str, hint: &str) {
    let width = (bounds.width - 2.0 * PADDING).max(0.0);
    let left = bounds.x + PADDING;
    let mut y = bounds.y + PADDING;
    ui.label_in_bounds_styled(title, Rect::new(left, y, width, ROW_HEIGHT), TextAlign::Left, theme.text_primary, theme.fonts.body, 0.0);
    y += ROW_HEIGHT;
    for line in wrap_to_width(hint, width, |text| ui.measure_text_styled(text, theme.fonts.small).x) {
        ui.label_in_bounds_styled(&line, Rect::new(left, y, width, LINE_HEIGHT), TextAlign::Left, theme.text_muted, theme.fonts.small, 0.0);
        y += LINE_HEIGHT;
    }
}
