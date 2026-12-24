//! Immediate-mode rendering for [`SettingsMenu`](super::SettingsMenu).
//!
//! Renders a window-wide [`UiLayer::Modal`] input-blocking scrim, centers the
//! panel inside `bounds` (UI points, typically `ctx.game_ui_bounds()`), clips
//! the scrollable row body to `layout.body_viewport`, and resolves all visible
//! text live through [`Strings::tr_or`].

use glam::Vec4;
use input::InputSettings;
use ui::{ellipsize, Color, Rect, TextAlign, UIContext, UiLayer};

use crate::localization::Strings;
use crate::menu_panel::MenuStyle;
use crate::user_settings::SettingsManager;

use super::descriptor::SettingsTab;
use super::layout::SettingsLayout;
use super::rows::{build_rows, format_row, format_save_status};
use super::SettingsMenu;

fn to_color(value: Vec4) -> Color {
    Color::new(value.x, value.y, value.z, value.w)
}

fn with_alpha(value: Vec4, alpha: f32) -> Color {
    Color::new(value.x, value.y, value.z, alpha)
}

/// Edge padding of a row's text, and the least gap between its label and its value.
const ROW_TEXT_PADDING: f32 = 8.0;
/// The share of a row a label may keep when label and value cannot both fit whole.
const CROWDED_LABEL_SHARE: f32 = 0.6;

fn fit_text(ui: &UIContext, text: &str, width: f32, font_size: f32) -> String {
    ellipsize(text, width.max(0.0), |candidate| ui.measure_text_styled(candidate, font_size).x)
}

impl SettingsMenu {
    /// Draw the Settings Menu overlay centered in `bounds` (UI points).
    /// No-op when closed.
    pub fn draw(
        &self,
        ui: &mut UIContext,
        bounds: Rect,
        style: &MenuStyle,
        settings: &SettingsManager,
        players: &InputSettings,
        strings: &Strings,
    ) {
        if !self.open {
            return;
        }
        let rows = build_rows(self.active_tab, &self.descriptor, settings, strings);
        let banner = self.active_banner(settings, strings);
        let layout = SettingsLayout::compute(
            bounds,
            banner.is_some(),
            banner.as_ref().is_some_and(|info| info.action_label.is_some()),
            rows.len(),
        );
        let scroll_offset = layout.clamp_scroll(self.scroll_offset, rows.len());
        let selected_row = if rows.is_empty() {
            0
        } else {
            self.selected_row.min(rows.len() - 1)
        };

        let screen_points = ui.window_size();
        let screen_rect = Rect::new(0.0, 0.0, screen_points.x.max(1.0), screen_points.y.max(1.0));
        ui.begin_overlay_in(UiLayer::Modal, screen_rect);

        let scrim = Color::new(0.0, 0.0, 0.0, 0.62);
        ui.panel_styled(screen_rect, scrim, scrim, 0.0);

        draw_frame(ui, &layout, style, strings);
        draw_tabs(ui, &layout, self.active_tab, style, strings);

        if let (Some(banner_rect), Some(banner_info)) = (layout.banner_rect, banner.as_ref()) {
            draw_banner(ui, banner_rect, layout.banner_action_rect, banner_info, style, &layout);
        }

        ui.push_clip_rect(layout.body_viewport);
        let capturing_action = self.capturing_action();
        for (index, &row) in rows.iter().enumerate() {
            let row_rect = layout.row_rect(index, scroll_offset);
            let visible = row_rect.y + row_rect.height >= layout.body_viewport.y
                && row_rect.y <= layout.body_viewport.y + layout.body_viewport.height;
            // Scrolling with the pointer can put the keyboard selection offscreen.
            if !(visible || cfg!(feature = "player-menu") && index == selected_row) {
                continue;
            }
            let display = format_row(
                row,
                &self.descriptor,
                settings,
                players,
                strings,
                self.selected_player,
                capturing_action,
            );
            #[cfg(feature = "player-menu")]
            if index == selected_row {
                let title = strings.tr_or(self.active_tab.title_key(), self.active_tab.title_default());
                let mut selection = display.label.clone();
                for detail in [
                    Some(display.value.as_str()),
                    banner.as_ref().map(|banner| banner.text.as_str()),
                    banner.as_ref().and_then(|banner| banner.action_label.as_deref()),
                ].into_iter().flatten().filter(|text| !text.is_empty()) {
                    selection.push_str(". ");
                    selection.push_str(detail);
                }
                ui.set_menu_selection(title, &selection);
            }
            if !visible {
                continue;
            }
            draw_row(
                ui,
                &layout,
                row_rect,
                &display,
                index == selected_row,
                style,
            );
        }
        ui.pop_clip_rect();

        if let Some(track) = layout.scrollbar_track {
            let track_color = with_alpha(style.dim, 0.25);
            ui.panel_styled(track, track_color, track_color, 0.0);
            if let Some(thumb) = layout.scrollbar_thumb(scroll_offset, rows.len()) {
                let thumb_color = with_alpha(style.accent, 0.75);
                ui.panel_styled(thumb, thumb_color, thumb_color, 0.0);
            }
        }

        draw_footer(ui, &layout, style, settings, strings);
        ui.end_overlay();
    }
}

fn draw_frame(ui: &mut UIContext, layout: &SettingsLayout, style: &MenuStyle, strings: &Strings) {
    let panel = layout.panel;
    ui.panel_styled(panel, to_color(style.background), to_color(style.border), 2.0);

    let tick_len = if layout.compact { 8.0 } else { 14.0 };
    for corner_x in [panel.x + 4.0, panel.x + panel.width - 4.0 - tick_len] {
        for corner_y in [panel.y + 4.0, panel.y + panel.height - 7.0] {
            ui.panel_styled(
                Rect::new(corner_x, corner_y, tick_len, 3.0),
                to_color(style.accent),
                to_color(style.accent),
                0.0,
            );
        }
    }

    let title = strings.tr_or("settings.title", "SETTINGS");
    ui.label_in_bounds_styled(
        title,
        layout.title_rect,
        TextAlign::Center,
        to_color(style.accent),
        layout.title_font_size,
        0.0,
    );
}

fn draw_tabs(
    ui: &mut UIContext,
    layout: &SettingsLayout,
    active_tab: SettingsTab,
    style: &MenuStyle,
    strings: &Strings,
) {
    for tab in SettingsTab::ALL {
        let rect = layout.tab_rects[tab.index()];
        let is_active = tab == active_tab;
        let fill = if is_active {
            with_alpha(style.accent, 0.22)
        } else {
            with_alpha(style.dim, 0.12)
        };
        let border = if is_active {
            to_color(style.accent)
        } else {
            with_alpha(style.border, 0.5)
        };
        let text_color = if is_active {
            to_color(style.accent)
        } else {
            to_color(style.dim)
        };
        ui.panel_styled(rect, fill, border, if is_active { 1.5 } else { 1.0 });
        let label = strings.tr_or(tab.title_key(), tab.title_default());
        ui.label_in_bounds_styled(label, rect, TextAlign::Center, text_color, layout.tab_font_size, 2.0);
    }
}

fn draw_banner(
    ui: &mut UIContext,
    banner_rect: Rect,
    action_rect: Option<Rect>,
    banner: &super::ActiveBanner,
    style: &MenuStyle,
    layout: &SettingsLayout,
) {
    let tone = if banner.is_warning {
        Vec4::new(0.95, 0.62, 0.22, 1.0)
    } else {
        style.accent
    };
    ui.panel_styled(banner_rect, with_alpha(tone, 0.16), with_alpha(tone, 0.8), 1.0);

    let text_rect = match action_rect {
        Some(btn) => Rect::new(
            banner_rect.x,
            banner_rect.y,
            (btn.x - banner_rect.x - 6.0).max(20.0),
            banner_rect.height,
        ),
        None => banner_rect,
    };
    let banner_text = fit_text(ui, &banner.text, text_rect.width - 16.0, layout.footer_font_size);
    ui.label_in_bounds_styled(
        &banner_text,
        text_rect,
        TextAlign::Left,
        to_color(tone),
        layout.footer_font_size,
        8.0,
    );

    if let (Some(btn_rect), Some(action_label)) = (action_rect, banner.action_label.as_deref()) {
        ui.panel_styled(btn_rect, with_alpha(tone, 0.28), to_color(tone), 1.0);
        ui.label_in_bounds_styled(
            action_label,
            btn_rect,
            TextAlign::Center,
            to_color(style.text),
            layout.footer_font_size,
            4.0,
        );
    }
}

/// Split a row's width so its label and value never overlap: whole when both fit, otherwise the
/// label keeps up to [`CROWDED_LABEL_SHARE`] and the value is shortened into what is left.
fn fit_label_and_value(
    ui: &UIContext,
    label: &str,
    value: &str,
    row_width: f32,
    font_size: f32,
) -> (String, String) {
    if value.is_empty() {
        return (fit_text(ui, label, row_width - 2.0 * ROW_TEXT_PADDING, font_size), String::new());
    }
    let available = (row_width - 3.0 * ROW_TEXT_PADDING).max(0.0);
    let label_width = ui.measure_text_styled(label, font_size).x;
    let value_width = ui.measure_text_styled(value, font_size).x;
    let label_budget = label_width.min((available - value_width).max(available * CROWDED_LABEL_SHARE));
    let label_text = fit_text(ui, label, label_budget, font_size);
    let value_text = fit_text(ui, value, available - label_budget, font_size);
    (label_text, value_text)
}

fn draw_row(
    ui: &mut UIContext,
    layout: &SettingsLayout,
    row_rect: Rect,
    display: &super::rows::RowDisplay,
    selected: bool,
    style: &MenuStyle,
) {
    if selected {
        let highlight = with_alpha(style.accent, 0.18);
        ui.panel_styled(row_rect, highlight, with_alpha(style.accent, 0.65), 1.0);
    } else {
        let subtle = with_alpha(style.dim, 0.06);
        ui.panel_styled(row_rect, subtle, subtle, 0.0);
    }

    let label_color = if display.read_only {
        to_color(style.dim)
    } else if selected {
        to_color(style.accent)
    } else {
        to_color(style.text)
    };
    let value_color = if display.read_only {
        to_color(style.dim)
    } else if selected {
        to_color(style.accent)
    } else {
        to_color(style.dim)
    };

    let prefix = if selected { "▶ " } else { "  " };
    let label_text = format!("{prefix}{}", display.label);

    if display.is_action {
        ui.label_in_bounds_styled(
            &label_text,
            row_rect,
            TextAlign::Center,
            label_color,
            layout.row_font_size,
            8.0,
        );
        return;
    }

    let slider_track = display.slider_fraction.map(|_| layout.slider_track_rect(row_rect));
    let (label_text, value_text) = match slider_track {
        Some(track) => {
            let label_width = track.x - row_rect.x - 2.0 * ROW_TEXT_PADDING;
            (fit_text(ui, &label_text, label_width, layout.row_font_size), display.value.clone())
        }
        None => fit_label_and_value(ui, &label_text, &display.value, row_rect.width, layout.row_font_size),
    };
    ui.label_in_bounds_styled(
        &label_text,
        row_rect,
        TextAlign::Left,
        label_color,
        layout.row_font_size,
        ROW_TEXT_PADDING,
    );

    if let (Some(fraction), Some(track)) = (display.slider_fraction, slider_track) {
        let track_bg = with_alpha(style.dim, 0.28);
        ui.panel_styled(track, track_bg, with_alpha(style.border, 0.5), 1.0);
        let fill_width = (track.width * fraction.clamp(0.0, 1.0)).max(0.0);
        if fill_width > 0.5 {
            let fill_rect = Rect::new(track.x, track.y, fill_width, track.height);
            let fill_color = if selected {
                to_color(style.accent)
            } else {
                with_alpha(style.accent, 0.7)
            };
            ui.panel_styled(fill_rect, fill_color, fill_color, 0.0);
        }
    }

    if !value_text.is_empty() {
        ui.label_in_bounds_styled(
            &value_text,
            row_rect,
            TextAlign::Right,
            value_color,
            layout.row_font_size,
            8.0,
        );
    }
}

fn draw_footer(
    ui: &mut UIContext,
    layout: &SettingsLayout,
    style: &MenuStyle,
    settings: &SettingsManager,
    strings: &Strings,
) {
    let sep_y = layout.footer_rect.y - 4.0;
    let sep_color = with_alpha(style.border, 0.45);
    ui.panel_styled(
        Rect::new(layout.footer_rect.x, sep_y, layout.footer_rect.width, 1.0),
        sep_color,
        sep_color,
        0.0,
    );

    let status_text = format_save_status(settings.combined_save_status(), strings);
    let status_rect = Rect::new(
        layout.footer_rect.x,
        layout.footer_rect.y,
        (layout.back_button_rect.x - layout.footer_rect.x - 8.0).max(20.0),
        layout.footer_rect.height,
    );
    let footer_text = if layout.compact {
        status_text
    } else {
        let hint = strings.tr_or("settings.footer.hint", "TAB tabs · ESC back");
        format!("{status_text}  |  {hint}")
    };
    let footer_text = fit_text(ui, &footer_text, status_rect.width - 4.0, layout.footer_font_size);
    ui.label_in_bounds_styled(
        &footer_text,
        status_rect,
        TextAlign::Left,
        to_color(style.dim),
        layout.footer_font_size,
        2.0,
    );

    let back_rect = layout.back_button_rect;
    ui.panel_styled(back_rect, with_alpha(style.dim, 0.16), to_color(style.border), 1.0);
    let back_label = strings.tr_or("settings.action.back", "Back");
    ui.label_in_bounds_styled(
        back_label,
        back_rect,
        TextAlign::Center,
        to_color(style.text),
        layout.footer_font_size,
        4.0,
    );
}
