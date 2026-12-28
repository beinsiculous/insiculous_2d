//! Shared engine-owned Settings Menu UI (`Audio`, `Visual`, `Controls`, `Gameplay`).
//!
//! Embed a [`SettingsMenu`] inside a title screen or use
//! [`PauseMenu::with_settings`](crate::PauseMenu::with_settings) mid-match.
//! Every input path reads local devices only (never Party Room remote players),
//! requests modal input capture while open, and renders inside
//! `ctx.game_ui_bounds()` on [`UiLayer::Modal`].

mod actions;
pub mod descriptor;
pub mod layout;
mod render;
mod rows;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod touch_tests;

pub use descriptor::{
    ActionLabel, CustomSettingKind, CustomSettingOption, CustomSettingSpec, FixedControl, SettingsDescriptor,
    SettingsTab,
};
pub use layout::SettingsLayout;

use input::{AxisNeutralMask, GameAction, PlayerId};
use ui::UiLayer;

use crate::contexts::GameContext;
use crate::localization::Strings;
use crate::menu_input::MenuInput;
use crate::menu_panel::MenuStyle;
use crate::user_settings::{CombinedSaveStatus, LoadStatus, SettingsManager};

use actions::{apply_slider_fraction, is_slider_row};
use rows::{build_rows, has_protected_slot};

/// Result of one [`SettingsMenu::update`] frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SettingsMenuUpdate {
    /// `true` on the frame the player closed the Settings Menu.
    pub closed: bool,
    /// `true` on the frame the player changed the active locale (after
    /// `ctx.strings.set_locale` has already been called so games can
    /// re-register localized achievements on the same frame).
    pub locale_changed: bool,
}

#[derive(Debug, Clone)]
pub(super) enum CapturePhase {
    Inactive,
    ArmedNextFrame {
        player: PlayerId,
        action: GameAction,
        prefer_analog_triggers: bool,
        neutral_mask: AxisNeutralMask,
    },
    Listening {
        player: PlayerId,
        action: GameAction,
        prefer_analog_triggers: bool,
        neutral_mask: AxisNeutralMask,
    },
}

#[derive(Debug, Clone)]
pub(super) struct BannerMessage {
    pub text: String,
    pub is_warning: bool,
}

#[derive(Debug, Clone)]
pub(super) struct ActiveBanner {
    pub text: String,
    pub is_warning: bool,
    pub action_label: Option<String>,
}

/// Interactive, headless-testable Settings Menu shared across games.
#[derive(Debug, Clone)]
pub struct SettingsMenu {
    pub(super) open: bool,
    pub(super) descriptor: SettingsDescriptor,
    pub(super) active_tab: SettingsTab,
    pub(super) selected_row: usize,
    pub(super) scroll_offset: f32,
    pub(super) selected_player: PlayerId,
    pub(super) capture: CapturePhase,
    dragging_slider_row: Option<usize>,
    pub(super) banner: Option<BannerMessage>,
}

impl SettingsMenu {
    /// Create a closed Settings Menu configured by `descriptor`.
    #[must_use]
    pub fn new(descriptor: SettingsDescriptor) -> Self {
        Self {
            open: false,
            descriptor,
            active_tab: SettingsTab::Audio,
            selected_row: 0,
            scroll_offset: 0.0,
            selected_player: PlayerId::P1,
            capture: CapturePhase::Inactive,
            dragging_slider_row: None,
            banner: None,
        }
    }

    /// Whether the Settings Menu is currently open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Whether control rebinding capture is currently armed or listening.
    #[must_use]
    pub fn is_capturing(&self) -> bool {
        !matches!(self.capture, CapturePhase::Inactive)
    }

    /// The currently selected tab.
    #[must_use]
    pub fn active_tab(&self) -> SettingsTab {
        self.active_tab
    }

    /// The descriptor driving this Settings Menu.
    #[must_use]
    pub fn descriptor(&self) -> &SettingsDescriptor {
        &self.descriptor
    }

    /// Open the Settings Menu (starting on Audio, row 0, clearing transient state).
    pub fn open(&mut self) {
        self.open = true;
        self.active_tab = SettingsTab::Audio;
        self.selected_row = 0;
        self.scroll_offset = 0.0;
        self.selected_player = PlayerId::P1;
        self.capture = CapturePhase::Inactive;
        self.dragging_slider_row = None;
        self.banner = None;
    }

    /// Close the Settings Menu and cancel any in-progress capture or drag.
    pub fn close(&mut self) {
        self.open = false;
        self.capture = CapturePhase::Inactive;
        self.dragging_slider_row = None;
        self.banner = None;
    }

    /// Convenience wrapper drawing the menu inside `ctx.game_ui_bounds()`.
    pub fn draw_in_context(&self, ctx: &mut GameContext, style: &MenuStyle) {
        ctx.at_menu_scale(|ctx| {
            let bounds = ctx.game_ui_bounds();
            self.draw(ctx.ui, bounds, style, ctx.settings, ctx.players, ctx.strings);
        });
    }

    /// Advance the Settings Menu state machine by one frame.
    pub fn update(&mut self, ctx: &mut GameContext) -> SettingsMenuUpdate {
        ctx.at_menu_scale(|ctx| self.advance(ctx))
    }

    /// [`Self::update`] for a caller already at the menu scale.
    pub(crate) fn advance(&mut self, ctx: &mut GameContext) -> SettingsMenuUpdate {
        if !self.open {
            return SettingsMenuUpdate::default();
        }
        ctx.request_modal_input_capture();
        let player_count = self.descriptor.effective_player_count();
        ctx.players.ensure_local_players(player_count);
        if self.selected_player.index() >= player_count {
            self.selected_player = PlayerId::P1;
        }

        let rows = build_rows(self.active_tab, &self.descriptor, ctx.settings, ctx.strings);
        if !rows.is_empty() && self.selected_row >= rows.len() {
            self.selected_row = rows.len() - 1;
        }

        let banner = self.active_banner(ctx.settings, ctx.strings);
        let bounds = ctx.game_ui_bounds();
        let layout = SettingsLayout::compute(
            bounds,
            banner.is_some(),
            banner.as_ref().is_some_and(|info| info.action_label.is_some()),
            rows.len(),
        );
        self.scroll_offset = layout.clamp_scroll(self.scroll_offset, rows.len());

        let mouse_pos = ctx.ui.mouse_pos();
        let pointer_allowed = !ctx.ui.is_blocked_above(UiLayer::Modal, mouse_pos);
        let mouse_clicked = pointer_allowed && ctx.ui.mouse_just_pressed();

        if self.is_capturing() {
            self.update_capture(ctx, &layout, mouse_pos, mouse_clicked);
            return SettingsMenuUpdate::default();
        }

        let nav = MenuInput::read_local(ctx.input);
        let start_pressed = MenuInput::read_local_start_pressed(ctx.input);
        if nav.back
            || start_pressed
            || (mouse_clicked && layout.back_button_rect.contains(mouse_pos))
        {
            self.close();
            return SettingsMenuUpdate {
                closed: true,
                locale_changed: false,
            };
        }

        if mouse_clicked
            && has_protected_slot(ctx.settings)
            && layout
                .banner_action_rect
                .is_some_and(|rect| rect.contains(mouse_pos))
        {
            self.replace_protected_slots(ctx);
            return SettingsMenuUpdate::default();
        }

        let tab_delta = MenuInput::read_local_tab_delta(ctx.input);
        if tab_delta != 0 {
            self.switch_tab(self.active_tab.step(tab_delta));
            return SettingsMenuUpdate::default();
        }
        if mouse_clicked {
            if let Some(clicked_tab) = layout.tab_at(mouse_pos) {
                if clicked_tab != self.active_tab {
                    self.switch_tab(clicked_tab);
                    return SettingsMenuUpdate::default();
                }
            }
        }

        if let Some(drag_row) = self.dragging_slider_row {
            if ctx.ui.mouse_down() && pointer_allowed && drag_row < rows.len() {
                let row_rect = layout.row_rect(drag_row, self.scroll_offset);
                let track = layout.slider_track_rect(row_rect);
                let fraction = ((mouse_pos.x - track.x) / track.width.max(1.0)).clamp(0.0, 1.0);
                apply_slider_fraction(rows[drag_row], fraction, ctx.settings);
                return SettingsMenuUpdate::default();
            }
            self.dragging_slider_row = None;
        }

        if pointer_allowed && self.drag_slider_by_finger(ctx, &layout, &rows, mouse_pos) {
            return SettingsMenuUpdate::default();
        }

        if pointer_allowed && layout.body_viewport.contains(mouse_pos) {
            let wheel = ctx.ui.scroll_delta();
            if wheel.abs() > f32::EPSILON {
                self.scroll_offset = layout.clamp_scroll(
                    self.scroll_offset - wheel * layout.row_step(),
                    rows.len(),
                );
            }
        }

        let row_count = rows.len();
        if row_count == 0 {
            return SettingsMenuUpdate::default();
        }

        if nav.up {
            self.selected_row = if self.selected_row == 0 {
                row_count - 1
            } else {
                self.selected_row - 1
            };
            self.scroll_offset =
                layout.ensure_visible(self.selected_row, self.scroll_offset, row_count);
        } else if nav.down {
            self.selected_row = (self.selected_row + 1) % row_count;
            self.scroll_offset =
                layout.ensure_visible(self.selected_row, self.scroll_offset, row_count);
        }

        let mouse_moved = ctx.input.mouse_movement_delta() != (0.0, 0.0);
        if pointer_allowed && mouse_moved {
            if let Some(hovered) = layout.row_at(mouse_pos, self.scroll_offset, row_count) {
                self.selected_row = hovered;
            }
        }

        if mouse_clicked {
            if let Some(clicked_row) = layout.row_at(mouse_pos, self.scroll_offset, row_count) {
                self.selected_row = clicked_row;
                let row = rows[clicked_row];
                let row_rect = layout.row_rect(clicked_row, self.scroll_offset);
                if is_slider_row(row) {
                    let track = layout.slider_track_rect(row_rect);
                    if mouse_pos.x >= track.x - 6.0 && mouse_pos.x <= track.x + track.width + 6.0 {
                        let fraction =
                            ((mouse_pos.x - track.x) / track.width.max(1.0)).clamp(0.0, 1.0);
                        apply_slider_fraction(row, fraction, ctx.settings);
                        self.dragging_slider_row = Some(clicked_row);
                    }
                    return SettingsMenuUpdate::default();
                }
                let locale_changed = self.activate_row(row, 1, ctx);
                return SettingsMenuUpdate {
                    closed: false,
                    locale_changed,
                };
            }
        }

        // Vertical navigation wins on co-edge frames so a rocked D-pad, diagonal key press,
        // or intra-frame stick sweep never mutates the row focus just landed on.
        let horizontal = if nav.up || nav.down {
            0
        } else {
            MenuInput::read_local_horizontal(ctx.input)
        };
        let locale_changed = if horizontal != 0 {
            self.step_row(rows[self.selected_row], horizontal, ctx)
        } else if nav.confirm {
            self.activate_row(rows[self.selected_row], 1, ctx)
        } else {
            false
        };

        SettingsMenuUpdate {
            closed: false,
            locale_changed,
        }
    }

    /// Set the slider under a finger moving along it. A finger presses no button until it
    /// lifts, so it never starts the mouse's drag; one moving up or down is scrolling.
    fn drag_slider_by_finger(
        &mut self,
        ctx: &mut GameContext,
        layout: &SettingsLayout,
        rows: &[rows::SettingsRow],
        position: glam::Vec2,
    ) -> bool {
        let (across, along) = ctx.input.mouse_movement_delta();
        if ctx.input.touches().contacts().is_empty() || across.abs() <= along.abs() {
            return false;
        }
        let Some(index) = layout.row_at(position, self.scroll_offset, rows.len()) else { return false };
        let track = layout.slider_track_rect(layout.row_rect(index, self.scroll_offset));
        if !is_slider_row(rows[index]) || position.x < track.x || position.x > track.x + track.width {
            return false;
        }
        self.selected_row = index;
        apply_slider_fraction(rows[index], (position.x - track.x) / track.width.max(1.0), ctx.settings);
        true
    }

    pub(super) fn capturing_action(&self) -> Option<GameAction> {
        match self.capture {
            CapturePhase::Inactive => None,
            CapturePhase::ArmedNextFrame { action, .. }
            | CapturePhase::Listening { action, .. } => Some(action),
        }
    }

    pub(super) fn active_banner(
        &self,
        settings: &SettingsManager,
        strings: &Strings,
    ) -> Option<ActiveBanner> {
        if let Some(action) = self.capturing_action() {
            let action_name = self.action_display_name(action, strings);
            let prompt = strings.tr_or("settings.controls.capture_prompt", "Press key or button for");
            return Some(ActiveBanner {
                text: format!("{prompt} {action_name}... (ESC / Start)"),
                is_warning: false,
                action_label: Some(strings.tr_or("settings.action.cancel", "Cancel").to_string()),
            });
        }
        if has_protected_slot(settings) {
            let reason = match settings.combined_save_status() {
                CombinedSaveStatus::ProtectedReadOnly(LoadStatus::UnsupportedVersion(version)) => {
                    format!(
                        "{} (v{version})",
                        strings.tr_or(
                            "settings.banner.protected_version",
                            "Settings file from newer version — read-only"
                        )
                    )
                }
                _ => strings
                    .tr_or(
                        "settings.banner.protected_corrupt",
                        "Settings file is unreadable/corrupt — read-only",
                    )
                    .to_string(),
            };
            return Some(ActiveBanner {
                text: reason,
                is_warning: true,
                action_label: Some(
                    strings
                        .tr_or("settings.action.replace_protected", "Reset / Replace File")
                        .to_string(),
                ),
            });
        }
        self.banner.as_ref().map(|msg| ActiveBanner {
            text: msg.text.clone(),
            is_warning: msg.is_warning,
            action_label: None,
        })
    }

    fn switch_tab(&mut self, next: SettingsTab) {
        self.active_tab = next;
        self.selected_row = 0;
        self.scroll_offset = 0.0;
        self.dragging_slider_row = None;
        self.banner = None;
    }
}
