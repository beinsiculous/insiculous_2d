//! String field widgets for the editable inspector: an editable text input
//! plus the read-only string/u32 displays (moved from `editable_inspector.rs`
//! for file size).

use ui::{AccessibleRole, FocusedControl, Rect, UIContext};

use crate::editable_inspector::draw_field_label;
use crate::field_style::{EditResult, EditableFieldStyle, FieldId};
use crate::row_layout::RowLayout;

/// Render an editable string field (label + free-form text input).
///
/// Commits on Enter/Tab/click-away, cancels on Escape — the semantics of
/// `UIContext::text_input`. Returns `Changed` only when the committed text
/// differs from the current value.
pub fn edit_string(
    ui: &mut UIContext,
    id: FieldId,
    label: &str,
    value: &str,
    layout: RowLayout,
    style: &EditableFieldStyle,
) -> EditResult<String> {
    edit_string_validated(ui, id, label, value, layout, style, |_| true)
}

/// [`edit_string`] whose edit buffer draws the ui's invalid border while `is_valid`
/// fails. The check only draws: a commit is returned whatever it says.
pub fn edit_string_validated(
    ui: &mut UIContext,
    id: FieldId,
    label: &str,
    value: &str,
    layout: RowLayout,
    style: &EditableFieldStyle,
    is_valid: impl Fn(&str) -> bool,
) -> EditResult<String> {
    draw_field_label(ui, label, &layout, style);

    // Text input bounds — wider than numeric inputs; strings are longer.
    let input_height = style.field_height();
    let input_bounds = Rect::new(
        layout.control_x,
        layout.pos.y + (style.row_height - input_height) / 2.0,
        layout.clamp_width(style.input_width * 1.6),
        input_height,
    );

    let committed = ui.text_input_validated(id, value, input_bounds, &is_valid);
    if ui.is_focused(id) {
        let live = ui.focused_edit_text(id).unwrap_or(value);
        ui.set_focused_control(
            FocusedControl::new("Inspector", label, AccessibleRole::Textbox)
                .with_value(live)
                .with_invalid(!is_valid(live))
                .with_state("editing"),
        );
    }
    match committed {
        Some(new_value) if new_value != value => EditResult::Changed(new_value),
        _ => EditResult::Unchanged,
    }
}

/// Render a read-only u32 value (for asset handles, etc.).
pub fn display_u32(
    ui: &mut UIContext,
    label: &str,
    value: u32,
    layout: RowLayout,
    style: &EditableFieldStyle,
) {
    display_string(ui, label, &format!("{}", value), layout, style);
}

/// Render a read-only string value (for tags, target names, etc.), the value
/// ellipsized at the panel's right edge.
pub fn display_string(
    ui: &mut UIContext,
    label: &str,
    value: &str,
    layout: RowLayout,
    style: &EditableFieldStyle,
) {
    draw_field_label(ui, label, &layout, style);
    let value_budget = layout.available();
    let shown = crate::row_layout::ellipsize(value, value_budget, |s| {
        ui.measure_text_styled(s, style.label_font).x
    });
    let bounds = Rect::new(layout.control_x, layout.pos.y, value_budget, style.row_height);
    ui.label_in_bounds_styled(&shown, bounds, ui::TextAlign::Left, style.value_color, style.label_font, 0.0);
    if shown != value {
        ui.tooltip(bounds, value);
    }
}
