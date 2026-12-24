//! Composite inspector rows: Vec2 (X/Y pair) and color (RGBA grid).
//!
//! Moved from `editable_inspector.rs` (file size) and rebuilt as single
//! composite widgets: axis/channel badges are measured, slot positions come
//! from [`crate::row_layout::pair_slots`], and every control stays inside
//! the panel's right edge instead of trusting fixed gaps.

use std::ops::RangeInclusive;

use glam::{Vec2, Vec4};
use ui::{Color, Rect, UIContext};

use crate::field_style::{EditResult, EditableFieldStyle, FieldEdit, FieldId};
use crate::row_layout::{pair_slots, PairSlot, RowLayout};

/// Subfield id of the swatch, past the four the channel inputs claim.
const SWATCH_SUBFIELD: usize = 8;

/// Render an editable Vec2 value as one composite row:
/// `label | X [input] Y [input]`, right-bounded by the panel edge.
pub fn edit_vec2(
    ui: &mut UIContext,
    id: FieldId,
    label: &str,
    value: Vec2,
    range: RangeInclusive<f32>,
    layout: RowLayout,
    style: &EditableFieldStyle,
) -> FieldEdit<Vec2> {
    let (min, max) = (*range.start(), *range.end());
    let pos = layout.pos;
    crate::editable_inspector::draw_field_label(ui, label, &layout, style);

    let badge_w = [
        ui.measure_text_styled("X", style.axis_font).x,
        ui.measure_text_styled("Y", style.axis_font).x,
    ];
    let slots = pair_slots(&layout, badge_w, style.input_gap, style.vec2_input_width);

    let input_height = style.field_height();
    let input_y = pos.y + (style.row_height - input_height) / 2.0;
    let opts = ui::FloatFieldOpts::range(min, max)
        .with_step(crate::row_layout::scrub_step(&(min..=max)))
        .with_font(style.numeric_font);

    let mut new_value = value;
    let mut warnings = Vec::new();
    for (axis, (slot, badge, color)) in [
        (slots[0], "X", style.axis_x_label),
        (slots[1], "Y", style.axis_y_label),
    ]
    .into_iter()
    .enumerate()
    {
        let badge_bounds = Rect::new(slot.badge_x, input_y, badge_w[axis], input_height);
        ui.label_in_bounds_styled(badge, badge_bounds, ui::TextAlign::Left, color, style.axis_font, 0.0);
        let bounds = Rect::new(slot.input_x, input_y, slot.input_width, input_height);
        let axis_value = if axis == 0 { value.x } else { value.y };
        let edited = ui.float_input(
            FieldId::new(id.component_index, id.field_index, axis),
            axis_value,
            opts,
            bounds,
        );
        if edited.out_of_range {
            let axis_label = format!("{label} {badge}");
            warnings.push(crate::editable_inspector::out_of_range_warning(
                &axis_label,
                edited.value,
                &opts,
            ));
        }
        if edited.changed {
            if axis == 0 {
                new_value.x = edited.value;
            } else {
                new_value.y = edited.value;
            }
        }
    }

    let result = if new_value != value {
        EditResult::Changed(new_value)
    } else {
        EditResult::Unchanged
    };
    FieldEdit { result, warnings }
}

/// One colour row's frame: what the channel grid edited, the swatch's
/// bounds (where the colour editor anchors), and whether the swatch was
/// clicked this frame.
pub struct ColorRow {
    pub result: EditResult<Vec4>,
    pub swatch: Rect,
    pub swatch_clicked: bool,
}

/// Render an editable color (Vec4) as a preview swatch plus a 2×2 channel
/// grid (R/G over B/A) whose columns share x positions so the grid aligns.
/// The swatch is a button onto the colour editor.
pub fn edit_color(
    ui: &mut UIContext,
    id: FieldId,
    label: &str,
    value: Vec4,
    layout: RowLayout,
    style: &EditableFieldStyle,
) -> ColorRow {
    let y = layout.pos.y;
    crate::editable_inspector::draw_field_label(ui, label, &layout, style);

    // Color preview swatch at the control column.
    let preview_bounds = Rect::new(
        layout.control_x,
        y + (style.row_height - style.color_preview_size) / 2.0,
        style.color_preview_size,
        style.color_preview_size,
    );
    ui.rect_rounded(preview_bounds, Color::new(value.x, value.y, value.z, value.w), 2.0);
    let swatch_clicked = ui
        .interact(
            FieldId::new(id.component_index, id.field_index, SWATCH_SUBFIELD),
            preview_bounds,
            true,
        )
        .clicked;

    // The channel grid occupies the span right of the preview. Column badge
    // widths are the max of the two badges sharing that column, so R/B and
    // G/A line up.
    let grid = RowLayout {
        pos: layout.pos,
        control_x: layout.control_x + style.color_preview_size + style.input_gap,
        right: layout.right,
    };
    let col_badge_w = [
        ui.measure_text_styled("R", style.channel_font)
            .x
            .max(ui.measure_text_styled("B", style.channel_font).x),
        ui.measure_text_styled("G", style.channel_font)
            .x
            .max(ui.measure_text_styled("A", style.channel_font).x),
    ];
    let cols = pair_slots(&grid, col_badge_w, style.color_input_gap, style.color_input_width);

    let row_ys = [y + 2.0, y + 2.0 + style.color_input_height + 4.0];
    let channels: [(&str, f32, usize, PairSlot, f32); 4] = [
        ("R", value.x, 0, cols[0], row_ys[0]),
        ("G", value.y, 1, cols[1], row_ys[0]),
        ("B", value.z, 2, cols[0], row_ys[1]),
        ("A", value.w, 3, cols[1], row_ys[1]),
    ];

    // Channels are a true 0..=1 invariant: typed commits clamp too, and a
    // fine scrub step suits the range.
    let channel_opts =
        ui::FloatFieldOpts::hard(0.0, 1.0).with_step(0.005).with_font(style.numeric_font);

    let mut new_value = value;
    let mut changed = false;
    for (badge, channel_value, subfield, slot, row_y) in channels {
        let badge_bounds = Rect::new(slot.badge_x, row_y, 0.0, style.color_input_height);
        ui.label_in_bounds_styled(badge, badge_bounds, ui::TextAlign::Left, style.channel_labels[subfield], style.channel_font, 0.0);
        let bounds = Rect::new(slot.input_x, row_y, slot.input_width, style.color_input_height);
        let edited = ui.float_input(
            FieldId::new(id.component_index, id.field_index, subfield),
            channel_value,
            channel_opts,
            bounds,
        );
        if edited.changed {
            match subfield {
                0 => new_value.x = edited.value,
                1 => new_value.y = edited.value,
                2 => new_value.z = edited.value,
                _ => new_value.w = edited.value,
            }
            changed = true;
        }
    }

    ColorRow {
        result: if changed {
            EditResult::Changed(new_value)
        } else {
            EditResult::Unchanged
        },
        swatch: preview_bounds,
        swatch_clicked,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::default_layout::INSPECTOR_MIN_WIDTH;
    use crate::layout::PADDING;
    use crate::row_layout::field_row;

    /// The dock lets the inspector shrink this far, so every value has to stay readable
    /// there: a channel shown as "0…" says nothing about the colour. The shipped faces
    /// decide, since the placeholder metrics of a fontless context are narrower.
    #[test]
    fn test_pairs_and_colour_channels_show_whole_values_at_the_inspectors_minimum_width() {
        for scale in [1.0, 1.5] {
            let mut ui = UIContext::new();
            let regular = ui.load_font(crate::fonts::EDITOR_FONT_REGULAR).expect("the shipped face");
            let mono = ui.load_font(crate::fonts::EDITOR_FONT_MONO).expect("the shipped face");
            ui.set_default_font(regular);
            ui.set_theme(crate::EditorTheme::default().ui_theme());
            ui.set_pixels_per_point(scale);
            let mut style = crate::EditorTheme::default().editable_field_style();
            style.numeric_font = Some(mono);
            let width = INSPECTOR_MIN_WIDTH - 2.0 * PADDING;
            let row = |y: f32| field_row(Vec2::new(PADDING + style.indent, y), PADDING, width, &style);

            ui.begin_frame(&input::InputHandler::new(), Vec2::new(1280.0, 720.0));
            edit_vec2(&mut ui, FieldId::new(0, 0, 0), "Ang. Velocity", Vec2::new(-100.0, -250.5), -500.0..=500.0, row(0.0), &style);
            edit_color(&mut ui, FieldId::new(0, 1, 0), "Color", Vec4::new(0.1, 0.2, 0.3, 0.4), row(40.0), &style);
            ui.end_frame();

            let commands = ui.draw_list().commands();
            for expected in ["Ang. Velocity", "-100.00", "-250.50", "0.10", "0.20", "0.30", "0.40"] {
                assert!(
                    commands.iter().any(|command| matches!(command,
                        ui::DrawCommand::Text { data, .. } if data.text == expected)),
                    "{expected} is drawn whole at scale {scale}"
                );
            }
            for command in commands {
                if let ui::DrawCommand::RectBorder { bounds, .. } = command {
                    let edge = (PADDING + width) * scale;
                    assert!(bounds.right() <= edge + 0.01, "a control ends at {}, past {edge}", bounds.right());
                }
            }
        }
    }
}
