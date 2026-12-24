//! The prompt keeps character indices even when visual rows wrap or expand tabs.
use super::{Harness, PROMPT_BYTES};
use glam::Vec2;
use ui::{Rect, TextEditState, UIContext};

/// The chat's one text size and row height, the transcript's as well as the draft's: the
/// editor's body type on its list rows.
pub(super) const SIZE: f32 = 13.0;
pub(super) const STEP: f32 = 20.0;
/// From a row's top to its text's baseline.
const BASELINE: f32 = 14.0;
const INSET: f32 = 10.0;
const DEFAULT_WIDTH: f32 = 540.0;
const MIN_WIDTH: f32 = 420.0;

#[derive(Default)]
struct Row {
    start: usize,
    text: String,
    offsets: Vec<f32>,
}

impl Row {
    fn new(start: usize) -> Self {
        Self {
            start,
            offsets: vec![0.0],
            ..Self::default()
        }
    }

    fn end(&self) -> usize {
        self.start + self.offsets.len() - 1
    }

    fn x(&self, cursor: usize) -> f32 {
        self.offsets[cursor.clamp(self.start, self.end()) - self.start]
    }

    fn nearest(&self, x: f32) -> usize {
        self.start
            + self
                .offsets
                .windows(2)
                .take_while(|pair| x > (pair[0] + pair[1]) * 0.5)
                .count()
    }
}

#[derive(Default)]
pub(super) struct Composer {
    source: String,
    rows: Vec<Row>,
    width: f32,
    scale: f32,
    font: Option<ui::FontHandle>,
    first: usize,
    visible: usize,
    origin: Vec2,
    pointer: Vec2,
    pointer_known: bool,
    window: Vec2,
    /// The strip along the window's bottom the panel leaves to the game, in physical pixels.
    pub(super) bottom_inset: f32,
    preferred_width: Option<f32>,
    resizing: bool,
    selecting: bool,
}

impl Composer {
    pub(super) fn width(&self, window: f32) -> f32 {
        self.preferred_width.unwrap_or(DEFAULT_WIDTH).min(window)
    }

    pub(super) fn resize(&mut self, change: f32) {
        if change != 0.0 && self.window.x <= 0.0 {
            return;
        }
        self.preferred_width = if change == 0.0 {
            None
        } else {
            Some(
                (self.width(self.window.x) + change).clamp(MIN_WIDTH, self.window.x.max(MIN_WIDTH)),
            )
        };
    }

    fn reflow(&mut self, text: &str, width: f32, measure: impl Fn(&str) -> f32) {
        if self.source == text && self.width == width && !self.rows.is_empty() {
            return;
        }
        self.source.clear();
        self.source.push_str(text);
        self.width = width;
        self.rows.clear();
        let mut row = Row::new(0);
        let mut index = 0;
        for token in text.split_inclusive(char::is_whitespace) {
            let word = token.trim_end();
            if !row.text.trim().is_empty()
                && !word.is_empty()
                && row.x(index) + measure(word) > width
            {
                self.rows.push(row);
                row = Row::new(index);
            }
            for character in token.chars() {
                if character == '\n' {
                    self.rows.push(row);
                    row = Row::new(index + 1);
                } else {
                    let previous = row.text.len();
                    if character == '\t' {
                        row.text.push_str("    ");
                    } else {
                        row.text.push(character);
                    }
                    let mut advance = measure(&row.text);
                    if advance > width && previous > 0 {
                        let glyph = row.text.split_off(previous);
                        self.rows.push(row);
                        row = Row::new(index);
                        row.text = glyph;
                        advance = measure(&row.text);
                    }
                    row.offsets.push(advance);
                }
                index += 1;
            }
        }
        self.rows.push(row);
    }

    fn row_at(&self, cursor: usize) -> usize {
        self.rows
            .partition_point(|row| row.start <= cursor)
            .saturating_sub(1)
    }

    pub(super) fn vertical(&self, draft: &mut TextEditState, down: bool, shift: bool) {
        if self.rows.is_empty() || self.source != draft.text {
            return;
        }
        let index = self.row_at(draft.cursor);
        let target = if down {
            index + 1
        } else {
            index.saturating_sub(1)
        };
        if target == index || target >= self.rows.len() {
            return;
        }
        let x = self.rows[index].x(draft.cursor);
        let mut cursor = self.rows[target].nearest(x);
        // The boundary of a soft wrap belongs to the following row.
        if self
            .rows
            .get(target + 1)
            .is_some_and(|row| row.start == cursor)
        {
            cursor -= 1;
        }
        self.place(draft, cursor, shift);
    }

    fn place(&self, draft: &mut TextEditState, cursor: usize, extend: bool) {
        draft.selection_anchor = extend.then_some(draft.selection_anchor.unwrap_or(draft.cursor));
        draft.cursor = cursor;
    }

    pub(super) fn clear_project(&mut self) {
        *self = Self {
            preferred_width: self.preferred_width,
            window: self.window,
            scale: self.scale,
            ..Self::default()
        };
    }

    pub(super) fn cancel(&mut self) {
        self.resizing = false;
        self.selecting = false;
    }

    pub(super) fn pointer(&self) -> Option<Vec2> {
        self.pointer_known.then_some(self.pointer)
    }

    pub(super) fn forget_pointer(&mut self) {
        self.pointer_known = false;
        self.cancel();
    }

    fn edge(&self) -> bool {
        if !self.pointer_known || self.pointer.y > self.window.y {
            return false;
        }
        (self.pointer.x - (self.window.x - self.width(self.window.x))).abs() <= 9.0
    }

    fn inside(&self) -> bool {
        self.pointer_known
            && self.pointer.x >= self.origin.x - INSET
            && self.pointer.x <= self.origin.x + self.width + INSET
            && self.pointer.y >= self.origin.y - INSET
            && self.pointer.y <= self.origin.y + self.visible as f32 * STEP + INSET
    }

    pub(super) fn press(&mut self, draft: &mut TextEditState, shift: bool) -> bool {
        if !self.pointer_known {
            return false;
        }
        self.resizing = self.edge();
        self.selecting =
            !self.resizing && self.inside() && self.source == draft.text && !self.rows.is_empty();
        if self.selecting {
            self.pick(draft, shift);
        }
        self.selecting
    }

    fn pick(&self, draft: &mut TextEditState, extend: bool) {
        let local = self.pointer - self.origin;
        let offset = (local.y / STEP).floor() as isize;
        let index = if self.inside() {
            self.first + offset.clamp(0, self.visible as isize - 1) as usize
        } else {
            self.first
                .saturating_add_signed(offset)
                .min(self.rows.len() - 1)
        };
        self.place(draft, self.rows[index].nearest(local.x), extend);
    }

    pub(super) fn motion(&mut self, position: Vec2, draft: &mut TextEditState) -> bool {
        if self.scale <= 0.0 {
            return false;
        }
        self.pointer_known = true;
        self.pointer = position / self.scale;
        if self.resizing {
            self.preferred_width = Some(
                (self.window.x - self.pointer.x).clamp(MIN_WIDTH, self.window.x.max(MIN_WIDTH)),
            );
        } else if self.selecting && self.source == draft.text {
            self.pick(draft, true);
        }
        self.resizing
    }

    pub(super) fn refresh_rows(&mut self, ui: &UIContext, draft: &TextEditState, width: f32) {
        if self.font != ui.default_font() {
            self.font = ui.default_font();
            self.rows.clear();
        }
        self.reflow(&draft.text, (width - 2.0 * INSET - 3.0).max(1.0), |text| {
            ui.measure_text_styled(text, SIZE).x
        });
    }

    /// The window above the strip the game keeps, in the current points.
    pub(super) fn area(&self, ui: &UIContext) -> Vec2 {
        let window = ui.window_size();
        Vec2::new(window.x, (window.y - self.bottom_inset / ui.pixels_per_point()).max(0.0))
    }

    pub(super) fn update_pointer_space(&mut self, ui: &UIContext) {
        self.window = self.area(ui);
        if self.scale != ui.pixels_per_point() {
            self.forget_pointer();
            self.scale = ui.pixels_per_point();
            self.rows.clear();
        }
        // Opening with the keyboard need not cause a new cursor-moved event.
        if !self.pointer_known && ui.cursor_inside_window() {
            self.pointer = ui.mouse_pos();
            self.pointer_known = true;
        }
    }

    pub(super) fn field(
        &mut self,
        ui: &UIContext,
        draft: &TextEditState,
        left: f32,
        width: f32,
        hidden: bool,
    ) -> Rect {
        self.refresh_rows(ui, draft, width);
        let limit = if hidden {
            1
        } else {
            ((self.window.y - 300.0) / STEP).clamp(1.0, 6.0) as usize
        };
        self.visible = self.rows.len().min(limit);
        let cursor = self.row_at(draft.cursor);
        self.first = self
            .first
            .min(cursor)
            .max((cursor + 1).saturating_sub(self.visible))
            .min(self.rows.len() - self.visible);
        let height = 2.0 * INSET + self.visible as f32 * STEP;
        let field = Rect::new(left, self.window.y - 42.0 - height, width, height);
        self.origin = Vec2::new(field.x + INSET, field.y + INSET);
        field
    }

    pub(super) fn draw(
        &self,
        ui: &mut UIContext,
        draft: &TextEditState,
        pending: bool,
        tools: bool,
    ) {
        let style = ui.theme().text_input;
        if self.rows.len() > self.visible {
            let track = STEP * self.visible as f32;
            let thumb = (track * self.visible as f32 / self.rows.len() as f32).max(8.0);
            let progress = self.first as f32 / (self.rows.len() - self.visible) as f32;
            ui.rect_rounded(
                Rect::new(
                    self.origin.x + self.width + 5.0,
                    self.origin.y + progress * (track - thumb),
                    3.0,
                    thumb,
                ),
                ui.theme().text.muted_color,
                1.5,
            );
        }
        if !pending && !tools && (self.edge() || self.resizing) {
            ui.request_cursor(ui::CursorIcon::ColResize);
        } else if !pending && !tools && self.inside() {
            ui.request_cursor(ui::CursorIcon::Text);
        }
        for index in self.first..self.first + self.visible {
            let row = &self.rows[index];
            let top = self.origin.y + (index - self.first) as f32 * STEP;
            if let Some((start, end)) = draft.selected_range() {
                let includes_newline = self
                    .rows
                    .get(index + 1)
                    .is_some_and(|next| next.start > row.end());
                if start < row.end() + usize::from(includes_newline) && end > row.start {
                    let left = self.origin.x + row.x(start);
                    let right = self.origin.x + row.x(end);
                    ui.rect(
                        Rect::new(left, top, (right - left).max(3.0), STEP),
                        style.selection_color,
                    );
                }
            }
            ui.label_styled(
                &row.text,
                Vec2::new(self.origin.x, top + BASELINE),
                style.text_color,
                SIZE,
            );
            if !pending && self.row_at(draft.cursor) == index {
                ui.rect(
                    Rect::new(self.origin.x + row.x(draft.cursor), top, 2.0, STEP - 1.0),
                    style.text_color,
                );
            }
        }
    }
}

impl Harness {
    pub(super) fn selection_bytes(&self) -> std::ops::Range<usize> {
        let (start, end) = self
            .draft
            .selected_range()
            .unwrap_or((self.draft.cursor, self.draft.cursor));
        let offset = |index| {
            self.draft
                .text
                .char_indices()
                .nth(index)
                .map_or(self.draft.text.len(), |(offset, _)| offset)
        };
        offset(start)..offset(end)
    }

    pub(super) fn replace_selection(&mut self, text: &str) -> bool {
        let range = self.selection_bytes();
        if self.draft.text.len() - range.len() + text.len() > PROMPT_BYTES {
            return false;
        }
        let start = self
            .draft
            .selected_range()
            .map_or(self.draft.cursor, |(start, _)| start);
        self.draft.text.replace_range(range, text);
        self.draft.cursor = start + text.chars().count();
        self.draft.selection_anchor = None;
        self.chat.recall_depth = 0;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};

    #[test]
    fn a_locale_font_switch_remeasures_the_same_draft_and_selection() {
        let mut ui = UIContext::new();
        let base = ui
            .load_font_file("../../examples/assets/fonts/font.ttf")
            .unwrap();
        let pirate = ui
            .load_font_file("../../examples/assets/fonts/BlackSamsGold-ej5e.ttf")
            .unwrap();
        let draft = TextEditState {
            text: "Select this text before changing language".into(),
            cursor: 6,
            selection_anchor: Some(2),
        };
        let mut composer = Composer::default();
        let width = 180.0;
        for font in [base, pirate, base] {
            ui.set_default_font(font);
            composer.refresh_rows(&ui, &draft, width);
            let first = &composer.rows[0];
            for (index, prefix) in [(2, "Se"), (6, "Select")] {
                let expected = ui.measure_text_styled(prefix, SIZE).x;
                assert_eq!(first.x(index), expected);
                assert_eq!(first.nearest(expected), index);
            }
            let mut fresh = Composer::default();
            fresh.refresh_rows(&ui, &draft, width);
            let breaks =
                |layout: &Composer| layout.rows.iter().map(|row| row.start).collect::<Vec<_>>();
            assert_eq!(breaks(&composer), breaks(&fresh));
        }
    }

    #[test]
    fn selection_on_a_scrolled_prompt_starts_on_the_visible_row() {
        let mut composer = Composer {
            visible: 1,
            pointer_known: true,
            scale: 1.0,
            first: 1,
            ..Composer::default()
        };
        let mut draft = TextEditState::default();
        draft.text.push_str("first\nsecond");
        composer.reflow(&draft.text, 100.0, |text| text.len() as f32);
        composer.pointer = Vec2::new(30.0, -3.0);
        composer.press(&mut draft, false);
        assert_eq!(draft.cursor, 12);
        composer.motion(Vec2::new(0.0, 5.0), &mut draft);
        assert_eq!(draft.selected_range(), Some((6, 12)));
    }

    #[test]
    fn an_overflowing_space_does_not_take_a_whole_row_before_a_long_path() {
        let mut composer = Composer::default();
        composer.reflow("abcde /abcdef", 5.0, |text| text.len() as f32);
        assert_eq!(composer.rows[1].text, " /abc");
    }

    #[test]
    fn reopening_cannot_use_a_forgotten_edge_or_an_unmeasured_window() {
        let mut composer = Composer::default();
        composer.resize(64.0);
        assert_eq!(composer.width(800.0), DEFAULT_WIDTH);
        assert!(!composer.edge());
        composer.window = Vec2::new(800.0, 600.0);
        composer.scale = 2.0;
        composer.motion(Vec2::new(520.0, 0.0), &mut TextEditState::default());
        assert!(composer.edge());
        composer.forget_pointer();
        assert!(!composer.edge());
        composer.clear_project();
        composer.resize(64.0);
        assert_eq!(composer.width(800.0), DEFAULT_WIDTH + 64.0);
    }

    #[test]
    fn wrapping_prefers_a_word_boundary_and_keeps_indentation() {
        let mut composer = Composer::default();
        composer.reflow("one two\n\txy", 6.0, |text| text.chars().count() as f32);
        assert_eq!(
            composer
                .rows
                .iter()
                .map(|row| row.text.as_str())
                .collect::<Vec<_>>(),
            ["one ", "two", "    xy"]
        );
        assert_eq!(composer.rows[2].nearest(4.0), 9);
    }

    #[test]
    fn wrapped_rows_keep_trailing_blank_lines_and_move_by_character() {
        let mut composer = Composer::default();
        let mut draft = TextEditState::default();
        draft.text.push_str("éab\n\n");
        composer.reflow(&draft.text, 2.0, |text| text.chars().count() as f32);
        assert_eq!(
            composer
                .rows
                .iter()
                .map(|row| row.start)
                .collect::<Vec<_>>(),
            [0, 2, 4, 5]
        );
        draft.cursor = 1;
        composer.vertical(&mut draft, true, true);
        assert_eq!(draft.selected_range(), Some((1, 3)));
        composer.vertical(&mut draft, true, false);
        assert_eq!(draft.cursor, 4);
        assert_eq!(draft.selected_range(), None);
        assert_eq!(draft.text, "éab\n\n");
    }

    #[test]
    fn shifted_enter_replaces_a_selection_without_submitting() {
        let mut panel = Harness::default();
        panel.draft.text.push_str("éabc");
        panel.draft.cursor = 1;
        panel.draft.selection_anchor = Some(3);
        panel.modifiers = ModifiersState::SHIFT;
        panel.press(PhysicalKey::Code(KeyCode::Enter), Some("\r"), false);
        assert_eq!(panel.draft.text, "é\nc");
        assert_eq!(panel.draft.cursor, 2);
        assert!(panel.chat.error.is_none() && !panel.chat.pending);
        panel.press(PhysicalKey::Code(KeyCode::ArrowRight), None, false);
        assert_eq!(panel.draft.selected_range(), Some((2, 3)));
        panel.press(PhysicalKey::Code(KeyCode::KeyA), Some("A"), false);
        assert_eq!(panel.draft.text, "é\nA");
    }

    #[test]
    fn replacing_at_capacity_counts_only_retained_bytes() {
        let mut panel = Harness::default();
        panel.draft.text = "x".repeat(PROMPT_BYTES);
        panel.draft.cursor = 2;
        panel.draft.selection_anchor = Some(0);
        let before = panel.draft.clone();
        assert!(!panel.replace_selection("♬"));
        assert_eq!(panel.draft, before);
        assert!(panel.replace_selection("é"));
        assert_eq!(panel.draft.cursor, 1);
        assert_eq!(panel.draft.text.len(), PROMPT_BYTES);
    }

    #[test]
    fn pointer_tracks_scale_without_drawing_a_field() {
        let mut ui = UIContext::new();
        let mut composer = Composer::default();
        let mut draft = TextEditState::default();
        for scale in [1.0, 2.0] {
            ui.set_pixels_per_point(scale);
            composer.update_pointer_space(&ui);
            composer.motion(Vec2::new(60., 80.) * scale, &mut draft);
            assert_eq!(composer.pointer(), Some(Vec2::new(60., 80.)));
        }
    }

    #[test]
    fn dragging_scales_from_physical_pixels_and_width_stays_inside_the_window() {
        let mut composer = Composer {
            window: Vec2::new(800.0, 600.0),
            scale: 2.0,
            ..Composer::default()
        };
        let mut draft = TextEditState::default();
        composer.motion(Vec2::new(520.0, 100.0), &mut draft);
        composer.press(&mut draft, false);
        composer.motion(Vec2::new(200.0, 100.0), &mut draft);
        assert_eq!(composer.width(800.0), 700.0);
        assert_eq!(composer.width(320.0), 320.0);
        composer.cancel();
        composer.resize(0.0);
        assert_eq!(composer.width(800.0), DEFAULT_WIDTH);
    }
}
