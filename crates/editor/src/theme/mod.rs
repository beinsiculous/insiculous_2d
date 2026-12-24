//! Centralized editor theme with design system color tokens.

use ui::Color;

/// Centralized design-system theme for the entire editor.
///
/// Every color used in panels, toolbars, inspector, hierarchy, status bar,
/// gizmos, and grid should reference a field on this struct — never a
/// hardcoded literal.
#[derive(Debug, Clone)]
pub struct EditorTheme {
    // ── Surface elevation ladder ──────────────────────────────────
    // surface_0 (lowest: viewport well) .. surface_4 (floating popups).
    // Adjacent steps hold ≥1.35:1 WCAG contrast — the guard test in
    // theme/tests.rs is the spec; tune values only with it green.
    /// Elevation 0: the viewport well behind everything.
    pub surface_0: Color,
    /// Elevation 1: panel bodies.
    pub surface_1: Color,
    /// Elevation 2: section heads, toolbar segments, tiles, menus.
    pub surface_2: Color,
    /// Elevation 3: buttons and toggles that are on.
    pub surface_3: Color,
    /// Elevation 4: tooltips and badges, over everything else.
    pub surface_4: Color,
    /// The frame around the panels — menu bar, tab strips, status bar — darker than the
    /// panel bodies it holds, so a tab in the body's tone joins its content.
    pub chrome: Color,
    /// The well a value is typed into: darker than every panel, so a field reads as a
    /// hole to fill and never as a button to press.
    pub field_fill: Color,
    /// The quiet edge of fields, buttons and tiles, ≥3:1 on the panel body.
    pub control_border: Color,
    /// Border for floating surfaces — ≥3:1 against surface_4 so popups
    /// read as bounded objects.
    pub popup_border: Color,
    /// Outset ring around the focused text field — ≥3:1 against every
    /// surface on the ladder, so a field reached by Tab is unmistakable.
    /// The border-color swap alone is a cue for someone already typing.
    pub focus_ring: Color,

    // ── Accents ─────────────────────────────────────────────────
    /// The accent as a fill: dark enough that `text_primary` reads on it at 4.5:1. The
    /// live tool, the primary action, a drop target.
    pub accent_fill: Color,
    /// The accent as a line: focus and selection, and nothing else, so cyan on the
    /// screen always answers "where am I".
    pub accent_cyan: Color,

    // ── Borders ─────────────────────────────────────────────────
    /// Hairlines between regions.
    pub border_subtle: Color,

    // ── Text ────────────────────────────────────────────────────
    /// Names, values, headings and anything selected.
    pub text_primary: Color,
    /// Field labels, inactive tabs and icons at rest.
    pub text_secondary: Color,
    /// Hints, counts and disabled text: still text to read, so still ≥4.5:1 on the panel,
    /// the frame and a menu.
    pub text_muted: Color,

    // ── Gizmos ──────────────────────────────────────────────────
    /// X-axis gizmo color (green, horizontal) (`#00ff00`)
    pub gizmo_x: Color,
    /// Y-axis gizmo color (red, vertical) (`#ff0000`)
    pub gizmo_y: Color,
    /// Center/free-move gizmo handle
    pub gizmo_center: Color,
    /// X-axis handle while hovered/dragged
    pub gizmo_x_hover: Color,
    /// Y-axis handle while hovered/dragged
    pub gizmo_y_hover: Color,
    /// Center handle while hovered/dragged
    pub gizmo_center_hover: Color,
    /// Rotation ring
    pub gizmo_ring: Color,
    /// Current-rotation indicator line
    pub gizmo_rotation_indicator: Color,
    /// Scale gizmo box outline
    pub gizmo_scale_outline: Color,
    /// Scale gizmo corner handles
    pub gizmo_scale_handle: Color,
    /// Scale gizmo corner handles while hovered/dragged
    pub gizmo_scale_handle_hover: Color,

    // ── Selection / rows ────────────────────────────────────────
    /// Selected row background (hierarchy, lists)
    pub selection_fill: Color,
    /// Hovered row background (hierarchy, lists)
    pub hover_fill: Color,
    /// The live tool's button on the toolbar strip.
    pub toolbar_active: Color,

    // ── Toolbar strip ───────────────────────────────────────────
    /// A view toggle that is on: raised but neutral, so three overlays that are usually
    /// on do not outshout the one live tool.
    pub toggle_on: Color,
    /// Background of a segment of buttons on the toolbar strip: one ladder
    /// step above the strip's `surface_1`, so a group reads as one object.
    pub toolbar_segment: Color,
    /// The strokes of the toolbar strip's icons — the buttons' only labels,
    /// so ≥3:1 on every fill a button can wear (WCAG 1.4.11).
    pub icon_stroke: Color,

    // ── Menu ────────────────────────────────────────────────────
    /// Background highlight behind an open menu title
    pub menu_open_highlight: Color,
    /// Separator lines inside menu dropdowns
    pub menu_separator: Color,
    /// Keyboard shortcut hint text in menus, the toolbar strip's overflow
    /// menu among them (a strip button names its shortcut in its tooltip)
    pub shortcut_hint: Color,

    // ── Inspector field labels ──────────────────────────────────
    /// "X" axis label in Vec2 fields
    pub axis_x_label: Color,
    /// "Y" axis label in Vec2 fields
    pub axis_y_label: Color,
    /// "R", "G", "B", "A" channel labels in color fields
    pub channel_labels: [Color; 4],

    // ── Play state ──────────────────────────────────────────────
    /// Play button / playing border tint (`#00cc44`)
    pub play_green: Color,
    /// Stop button (`#cc3333`)
    pub stop_red: Color,

    // ── Semantic ────────────────────────────────────────────────
    /// Error logs, validation (`#ff4444`)
    pub error_red: Color,
    /// Warning logs (`#ffcc00`)
    pub warn_yellow: Color,
    /// The status bar's error text (`#ffb020`, amber): read at ≥ 4.5:1 on the bar and the
    /// panels by a red-green colourblind eye that sees `error_red` there as dark, and
    /// never told from a message by colour alone — the bar prefixes "Error: ".
    pub status_error: Color,

    // ── Play control button backgrounds ─────────────────────────
    /// Dark green tint behind play/resume button
    pub play_button_bg: Color,
    /// Dark red tint behind stop button
    pub stop_button_bg: Color,

    // ── Separator ───────────────────────────────────────────────
    /// Thin separator lines between toolbar sections
    pub separator: Color,

    // ── Grid ────────────────────────────────────────────────────
    /// Primary grid line color
    pub grid_primary: Color,
    /// Secondary (subdivision) grid line color
    pub grid_secondary: Color,
    /// Grid X-axis color (red)
    pub grid_axis_x: Color,
    /// Grid Y-axis color (green)
    pub grid_axis_y: Color,

    // ── Status bar ──────────────────────────────────────────────
    /// Status bar background: the frame's tone
    pub status_bar_bg: Color,

    // ── Play-state viewport borders ─────────────────────────────
    /// Viewport border tint while editing
    pub border_editing: Color,
    /// Viewport border tint while playing
    pub border_playing: Color,
    /// Viewport border tint while paused
    pub border_paused: Color,

    // ── Collider overlay ────────────────────────────────────────
    /// Solid (non-sensor) collider outlines in the scene view
    pub collider_outline: Color,
    /// Sensor (trigger-only) collider outlines
    pub collider_sensor: Color,
    /// Collider outline on selected entities
    pub collider_selected: Color,

    // ── Game-frame overlay ──────────────────────────────────────
    /// Configured camera bounds overlay rect in the scene view
    pub game_frame: Color,

    // ── Selection outline ───────────────────────────────────────
    /// Viewport outline of selected entities (primary; secondary and hover
    /// derive from it in `selection_outline_colors()`)
    pub selection_outline: Color,

    // ── Typography ──────────────────────────────────────────────
    /// Font-size tokens — all editor text sizes come from here
    pub fonts: crate::typography::FontSizes,
}

impl Default for EditorTheme {
    fn default() -> Self {
        // The elevation ladder. WCAG contrast is dominated by
        // the +0.05 flare term near black, so honest ≥1.35:1 steps need
        // bigger jumps than classic editor themes use — that is the point:
        // adjacent surfaces must actually be distinguishable.
        let surface_0 = Color::from_hex(0x08090b);
        let surface_1 = Color::from_hex(0x26292e);
        let surface_2 = Color::from_hex(0x393e45);
        let surface_3 = Color::from_hex(0x4c525b);
        let surface_4 = Color::from_hex(0x5f6672);
        let chrome = Color::from_hex(0x17191d);
        // One value for "where am I": the focused field's ring and the selection's
        // outline are the same signal, so the tokens are defined once and cannot
        // drift apart.
        let accent_cyan = Color::from_hex(0x00d9ff);
        let accent_fill = Color::from_hex(0x006f8a);
        let text_primary = Color::from_hex(0xf2f4f7);
        let text_secondary = Color::from_hex(0xc9ced6);
        let text_muted = Color::from_hex(0xa9b0bb);

        Self {
            // Typography
            fonts: crate::typography::FontSizes::default(),

            // Surface elevation ladder
            surface_0,
            surface_1,
            surface_2,
            surface_3,
            surface_4,
            chrome,
            field_fill: Color::from_hex(0x121417),
            control_border: Color::from_hex(0x6f7783),
            popup_border: Color::from_hex(0xc9ced6),
            focus_ring: accent_cyan,

            // Accents
            accent_fill,
            accent_cyan,

            // Borders
            border_subtle: Color::from_hex(0x3a3f47),

            // Text
            text_primary,
            text_secondary,
            text_muted,

            // Gizmos — X red / Y green, the universal DCC convention (the
            // grid origin axes and the gizmo's own defaults agree; these
            // were swapped for a while, caught by the sprint-4 visual pass)
            gizmo_x: Color::new(1.0, 0.0, 0.0, 1.0),
            gizmo_y: Color::new(0.0, 1.0, 0.0, 1.0),
            gizmo_center: Color::new(0.9, 0.9, 0.2, 1.0),
            gizmo_x_hover: Color::new(1.0, 0.4, 0.4, 1.0),
            gizmo_y_hover: Color::new(0.4, 1.0, 0.4, 1.0),
            gizmo_center_hover: Color::new(1.0, 1.0, 0.4, 1.0),
            gizmo_ring: Color::new(0.3, 0.3, 0.9, 1.0),
            gizmo_rotation_indicator: Color::new(0.9, 0.9, 0.9, 1.0),
            gizmo_scale_outline: Color::new(0.6, 0.6, 0.6, 1.0),
            gizmo_scale_handle: Color::new(0.7, 0.7, 0.7, 1.0),
            gizmo_scale_handle_hover: Color::new(0.9, 0.9, 0.4, 1.0),

            // Selection / rows
            selection_fill: Color::from_hex(0x0c4f61),
            hover_fill: text_primary.with_alpha(0.08),
            toolbar_active: accent_fill,

            // Toolbar strip
            toggle_on: surface_3,
            toolbar_segment: surface_2,
            icon_stroke: text_primary,

            // Menu
            menu_open_highlight: surface_3,
            menu_separator: surface_4,
            shortcut_hint: text_secondary,

            // Inspector field labels
            axis_x_label: Color::from_hex(0xff8a80),
            axis_y_label: Color::from_hex(0x7fd88f),
            channel_labels: [
                Color::from_hex(0xff8a80), // R
                Color::from_hex(0x7fd88f), // G
                Color::from_hex(0x8fb4ff), // B
                text_secondary, // A
            ],

            // Play state
            play_green: Color::from_hex(0x00cc44),
            stop_red: Color::from_hex(0xcc3333),

            // Semantic
            error_red: Color::from_hex(0xff6b66),
            warn_yellow: Color::from_hex(0xffcc00),
            status_error: Color::from_hex(0xffb020),

            // Play control button backgrounds
            play_button_bg: Color::from_hex(0x1d5a33),
            stop_button_bg: Color::from_hex(0x7a2b2b),

            // Separator
            separator: surface_4.with_alpha(0.6),

            // Grid
            grid_primary: Color::new(0.4, 0.42, 0.45, 0.28),
            grid_secondary: Color::new(0.4, 0.42, 0.45, 0.10),
            grid_axis_x: Color::new(0.95, 0.4, 0.4, 0.55),
            grid_axis_y: Color::new(0.4, 0.85, 0.45, 0.55),

            // Status bar
            status_bar_bg: chrome,

            // Play-state viewport borders
            border_editing: Color::from_hex(0x3a3f47),
            border_playing: Color::new(0.0, 0.8, 0.27, 0.8),
            border_paused: Color::new(1.0, 0.8, 0.0, 0.8),

            // Collider overlay
            collider_outline: Color::new(0.2, 1.0, 0.4, 0.45),
            collider_sensor: Color::new(0.75, 0.55, 1.0, 0.55),
            collider_selected: Color::new(1.0, 0.85, 0.2, 1.0),

            // Game-frame overlay
            game_frame: Color::new(0.8, 0.8, 0.8, 0.5),

            // The accent itself: the row, the tile and the outline of one selection
            // are one colour, and no collider overlay wears it.
            selection_outline: accent_cyan,
        }
    }
}

impl EditorTheme {
    /// Create `GridColors` from this theme.
    pub fn grid_colors(&self) -> crate::GridColors {
        crate::GridColors {
            primary: self.grid_primary,
            secondary: self.grid_secondary,
            axis_x: self.grid_axis_x,
            axis_y: self.grid_axis_y,
        }
    }

    /// Create `InspectorStyle` from this theme.
    pub fn inspector_style(&self) -> crate::InspectorStyle {
        crate::InspectorStyle {
            label_color: self.text_secondary,
            value_color: self.text_primary,
            header_color: self.text_primary,
            ..Default::default()
        }
    }

    /// Create `EditableFieldStyle` from this theme.
    pub fn editable_field_style(&self) -> crate::EditableFieldStyle {
        crate::EditableFieldStyle {
            label_color: self.text_secondary,
            value_color: self.text_primary,
            muted_color: self.text_muted,
            header_color: self.text_primary,
            axis_x_label: self.axis_x_label,
            axis_y_label: self.axis_y_label,
            channel_labels: self.channel_labels,
            header_fill: self.surface_2,
            slot_bg: self.field_fill,
            slot_border: self.control_border,
            drop_highlight: self.accent_cyan,
            error_color: self.error_red,
            label_font: self.fonts.body,
            header_font: self.fonts.heading,
            axis_font: self.fonts.small,
            channel_font: self.fonts.small,
            ..Default::default()
        }
    }

    /// Derive a `ui::Theme` from this editor theme so generic widgets
    /// (buttons, sliders, inputs) match the editor's palette instead of the
    /// ui crate's stock blue. Injected once at editor startup via
    /// `UIContext::set_theme`.
    pub fn ui_theme(&self) -> ui::Theme {
        let mut theme = ui::Theme::dark();

        theme.button.background = self.surface_3;
        theme.button.background_hovered = self.surface_3.lighten(0.12);
        theme.button.background_pressed = self.surface_3.darken(0.25);
        // Distinct from pressed: a disabled button must not
        // look like a held one — flatten toward the panel body instead.
        theme.button.background_disabled = self.surface_1;
        theme.button.border = self.surface_4;
        theme.button.text_color = self.text_primary;
        theme.button.text_color_disabled = self.text_muted;

        theme.panel.background = self.surface_1;
        theme.panel.border = self.border_subtle;

        theme.slider.track_background = self.surface_3;
        theme.slider.track_fill = self.accent_fill;
        theme.slider.thumb_pressed = self.accent_cyan;

        theme.text.color = self.text_primary;
        theme.text.muted_color = self.text_muted;
        theme.text.font_size = self.fonts.body;
        theme.text.small_font_size = self.fonts.small;
        theme.text.heading_font_size = self.fonts.heading;

        theme.text_input.background = self.field_fill;
        theme.text_input.background_focused = self.field_fill.lighten(0.04);
        theme.text_input.border = self.control_border;
        theme.text_input.border_focused = self.accent_fill;
        theme.text_input.focus_ring = self.focus_ring;
        theme.text_input.border_invalid = self.error_red;
        theme.text_input.text_color = self.text_primary;
        theme.text_input.font_size = self.fonts.body;
        theme.text_input.selection_color = self.accent_fill;
        theme.text_input.cursor_color = self.text_primary;

        // The top of the surface ladder: a tooltip floats above every panel,
        // and its border is the loud one popups use, because the panel has to
        // read as a separate object over whatever it covers.
        theme.tooltip.background = self.surface_4;
        theme.tooltip.border = self.popup_border;
        theme.tooltip.text_color = self.text_primary;
        theme.tooltip.font_size = self.fonts.small;

        theme
    }

    /// Create a `GizmoPalette` from this theme.
    pub fn gizmo_palette(&self) -> crate::gizmo::GizmoPalette {
        crate::gizmo::GizmoPalette {
            x: self.gizmo_x,
            y: self.gizmo_y,
            center: self.gizmo_center,
            x_hover: self.gizmo_x_hover,
            y_hover: self.gizmo_y_hover,
            center_hover: self.gizmo_center_hover,
            ring: self.gizmo_ring,
            rotation_indicator: self.gizmo_rotation_indicator,
            scale_outline: self.gizmo_scale_outline,
            scale_handle: self.gizmo_scale_handle,
            scale_handle_hover: self.gizmo_scale_handle_hover,
        }
    }

    /// Create `ColliderOverlayColors` from this theme.
    pub fn collider_overlay_colors(&self) -> crate::ColliderOverlayColors {
        crate::ColliderOverlayColors {
            solid: self.collider_outline,
            sensor: self.collider_sensor,
            selected: self.collider_selected,
        }
    }

    /// Colors for the viewport selection/hover outlines. Derivation contract:
    /// secondary is the primary dimmed (alpha preserved), hovered is the
    /// primary at 40% of its own alpha (multiplied, so translucent themes
    /// stay proportionally translucent).
    pub fn selection_outline_colors(&self) -> crate::SelectionOutlineColors {
        let primary = self.selection_outline;
        crate::SelectionOutlineColors {
            primary,
            secondary: primary.darken(0.7),
            hovered: primary.with_alpha(primary.a * 0.4),
        }
    }

    /// Fills for selected hierarchy rows. Derivation contract: the
    /// primary row keeps `selection_fill`, every other selected row is the
    /// same fill at half its alpha, and the primary's accent bar is the
    /// viewport's `selection_outline` — one selection color in both places.
    pub fn selection_row_fills(&self) -> crate::SelectionRowFills {
        let primary = self.selection_fill;
        crate::SelectionRowFills {
            primary,
            secondary: primary.with_alpha(primary.a * 0.5),
            accent: self.selection_outline,
        }
    }

    /// Get the viewport border color for a given play state.
    pub fn play_state_border(&self, state: crate::EditorPlayState) -> Color {
        match state {
            crate::EditorPlayState::Editing => self.border_editing,
            crate::EditorPlayState::Playing => self.border_playing,
            crate::EditorPlayState::Paused => self.border_paused,
        }
    }
}

#[cfg(test)]
mod tests;
