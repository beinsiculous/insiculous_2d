//! The sidebar's downward walk: one row after another, every control counted in order so
//! the arrows' cursor names the same control the render draws, and a row scrolled out of
//! the sidebar neither drawn nor clickable — it would sit over the transport above.

use ui::{AccessibleRole, FloatFieldOpts, FocusedControl, Rect, UIContext, WidgetId};

use crate::conductor::state::{ConductorState, ControlRequest};
use crate::conductor::{ConductorAction, ConductorFocus};
use crate::row_layout::ellipsize;
use crate::theme::EditorTheme;

/// One row of the sidebar.
pub const ROW_HEIGHT: f32 = 22.0;
/// The space between two rows.
const ROW_GAP: f32 = 2.0;
/// A field's label column.
const LABEL_WIDTH: f32 = 84.0;
/// The sidebar's inner margin.
const INSET: f32 = 6.0;

/// Center a label within its button and expose any text lost to truncation on hover.
/// The widest a control grows: across a full-width bottom panel a button would run a
/// thousand points away from its own label.
const MAX_ROW_WIDTH: f32 = 480.0;

pub(super) fn fitted_button(
    ui: &mut UIContext,
    id: impl Into<WidgetId>,
    label: &str,
    bounds: Rect,
    enabled: bool,
    tooltip: Option<&str>,
) -> bool {
    let available_width = bounds.width - 2.0 * INSET;
    let mut fitted = ellipsize(label, available_width, |text| ui.measure_text(text).x);
    if ui.measure_text(&fitted).x > available_width {
        fitted.clear();
    }
    let clicked = ui.button_styled(id, &fitted, bounds, enabled);
    match (fitted.as_str() != label, tooltip) {
        (true, Some(detail)) => ui.tooltip(bounds, &format!("{label}\n{detail}")),
        (true, None) => ui.tooltip(bounds, label),
        (false, Some(detail)) => ui.tooltip(bounds, detail),
        (false, None) => {}
    }
    clicked
}

pub(in crate::conductor) struct SidebarWalk<'a> {
    pub ui: &'a mut UIContext,
    theme: &'a EditorTheme,
    area: Rect,
    /// Where the content's first row sits on screen, the scroll applied.
    top: f32,
    y: f32,
    control: usize,
    cursor: usize,
    focused: bool,
    request: Option<ControlRequest>,
    read_only: bool,
    reveal: bool,
    /// Current sidebar section heading for focused-control announcements.
    section: String,
    /// The cursor's control's top, from the scroll origin, once drawn.
    cursor_top: Option<f32>,
    /// The number field whose gesture was open when the walk began, or opened during it.
    field_gesture: Option<WidgetId>,
    /// Whether that field was drawn this frame focused or scrubbing; otherwise the walk's
    /// end closes the gesture.
    gesture_live: bool,
    actions: Vec<ConductorAction>,
}

/// What the walk leaves behind for the state and the render.
pub(in crate::conductor) struct WalkEnd {
    pub content_height: f32,
    pub control_count: usize,
    /// The cursor, moved by a click or a Songs request.
    pub cursor: usize,
    /// The cursor's control's top, when a key asked to reveal it.
    pub reveal_top: Option<f32>,
    /// The number field whose gesture is still open after this frame.
    pub field_gesture: Option<WidgetId>,
}

impl<'a> SidebarWalk<'a> {
    pub fn new(
        ui: &'a mut UIContext,
        theme: &'a EditorTheme,
        area: Rect,
        offset: f32,
        state: &ConductorState,
        request: Option<ControlRequest>,
        read_only: bool,
    ) -> Self {
        ui.push_clip_rect(area);
        let top = area.y + INSET - offset;
        Self {
            ui,
            theme,
            area,
            top,
            y: top,
            control: 0,
            cursor: state.sidebar_control,
            focused: state.focus == ConductorFocus::Sidebar,
            request,
            read_only,
            reveal: state.reveal_control,
            section: state.sidebar_section.label().to_string(),
            cursor_top: None,
            field_gesture: state.field_gesture,
            gesture_live: false,
            actions: Vec::new(),
        }
    }

    /// The index the next control drawn will take.
    pub fn next_control(&self) -> usize {
        self.control
    }

    pub fn push(&mut self, action: ConductorAction) {
        self.actions.push(action);
    }

    fn row(&mut self, height: f32) -> Rect {
        let row = Rect::new(self.area.x + INSET, self.y, (self.area.width - 2.0 * INSET).clamp(0.0, MAX_ROW_WIDTH), height);
        self.y += height + ROW_GAP;
        row
    }

    /// Whether a row lies wholly inside the sidebar, where it may be clicked.
    fn inside(&self, row: Rect) -> bool {
        row.y >= self.area.y && row.bottom() <= self.area.bottom()
    }

    /// Text wrapped at word boundaries onto as many rows as the sidebar's width needs: a
    /// note cut at the edge would drop the very words that say what to do.
    fn text_row(&mut self, text: &str, color: ui::Color, font_size: f32) {
        let width = (self.area.width - 2.0 * INSET).max(0.0);
        for line in wrap_to_width(text, width, |candidate| self.ui.measure_text_styled(candidate, font_size).x) {
            let row = self.row(ROW_HEIGHT - 4.0);
            if row.bottom() >= self.area.y && row.y <= self.area.bottom() {
                self.ui.label_in_bounds_styled(&line, row, ui::TextAlign::Left, color, font_size, 0.0);
            }
        }
    }

    pub fn heading(&mut self, text: &str) {
        self.section = text.to_string();
        self.y += ROW_GAP * 2.0;
        self.text_row(text, self.theme.text_primary, self.theme.fonts.body);
    }

    pub fn note(&mut self, text: &str) {
        self.text_row(text, self.theme.text_secondary, self.theme.fonts.small);
    }

    pub fn warning(&mut self, text: &str) {
        self.text_row(text, self.theme.warn_yellow, self.theme.fonts.small);
    }

    /// Put the arrows' cursor on the next control when Open Song… asked for the Songs list.
    pub fn mark_songs_list(&mut self) {
        if self.request == Some(ControlRequest::FocusSongsList) {
            self.cursor = self.control;
            self.reveal = true;
        }
    }

    /// Count the next control: whether the cursor is on it, and whether Enter acts on it.
    fn take_control(&mut self, row: Rect) -> (bool, bool) {
        let index = self.control;
        self.control += 1;
        let at_cursor = index == self.cursor;
        if at_cursor {
            // From the scroll origin, the top inset included: measured from the first row
            // instead, a revealed bottom row lands an inset short of fully inside, and a row
            // not wholly inside is neither ringed nor clickable.
            self.cursor_top = Some(row.y - self.top + INSET);
        }
        let activated = at_cursor && self.request == Some(ControlRequest::ActivateSidebar);
        (self.focused && at_cursor, activated)
    }

    fn ring(&mut self, row: Rect, at_cursor: bool) {
        if at_cursor && self.inside(row) {
            self.ui.rect_border(row, self.theme.focus_ring, 2.0, 2.0);
        }
    }

    /// A button row; `true` when it was clicked, or when Enter acted on it (a disabled one
    /// included, so the caller can say why it is disabled).
    pub fn button(&mut self, id: WidgetId, label: &str, enabled: bool) -> bool {
        self.button_with_tooltip(id, label, enabled, None)
    }

    pub fn button_with_tooltip(
        &mut self,
        id: WidgetId,
        label: &str,
        enabled: bool,
        tooltip: Option<&str>,
    ) -> bool {
        let row = self.row(ROW_HEIGHT);
        let (at_cursor, activated) = self.take_control(row);
        let control_enabled = enabled && !self.read_only;
        let clicked = self.inside(row)
            && fitted_button(self.ui, id, label, row, control_enabled, tooltip);
        self.ring(row, at_cursor);
        if at_cursor && self.ui.focused_widget().is_none() {
            self.ui.set_focused_control(
                FocusedControl::new("Conductor", label, AccessibleRole::Button)
                    .with_disabled(!control_enabled)
                    .with_state(self.section.clone()),
            );
        }
        if clicked {
            self.cursor = self.control - 1;
        }
        clicked || activated
    }

    /// A labelled text field; its commit, if one landed this frame. Read-only, the value
    /// is drawn as text.
    pub fn field(&mut self, id: WidgetId, label: &str, value: &str) -> Option<String> {
        let row = self.row(ROW_HEIGHT);
        let (at_cursor, activated) = self.take_control(row);
        let (label_rect, input) = self.split(row);
        let mut committed = None;
        if self.inside(row) {
            self.ui.label_in_bounds_styled(label, label_rect, ui::TextAlign::Left, self.theme.text_secondary, self.theme.fonts.small, 0.0);
            if self.read_only {
                self.ui.label_in_bounds_styled(value, input, ui::TextAlign::Left, self.theme.text_muted, self.theme.fonts.small, 4.0);
            } else {
                committed = self.ui.text_input(id, value, input);
            }
        }
        if activated && !self.read_only {
            self.ui.focus_text_input(id, value);
        }
        let editing = !self.read_only && self.ui.is_focused(id);
        if editing || (at_cursor && self.ui.focused_widget().is_none()) {
            let live_value = self.ui.focused_edit_text(id).unwrap_or(value).to_string();
            let state_text = if editing {
                format!("{} · editing", self.section)
            } else {
                self.section.clone()
            };
            self.ui.set_focused_control(
                FocusedControl::new("Conductor", label, AccessibleRole::Textbox)
                    .with_value(live_value)
                    .with_disabled(self.read_only)
                    .with_state(state_text),
            );
        }
        self.ring(row, at_cursor);
        committed
    }

    /// A labelled number field; its value on every frame it changes — a scrub frame, an
    /// arrow nudge, a typed commit — and whether that frame is the first of the field's
    /// gesture (the rest continue it). A scrub's release frame reports the input value
    /// with only the commit flag set, so a host that waited for the commit would see the
    /// document's own value back. The gesture closes on the field's commit (a release,
    /// Enter, Escape), when the field is drawn neither focused nor scrubbing, and when it
    /// is not drawn unless `ui.is_scrubbing(id)` remains true — the walk decides from the
    /// field itself, so no ui-wide commit flag is shared with another panel.
    pub fn number(&mut self, id: WidgetId, label: &str, value: f32, options: FloatFieldOpts) -> Option<(f32, bool)> {
        let row = self.row(ROW_HEIGHT);
        let (at_cursor, activated) = self.take_control(row);
        let (label_rect, input) = self.split(row);
        let mut changed = None;
        let mut invalid = false;
        if self.inside(row) {
            self.ui.label_in_bounds_styled(label, label_rect, ui::TextAlign::Left, self.theme.text_secondary, self.theme.fonts.small, 0.0);
            if self.read_only {
                let text = format!("{value}{}", options.suffix);
                self.ui.label_in_bounds_styled(&text, input, ui::TextAlign::Left, self.theme.text_muted, self.theme.fonts.small, 4.0);
            } else {
                let result = self.ui.float_input(id, value, options, input);
                invalid = result.invalid;
                if result.changed {
                    changed = Some((result.value, self.field_gesture != Some(id)));
                    self.field_gesture = Some(id);
                }
                if result.committed {
                    self.field_gesture = None;
                } else if self.field_gesture == Some(id) && (result.scrubbing || self.ui.is_focused(id)) {
                    self.gesture_live = true;
                }
            }
        } else if !self.read_only {
            if let Some(start_value) = self.ui.cancel_scrub_on_escape(id) {
                if (start_value - value).abs() > f32::EPSILON {
                    changed = Some((start_value, self.field_gesture != Some(id)));
                }
                self.field_gesture = None;
            }
        }
        if activated && !self.read_only {
            self.ui.focus_text_input(id, &value.to_string());
        }
        let editing = !self.read_only && self.ui.is_focused(id);
        if editing || (at_cursor && self.ui.focused_widget().is_none()) {
            let live_value = self
                .ui
                .focused_edit_text(id)
                .map(str::to_string)
                .unwrap_or_else(|| format!("{value}{}", options.suffix));
            let state_text = if editing {
                format!("{} · editing", self.section)
            } else {
                self.section.clone()
            };
            self.ui.set_focused_control(
                FocusedControl::new("Conductor", label, AccessibleRole::Spinbutton)
                    .with_value(live_value)
                    .with_invalid(invalid)
                    .with_disabled(self.read_only)
                    .with_state(state_text),
            );
        }
        self.ring(row, at_cursor);
        changed
    }

    fn split(&self, row: Rect) -> (Rect, Rect) {
        let label_width = LABEL_WIDTH.min(row.width * 0.45);
        (
            Rect::new(row.x, row.y, label_width, row.height),
            Rect::new(row.x + label_width, row.y, (row.width - label_width).max(0.0), row.height),
        )
    }

    /// End the walk: hand back its actions and what the state keeps. A field gesture
    /// whose field was neither drawn live nor still actively scrubbing is closed here.
    pub fn finish(mut self, actions: &mut Vec<ConductorAction>) -> WalkEnd {
        self.ui.pop_clip_rect();
        actions.append(&mut self.actions);
        let read_only = self.read_only;
        let gesture_live = self.gesture_live;
        let field_gesture = self
            .field_gesture
            .filter(|&id| gesture_live || (!read_only && self.ui.is_scrubbing(id)));
        WalkEnd {
            content_height: self.y - self.top + INSET,
            control_count: self.control,
            cursor: self.cursor,
            reveal_top: if self.reveal { self.cursor_top } else { None },
            field_gesture,
        }
    }
}

/// `text` broken at spaces into lines no wider than `width` by `measure`; a single word wider
/// than `width` keeps a line of its own rather than being cut.
pub(crate) fn wrap_to_width(text: &str, width: f32, measure: impl Fn(&str) -> f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    for word in text.split(' ') {
        let candidate = if current.is_empty() { word.to_string() } else { format!("{current} {word}") };
        if current.is_empty() || measure(&candidate) <= width {
            current = candidate;
        } else {
            lines.push(std::mem::replace(&mut current, word.to_string()));
        }
    }
    lines.push(current);
    lines
}

#[cfg(test)]
mod tests {
    use super::wrap_to_width;

    #[test]
    fn a_note_wraps_at_spaces_to_the_width_and_a_long_word_keeps_its_own_line() {
        let measure = |text: &str| text.chars().count() as f32;
        assert_eq!(wrap_to_width("one two three", 7.0, measure), ["one two", "three"]);
        assert_eq!(wrap_to_width("short", 40.0, measure), ["short"]);
        assert_eq!(wrap_to_width("a extraordinarily b", 5.0, measure), ["a", "extraordinarily", "b"]);
    }
}
