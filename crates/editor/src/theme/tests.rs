//! Theme guards: the WCAG surface ladder and popup border are the spec —
//! tune hexes only with them green — and every pair of roles a user must
//! tell apart at a glance stays apart.

use super::*;

/// Adjacent surfaces on the elevation ladder are distinguishable (≥1.35:1)
/// and elevation gets lighter.
#[test]
fn test_adjacent_surfaces_are_distinguishable() {
    let theme = EditorTheme::default();
    let ladder = [
        ("surface_0/1", theme.surface_0, theme.surface_1),
        ("surface_1/2", theme.surface_1, theme.surface_2),
        ("surface_2/3", theme.surface_2, theme.surface_3),
        ("surface_3/4", theme.surface_3, theme.surface_4),
    ];
    for (name, lower, higher) in ladder {
        let ratio = lower.contrast_ratio(higher);
        assert!(ratio >= 1.35, "{name} contrast {ratio:.3} < 1.35 — surfaces have no edges");
        assert!(higher.luminance() > lower.luminance(), "{name}: elevation must get lighter");
    }
}

/// A toolbar segment reads as one object on the strip, and the live tool's
/// fill reads against the segment it sits in, both at the ladder's 1.35:1.
#[test]
fn test_a_toolbar_segment_and_its_active_cell_read_apart_like_the_ladder() {
    let theme = EditorTheme::default();
    let pairs = [
        ("toolbar_segment/surface_1", theme.toolbar_segment, theme.surface_1),
        ("toolbar_active/toolbar_segment", theme.toolbar_active, theme.toolbar_segment),
    ];
    for (name, fill, under) in pairs {
        let ratio = fill.contrast_ratio(under);
        assert!(ratio >= 1.35, "{name} contrast {ratio:.3} < 1.35");
    }
    assert!(
        theme.toolbar_segment.luminance() > theme.surface_1.luminance(),
        "the segment stands a step above the strip"
    );
}

/// An icon is its button's only label, so its stroke holds WCAG 1.4.11's
/// 3:1 non-text contrast on every fill a strip button can wear: the
/// segment, the live tool or an on toggle, the hover, and the Play and
/// Stop tints.
#[test]
fn test_an_icon_reads_at_three_to_one_on_every_fill_its_button_can_wear() {
    let theme = EditorTheme::default();
    let fills = [
        ("toolbar_segment", theme.toolbar_segment),
        ("toolbar_active", theme.toolbar_active),
        ("toggle_on", theme.toggle_on),
        ("menu_open_highlight", theme.menu_open_highlight),
        ("play_button_bg", theme.play_button_bg),
        ("stop_button_bg", theme.stop_button_bg),
    ];
    for (name, fill) in fills {
        let ratio = theme.icon_stroke.contrast_ratio(fill);
        assert!(ratio >= 3.0, "icon stroke vs {name}: {ratio:.2} < 3.0");
    }
}

/// A popup reads as an object above the panel (≥1.35:1 against the panel
/// body) with a border of at least 3:1 against its own surface (§5.3).
#[test]
fn test_popup_reads_against_panel() {
    let theme = EditorTheme::default();
    let surface = theme.surface_4.contrast_ratio(theme.surface_1);
    assert!(surface >= 1.35, "popup surface vs panel body: {surface:.3}");
    let border = theme.popup_border.contrast_ratio(theme.surface_4);
    assert!(border >= 3.0, "popup border vs popup surface: {border:.3}");
}

/// The focus ring is the loud affordance a field has to carry on its own:
/// it reads at ≥3:1 over every surface it can be drawn above, it is not
/// any of the borders the focused field already swaps between, and the
/// token is what reaches the widget (`ui_theme` is the only path editor
/// colors take into the ui crate).
#[test]
fn test_focus_ring_reads_over_every_surface_and_reaches_the_widget() {
    let theme = EditorTheme::default();
    let surfaces = [
        ("surface_0", theme.surface_0),
        ("surface_1", theme.surface_1),
        ("surface_2", theme.surface_2),
        ("surface_3", theme.surface_3),
        ("surface_4", theme.surface_4),
    ];
    for (name, surface) in surfaces {
        let ratio = theme.focus_ring.contrast_ratio(surface);
        assert!(ratio >= 3.0, "focus ring vs {name}: {ratio:.2} < 3.0");
    }
    assert_ne!(theme.focus_ring, theme.accent_fill, "the ring is not the focused border it surrounds");
    assert_ne!(theme.focus_ring, theme.border_subtle, "the ring is not the resting border");
    assert_ne!(theme.focus_ring, theme.error_red, "the ring is not the invalid border");
    assert_eq!(
        theme.ui_theme().text_input.focus_ring,
        theme.focus_ring,
        "the widget draws the ring the theme names"
    );
}

/// Viewport selection outlines are DERIVED from theme tokens, not
/// hardcoded by the panel: secondary dims the primary but keeps its alpha,
/// hovered multiplies the primary's alpha, and none of them collides with
/// the collider overlay's selected colour so both overlays read at once.
#[test]
fn test_selection_outline_derivation_contract() {
    let theme = EditorTheme::default();
    let colors = theme.selection_outline_colors();
    assert_ne!(colors.primary, colors.secondary);
    assert_ne!(colors.primary, colors.hovered);
    assert_ne!(colors.secondary, colors.hovered);
    assert_eq!(colors.secondary.a, colors.primary.a, "secondary keeps the primary's alpha");
    assert!((colors.hovered.a - colors.primary.a * 0.4).abs() < 1e-6, "hovered is the primary at 0.4 alpha");
    assert_ne!(theme.selection_outline, theme.collider_selected);
}

/// Hierarchy row fills are derived the same way: the primary row reads
/// apart from the other selected rows (secondary = primary at half alpha),
/// its accent bar is the viewport selection colour so the two panels agree
/// on "selected", and a secondary row is not a hovered row.
#[test]
fn test_selection_row_fill_derivation_contract() {
    let theme = EditorTheme::default();
    let fills = theme.selection_row_fills();
    assert_ne!(fills.primary, fills.secondary);
    assert_ne!(fills.accent, fills.primary);
    assert_ne!(fills.accent, fills.secondary);
    assert!((fills.secondary.a - fills.primary.a * 0.5).abs() < 1e-6, "secondary is the primary at half alpha");
    assert_eq!(fills.accent, theme.selection_outline);
    assert_ne!(fills.secondary, theme.hover_fill, "a secondary row is not a hovered row");
}

/// Every pair of roles an editor user tells apart at a glance: the two
/// accents, the three play-state viewport borders, hover states against
/// their base, the three collider overlay states, and a disabled button
/// against a held one (§5.8).
#[test]
fn test_roles_that_must_read_apart_do() {
    let theme = EditorTheme::default();
    let ui_theme = theme.ui_theme();
    let pairs = [
        ("accent_fill/accent_cyan", theme.accent_fill, theme.accent_cyan),
        ("border_editing/border_playing", theme.border_editing, theme.border_playing),
        ("border_playing/border_paused", theme.border_playing, theme.border_paused),
        ("border_editing/border_paused", theme.border_editing, theme.border_paused),
        ("gizmo_x/hover", theme.gizmo_x, theme.gizmo_x_hover),
        ("gizmo_y/hover", theme.gizmo_y, theme.gizmo_y_hover),
        ("gizmo_scale_handle/hover", theme.gizmo_scale_handle, theme.gizmo_scale_handle_hover),
        ("selection_fill/hover_fill", theme.selection_fill, theme.hover_fill),
        ("collider_outline/sensor", theme.collider_outline, theme.collider_sensor),
        ("collider_outline/selected", theme.collider_outline, theme.collider_selected),
        ("collider_sensor/selected", theme.collider_sensor, theme.collider_selected),
        ("button/hovered", ui_theme.button.background, ui_theme.button.background_hovered),
        ("button disabled/pressed", ui_theme.button.background_disabled, ui_theme.button.background_pressed),
    ];
    for (name, a, b) in pairs {
        assert_ne!(a, b, "{name} must be visually distinct");
    }
}

/// Helper to composite color `c` over `base` with `base + (c - base) * c.a`.
fn composite_over(c: Color, base: Color) -> Color {
    Color::new(
        base.r + (c.r - base.r) * c.a,
        base.g + (c.g - base.g) * c.a,
        base.b + (c.b - base.b) * c.a,
        1.0,
    )
}

/// (a) The grid's primary line and the collider outline, each composited over surface_0,
/// contrast less against surface_0 than selection_outline does — the accent wins.
#[test]
fn test_grid_and_collider_lines_contrast_less_than_selection_outline() {
    let theme = EditorTheme::default();
    let base = theme.surface_0;

    let grid_comp = composite_over(theme.grid_primary, base);
    let collider_comp = composite_over(theme.collider_outline, base);
    let selection_comp = composite_over(theme.selection_outline, base);

    let grid_contrast = grid_comp.contrast_ratio(base);
    let collider_contrast = collider_comp.contrast_ratio(base);
    let selection_contrast = selection_comp.contrast_ratio(base);

    assert!(
        grid_contrast < selection_contrast,
        "grid primary contrast {grid_contrast:.2} must be less than selection {selection_contrast:.2}"
    );
    assert!(
        collider_contrast < selection_contrast,
        "collider contrast {collider_contrast:.2} must be less than selection {selection_contrast:.2}"
    );
}

/// (b) game_frame reads apart from collider_outline, collider_selected and selection_outline.
#[test]
fn test_game_frame_reads_apart_from_colliders_and_selection() {
    let theme = EditorTheme::default();
    assert_ne!(theme.game_frame, theme.collider_outline);
    assert_ne!(theme.game_frame, theme.collider_selected);
    assert_ne!(theme.game_frame, theme.selection_outline);
}

/// (c) grid_primary and grid_secondary differ and each axis is brighter than the primary line.
#[test]
fn test_grid_primary_and_secondary_differ_and_axes_are_brighter() {
    let theme = EditorTheme::default();
    assert_ne!(theme.grid_primary, theme.grid_secondary);
    assert!(
        theme.grid_axis_x.luminance() > theme.grid_primary.luminance(),
        "X axis luminance must exceed grid primary"
    );
    assert!(
        theme.grid_axis_y.luminance() > theme.grid_primary.luminance(),
        "Y axis luminance must exceed grid primary"
    );
}

/// The status bar's error is text a user must read, so it holds WCAG's 4.5:1 on the bar
/// and on the two lowest surfaces, and it is not the red a red-green colourblind eye loses.
#[test]
fn test_the_status_bars_error_text_reads_at_four_and_a_half_to_one() {
    let theme = EditorTheme::default();
    let surfaces = [
        ("surface_0", theme.surface_0),
        ("surface_1", theme.surface_1),
        ("status_bar_bg", theme.status_bar_bg),
    ];
    for (name, surface) in surfaces {
        let ratio = theme.status_error.contrast_ratio(surface);
        assert!(ratio >= 4.5, "status error vs {name}: {ratio:.2} < 4.5");
    }
    assert_ne!(theme.status_error, theme.error_red);
}

/// Every pairing of text and the fill the editor draws it on holds WCAG's 4.5:1, hints,
/// disabled items and a hovered row included.
#[test]
fn test_every_text_token_reads_at_four_and_a_half_to_one_where_it_is_drawn() {
    let theme = EditorTheme::default();
    let button = theme.ui_theme().button;
    let hovered_row = composite_over(theme.hover_fill, theme.surface_1);
    let secondary_row = composite_over(theme.selection_row_fills().secondary, theme.surface_1);
    let everywhere = [
        ("surface_1", theme.surface_1),
        ("chrome", theme.chrome),
        ("surface_2", theme.surface_2),
        ("field_fill", theme.field_fill),
    ];
    let mut pairs = Vec::new();
    for (name, fill) in everywhere {
        for (token, color) in [
            ("text_primary", theme.text_primary),
            ("text_secondary", theme.text_secondary),
            ("text_muted", theme.text_muted),
            ("shortcut_hint", theme.shortcut_hint),
            ("status_error", theme.status_error),
            ("warn_yellow", theme.warn_yellow),
        ] {
            pairs.push((format!("{token} on {name}"), color, fill));
        }
    }
    for (name, fill) in [
        ("a hovered menu row", theme.menu_open_highlight),
        ("the selected row", theme.selection_fill),
        ("a second selected row", secondary_row),
        ("a hovered row", hovered_row),
        ("the accent fill", theme.accent_fill),
        ("a tooltip", theme.surface_4),
        ("a button", button.background),
        ("a hovered button", button.background_hovered),
        ("a pressed button", button.background_pressed),
    ] {
        pairs.push((format!("text_primary on {name}"), theme.text_primary, fill));
    }
    pairs.push(("shortcut_hint on a hovered menu row".into(), theme.shortcut_hint, theme.menu_open_highlight));
    pairs.push(("text_secondary on a hovered tab".into(), theme.text_secondary, theme.menu_open_highlight));
    pairs.push(("a disabled button's label".into(), button.text_color_disabled, composite_over(button.background_disabled, theme.surface_1)));
    pairs.push(("error_red on surface_1".into(), theme.error_red, theme.surface_1));
    let labels = theme.editable_field_style();
    for color in [labels.axis_x_label, labels.axis_y_label].into_iter().chain(labels.channel_labels) {
        pairs.push(("an axis or channel label on surface_1".into(), color, theme.surface_1));
    }
    for (name, text, fill) in pairs {
        let ratio = text.contrast_ratio(fill);
        assert!(ratio >= 4.5, "{name}: {ratio:.2} < 4.5");
    }
}

/// What shows a control is there, or on, without a word holds 3:1: a field's edge against
/// the panel, an on toggle's ring and the live tool's against their segment, row icons.
#[test]
fn test_control_edges_and_row_icons_read_at_three_to_one() {
    let theme = EditorTheme::default();
    let pairs = [
        ("a field's edge", theme.control_border, theme.surface_1),
        ("an on toggle's ring", theme.text_muted, theme.toolbar_segment),
        ("the live tool's ring", theme.accent_cyan, theme.toolbar_segment),
        ("the active tab's rule", theme.text_muted, theme.chrome),
        ("a row icon", theme.text_secondary, theme.surface_1),
        ("a row icon on the selection", theme.text_secondary, theme.selection_fill),
        ("the focus ring on the frame", theme.focus_ring, theme.chrome),
        ("the selection's accent bar", theme.selection_outline, theme.selection_fill),
    ];
    for (name, mark, under) in pairs {
        let ratio = mark.contrast_ratio(under);
        assert!(ratio >= 3.0, "{name}: {ratio:.2} < 3.0");
    }
}
