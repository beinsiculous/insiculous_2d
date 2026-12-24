//! Shared core for text input fields (numeric [`UIContext::float_input`] and
//! free-form [`UIContext::text_input`]).

use crate::context::{TextAlign, UIContext};
use crate::input_state::InputState;
use crate::text_edit::TextEditState;
use crate::{FontHandle, Rect, WidgetId, WidgetState};

const CARET_WIDTH: f32 = 1.0;

/// How far the focus ring's rect sits outside the field's own bounds. The
/// ring is outset so it reads as a ring AROUND the field rather than a
/// second, thicker border.
const FOCUS_RING_OFFSET: f32 = 2.0;

/// Event emitted by the shared `edit_field` shell.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum EditFieldEvent {
    Idle { hovered: bool },
    Editing { text: String, invalid: bool },
    Committed { text: String, untouched: bool },
    Cancelled,
}

/// Apply cursor navigation, deletion, and typed character edits to `state`
/// from the input state. Returns `true` when the buffer text actually changed
/// (insertion or a deletion that removed at least one character); cursor and
/// selection moves leave it `false`.
pub(crate) fn apply_edit_keys(state: &mut TextEditState, input: &InputState) -> bool {
    if input.left_pressed {
        state.move_left(input.shift_down);
    }
    if input.right_pressed {
        state.move_right(input.shift_down);
    }
    if input.home_pressed {
        state.home(input.shift_down);
    }
    if input.end_pressed {
        state.end(input.shift_down);
    }
    let mut mutated = false;
    if input.backspace_pressed {
        let before_len = state.text.len();
        state.backspace();
        mutated |= state.text.len() != before_len;
    }
    if input.delete_pressed {
        let before_len = state.text.len();
        state.delete();
        mutated |= state.text.len() != before_len;
    }
    for character in &input.typed_chars {
        state.insert_char(*character);
        mutated = true;
    }
    mutated
}

/// One frame's inputs to the shell: the widget's interaction result and
/// its focus state before that interaction was applied.
pub(crate) struct EditFieldParams<'a> {
    pub bounds: Rect,
    pub font: Option<FontHandle>,
    pub display_text: &'a str,
    pub result: crate::InteractionResult,
    pub was_focused: bool,
}

impl UIContext {
    /// The face a field draws and measures in: the requested handle when it still
    /// resolves, else the default font. Shared by float_input and text_input.
    pub(crate) fn resolve_font(&self, requested: Option<FontHandle>) -> Option<FontHandle> {
        requested
            .filter(|handle| self.font_manager.get_font(*handle).is_some())
            .or_else(|| self.font_manager.default_font())
    }

    /// The editing shell every text widget shares: click-to-focus (seeded, select-all),
    /// click-to-place-cursor, Escape cancel, Enter/Tab/click-away commit, key edits.
    /// Draws the unfocused box, the editing box, and the cancelled box itself; the
    /// caller draws the committed text (it knows the formatted value) and calls
    /// `note_edit_commit`.
    pub(crate) fn edit_field(
        &mut self,
        id: WidgetId,
        bounds: Rect,
        font: Option<FontHandle>,
        display_text: &str,
        seed_on_focus: impl FnOnce() -> String,
        is_valid: impl Fn(&str) -> bool,
    ) -> EditFieldEvent {
        self.interaction.field_traversal.register(id, bounds);
        let result = self.interact(id, bounds, true);
        let was_focused = self.interaction.is_focused(id);
        let params = EditFieldParams { bounds, font, display_text, result, was_focused };
        self.edit_field_click(id, &params, seed_on_focus);
        self.edit_field_edit_and_draw(id, &params, is_valid)
    }

    /// The click half of the shell: a click on an unfocused field focuses it
    /// with the seeded text selected; a click while editing places the caret.
    /// A field a Tab or Shift-Tab commit handed focus to enters edit mode the
    /// same way, on the frame it claims the pending target.
    /// Runs before any key handling so a widget with its own key semantics
    /// (the float field's Up/Down nudge) sees the field's focus as of THIS
    /// frame's click.
    pub(crate) fn edit_field_click(
        &mut self,
        id: WidgetId,
        params: &EditFieldParams<'_>,
        seed_on_focus: impl FnOnce() -> String,
    ) {
        // A pending traversal is claimed here and only on a frame that is not
        // the committing one: the committing frame's input snapshot holds
        // `tab_pressed` true for its whole duration, so no field that frame
        // draws — before the committing field or after it, forward target or
        // wrap-around — can match. Without that guard the target entered edit
        // mode in the same frame and its own commit branch, which also reads
        // `tab_pressed`, fired on the very key press that scheduled it, so one
        // physical press cascaded through every field drawn after the first.
        // A target hidden behind an overlay opened since the commit stays
        // pending instead of being focused invisibly underneath it.
        let tab_pressed = self.interaction.input().tab_pressed;
        let is_pending_target = self.interaction.field_traversal.is_pending(id);
        let blocked = self
            .interaction
            .is_blocked_for_scope(self.interaction.overlay_scope(), self.to_physical(params.bounds).center());
        let visible = self.interaction.field_traversal.can_focus(params.bounds);
        if is_pending_target && visible && blocked {
            // Still the scheduled target, but an overlay covers it: leave it
            // pending (the aging logic already tolerates this indefinitely),
            // and say so — a target only shields the keyboard while it is
            // reachable soon, or an open popup would deafen every editor
            // shortcut, play controls included, for as long as it stays open.
            self.interaction.field_traversal.note_blocked();
        }
        let traversal = is_pending_target && !tab_pressed && !blocked && visible;
        if traversal || (params.result.clicked && !params.was_focused) {
            if traversal {
                self.interaction.field_traversal.schedule(None);
            }
            // Enter edit mode with the whole value selected — typing replaces it
            self.interaction.set_focus(id);
            let text = seed_on_focus();
            let state = self.interaction.get_state(id);
            state.edit.set_text_select_all(&text);
            state.edit_scroll = 0.0;
            state.edit_buffer_untouched = true;
            return;
        }
        if !params.result.clicked {
            return;
        }
        // Click inside while editing: place the cursor at the click
        let mouse_x = self.mouse_pos().x;
        let padding = self.theme.text_input.padding;
        let font_size = self.theme.text_input.font_size;
        let text = self.interaction.get_state(id).edit.text.clone();
        let widths = self.prefix_widths(&text, font_size, params.font);
        let scroll = self.interaction.get_state(id).edit_scroll;
        let local_x = mouse_x - (params.bounds.x + padding) + scroll;
        self.interaction.get_state(id).edit.cursor_from_click(&widths, local_x);
    }

    /// The keys-and-draw half of the shell: Escape cancels, Enter/Tab/click-away
    /// commit, edits apply, and the field draws in its current state.
    pub(crate) fn edit_field_edit_and_draw(
        &mut self,
        id: WidgetId,
        params: &EditFieldParams<'_>,
        is_valid: impl Fn(&str) -> bool,
    ) -> EditFieldEvent {
        let input = self.interaction.input().clone();
        let mouse_in_bounds = params.bounds.contains(self.to_points(input.mouse_pos));

        if self.interaction.is_focused(id) {
            // Cancel on Escape
            if input.escape_pressed {
                self.interaction.get_state(id).edit_buffer_untouched = false;
                self.interaction.clear_focus();
                self.draw_text_input_box(params.bounds, params.display_text, false, params.font);
                return EditFieldEvent::Cancelled;
            }

            // Commit on Enter, Tab, or a press of either button outside: a right
            // press that opens a context menu must not leave the field holding the
            // keys the menu answers.
            if input.enter_pressed
                || input.tab_pressed
                || ((input.mouse_just_pressed || input.mouse_right_just_pressed) && !mouse_in_bounds)
            {
                let state = self.interaction.get_state(id);
                let text = state.edit.text.clone();
                let untouched = state.edit_buffer_untouched;
                state.edit_buffer_untouched = false;
                self.interaction.clear_focus();
                // Tab keeps going: name the neighbouring field, which a later
                // frame claims (never this one — see `edit_field_click`).
                if input.tab_pressed {
                    let neighbour =
                        self.interaction.field_traversal.neighbour(id, input.shift_down);
                    self.interaction.field_traversal.schedule(neighbour);
                }
                return EditFieldEvent::Committed { text, untouched };
            }

            let state = self.interaction.get_state(id);
            if apply_edit_keys(&mut state.edit, &input) {
                state.edit_buffer_untouched = false;
            }

            let edit = self.interaction.get_state(id).edit.clone();
            let invalid = !is_valid(&edit.text);
            self.draw_text_input_editing_invalid(id, params.bounds, &edit, invalid, params.font);
            return EditFieldEvent::Editing {
                text: edit.text,
                invalid,
            };
        }

        // Not focused — draw display value
        let hovered = params.result.state == WidgetState::Hovered;
        self.draw_text_input_box(params.bounds, params.display_text, hovered, params.font);
        EditFieldEvent::Idle { hovered }
    }

    /// Point widths of every prefix of `text` at `font_size`:
    /// `result[i]` = width of the first `i` chars (so `len + 1` entries).
    /// Used to place the caret, the selection band, and click-to-cursor.
    pub(crate) fn prefix_widths(&self, text: &str, font_size: f32, font: Option<FontHandle>) -> Vec<f32> {
        let mut widths = Vec::with_capacity(text.chars().count() + 1);
        widths.push(0.0);
        let mut end = 0;
        for c in text.chars() {
            end += c.len_utf8();
            widths.push(self.measure_text_with_font(&text[..end], font_size, font).x);
        }
        widths
    }

    /// Draw a focused text input: box, selection band, text, and caret,
    /// clipped to the bounds and scrolled so the caret is always in view. `invalid` adds a
    /// red border while focused. Every measurement uses `font`, the face
    /// the text is drawn in.
    pub(crate) fn draw_text_input_editing_invalid(
        &mut self,
        id: WidgetId,
        bounds: Rect,
        edit: &TextEditState,
        invalid: bool,
        font: Option<FontHandle>,
    ) {
        let style = self.theme.text_input;
        let border = if invalid { style.border_invalid } else { style.border_focused };

        // The focus ring, drawn under the box so the field's own edge stays
        // crisp. It stays up for an invalid buffer too: it says where the
        // keystrokes go, which is exactly when the red border needs it.
        let ring = bounds.expand(FOCUS_RING_OFFSET);
        self.rect_border(
            ring,
            style.focus_ring,
            style.focus_ring_width,
            style.corner_radius + FOCUS_RING_OFFSET,
        );

        self.rect_rounded(bounds, style.background_focused, style.corner_radius);
        self.rect_border(bounds, border, style.border_width, style.corner_radius);

        self.push_clip_rect(bounds);

        let widths = self.prefix_widths(&edit.text, style.font_size, font);
        let caret_offset = widths[edit.cursor.min(widths.len() - 1)];
        let text_width = widths.last().copied().unwrap_or(0.0);
        let room = (bounds.width - 2.0 * style.padding - CARET_WIDTH).max(0.0);
        let state = self.interaction.get_state(id);
        state.edit_scroll = scroll_to_caret(state.edit_scroll, caret_offset, text_width, room);
        let text_origin_x = bounds.x + style.padding - state.edit_scroll;
        // Vertical band for selection/caret: centered, sized from the font
        let band_height = (style.font_size * 1.2).min(bounds.height - 2.0);
        let band_y = bounds.y + (bounds.height - band_height) / 2.0;

        // Selection highlight behind the text
        if let Some((start, end)) = edit.selected_range() {
            let x0 = text_origin_x + widths[start.min(widths.len() - 1)];
            let x1 = text_origin_x + widths[end.min(widths.len() - 1)];
            self.rect(
                Rect::new(x0, band_y, x1 - x0, band_height),
                style.selection_color,
            );
        }

        let mut text_pos = self.text_pos_in_bounds_with_font(
            &edit.text, bounds, TextAlign::Left, style.font_size, style.padding, font,
        );
        text_pos.x = text_origin_x;
        self.draw_text_with_font(font, &edit.text, text_pos, style.text_color, style.font_size);

        // Caret at the cursor position
        let caret_x = text_origin_x + caret_offset;
        self.rect(
            Rect::new(caret_x, band_y, CARET_WIDTH, band_height),
            style.cursor_color,
        );

        self.pop_clip_rect();
    }

    /// Draw a text input box (shared by unfocused and committed states). A value wider
    /// than the box ends in an ellipsis inside it, and its tooltip carries the whole.
    pub(crate) fn draw_text_input_box(&mut self, bounds: Rect, text: &str, highlighted: bool, font: Option<FontHandle>) {
        let style = self.theme.text_input;
        let background = if highlighted { style.background_focused } else { style.background };
        let border = if highlighted { style.border_focused } else { style.border };

        self.rect_rounded(bounds, background, style.corner_radius);
        self.rect_border(bounds, border, style.border_width, style.corner_radius);

        let room = (bounds.width - 2.0 * style.padding).max(0.0);
        let shown = crate::ellipsize(text, room, |candidate| {
            self.measure_text_with_font(candidate, style.font_size, font).x
        });
        let text_pos = self.text_pos_in_bounds_with_font(
            &shown, bounds, TextAlign::Left, style.font_size, style.padding, font,
        );
        self.draw_text_with_font(font, &shown, text_pos, style.text_color, style.font_size);
        if shown != text {
            self.tooltip(bounds, text);
        }
    }
}

/// The scroll that keeps a caret `caret` points into the text inside a field with `room`
/// points for it, moving `scroll` no further than it has to and never past the text's end.
fn scroll_to_caret(scroll: f32, caret: f32, text_width: f32, room: f32) -> f32 {
    let furthest = (text_width - room).max(0.0);
    scroll.min(caret).max(caret - room).clamp(0.0, furthest)
}
