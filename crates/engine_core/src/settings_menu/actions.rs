//! Row activation, stepping, control capture, gamepad cycling, and locale
//! switching handlers for [`SettingsMenu`].

use glam::Vec2;
use input::{AxisNeutralMask, GameAction, PlayerId, RebindError, ResetConflict};
use winit::keyboard::KeyCode;

use crate::contexts::GameContext;
use crate::localization::Strings;
use crate::menu_input::MenuInput;
use crate::user_settings::{
    resolve_locale_id, ScreenShakeLevel, SettingsManager, MAX_BLOOM_INTENSITY,
};

use super::layout::SettingsLayout;
use super::rows::{gamepad_options, step_custom_setting, SettingsRow};
use super::{BannerMessage, CapturePhase, SettingsMenu};

const VOLUME_STEP: f32 = 0.05;
const BLOOM_STEP: f32 = 0.05;

impl SettingsMenu {
    pub(super) fn replace_protected_slots(&mut self, ctx: &mut GameContext) {
        ctx.settings.confirm_replace_protected_slots();
        self.banner = Some(BannerMessage {
            text: ctx
                .strings
                .tr_or("settings.banner.replaced", "Authorized replacing protected settings file")
                .to_string(),
            is_warning: false,
        });
    }

    pub(super) fn update_capture(
        &mut self,
        ctx: &mut GameContext,
        layout: &SettingsLayout,
        mouse_pos: Vec2,
        mouse_clicked: bool,
    ) {
        let cancel_requested = ctx.input.is_key_just_pressed(KeyCode::Escape)
            || MenuInput::read_local_start_pressed(ctx.input)
            || (mouse_clicked
                && layout
                    .banner_action_rect
                    .is_some_and(|rect| rect.contains(mouse_pos)));

        if cancel_requested {
            self.capture = CapturePhase::Inactive;
            self.banner = Some(BannerMessage {
                text: ctx
                    .strings
                    .tr_or("settings.controls.capture_canceled", "Rebind canceled")
                    .to_string(),
                is_warning: false,
            });
            return;
        }

        let phase = std::mem::replace(&mut self.capture, CapturePhase::Inactive);
        let (player, action, prefer_analog_triggers, mut neutral_mask) = match phase {
            CapturePhase::Inactive => return,
            CapturePhase::ArmedNextFrame {
                player,
                action,
                prefer_analog_triggers,
                neutral_mask,
            }
            | CapturePhase::Listening {
                player,
                action,
                prefer_analog_triggers,
                neutral_mask,
            } => (player, action, prefer_analog_triggers, neutral_mask),
        };

        let captured = ctx
            .input
            .capture_local_source(&mut neutral_mask, prefer_analog_triggers);
        let Some(captured) = captured else {
            self.capture = CapturePhase::Listening {
                player,
                action,
                prefer_analog_triggers,
                neutral_mask,
            };
            return;
        };

        if let Some(fixed) =
            self.descriptor.fixed_controls.iter().find(|fixed| fixed.source == captured.source)
        {
            self.banner = Some(BannerMessage {
                text: format!(
                    "{} {} {}",
                    captured.source.display_label(),
                    ctx.strings.tr_or("settings.controls.fixed", "is fixed to"),
                    ctx.strings.tr_or(&fixed.label_key, &fixed.default_label)
                ),
                is_warning: true,
            });
            return;
        }

        let required = self.descriptor.required_actions();
        let result = if let Some(pad_id) = captured.pad_id {
            ctx.players.assign_pad_and_rebind_for_actions(
                player,
                pad_id,
                action,
                captured.source,
                &required,
            )
        } else {
            ctx.players.rebind_with_swap(player, action, captured.source)
        };
        match result {
            Ok(outcome) => {
                let action_name = self.action_display_name(action, ctx.strings);
                let source_name = captured.source.display_label();
                let mut message = format!("{action_name} -> {source_name}");
                if let Some((swap_player, swap_action)) = outcome.swapped_with {
                    let swapped_name = self.action_display_name(swap_action, ctx.strings);
                    message.push_str(&format!(
                        " (swapped with P{} {swapped_name})",
                        swap_player.index() + 1
                    ));
                }
                self.banner = Some(BannerMessage {
                    text: message,
                    is_warning: false,
                });
            }
            Err(error) => {
                self.banner = Some(BannerMessage {
                    text: self.format_rebind_error(error, ctx.strings),
                    is_warning: true,
                });
            }
        }
    }

    pub(super) fn step_row(&mut self, row: SettingsRow, delta: i8, ctx: &mut GameContext) -> bool {
        let effective = ctx.settings.effective();
        match row {
            SettingsRow::MasterVolume => {
                let next = quantize_step(effective.master_volume + delta as f32 * VOLUME_STEP);
                ctx.settings.set_master_volume(next);
                false
            }
            SettingsRow::MusicVolume => {
                let next = quantize_step(effective.music_volume + delta as f32 * VOLUME_STEP);
                ctx.settings.set_music_volume(next);
                false
            }
            SettingsRow::SfxVolume => {
                let next = quantize_step(effective.sfx_volume + delta as f32 * VOLUME_STEP);
                ctx.settings.set_sfx_volume(next);
                false
            }
            SettingsRow::BloomIntensity => {
                let next = quantize_step(effective.bloom_intensity + delta as f32 * BLOOM_STEP)
                    .clamp(0.0, MAX_BLOOM_INTENSITY);
                ctx.settings.set_bloom_intensity(next);
                false
            }
            SettingsRow::UseGameOverrides
            | SettingsRow::Muted
            | SettingsRow::BloomEnabled
            | SettingsRow::ScreenShake
            | SettingsRow::PlayerSelect
            | SettingsRow::GamepadSelect
            | SettingsRow::Language
            | SettingsRow::Custom(_) => self.activate_row(row, delta, ctx),
            #[cfg(not(target_arch = "wasm32"))]
            SettingsRow::Fullscreen | SettingsRow::VSync => self.activate_row(row, delta, ctx),
            SettingsRow::ReplaceProtectedFiles
            | SettingsRow::ResetAudio
            | SettingsRow::ResetVisual
            | SettingsRow::PauseReadOnly
            | SettingsRow::ActionRebind(_)
            | SettingsRow::ResetPlayer
            | SettingsRow::ResetAllControls
            | SettingsRow::ResetAllPreferences => false,
        }
    }

    pub(super) fn activate_row(&mut self, row: SettingsRow, delta: i8, ctx: &mut GameContext) -> bool {
        let effective = ctx.settings.effective();
        match row {
            SettingsRow::ReplaceProtectedFiles => {
                self.replace_protected_slots(ctx);
                false
            }
            SettingsRow::UseGameOverrides => {
                ctx.settings
                    .set_use_game_av_overrides(!ctx.settings.uses_game_av_overrides());
                false
            }
            SettingsRow::MasterVolume => {
                let next = quantize_step(effective.master_volume + delta as f32 * VOLUME_STEP);
                ctx.settings.set_master_volume(next);
                false
            }
            SettingsRow::MusicVolume => {
                let next = quantize_step(effective.music_volume + delta as f32 * VOLUME_STEP);
                ctx.settings.set_music_volume(next);
                false
            }
            SettingsRow::SfxVolume => {
                let next = quantize_step(effective.sfx_volume + delta as f32 * VOLUME_STEP);
                ctx.settings.set_sfx_volume(next);
                false
            }
            SettingsRow::Muted => {
                ctx.settings.set_muted(!effective.muted);
                false
            }
            SettingsRow::ResetAudio => {
                ctx.settings.reset_audio();
                self.banner = Some(BannerMessage {
                    text: ctx
                        .strings
                        .tr_or("settings.banner.audio_reset", "Audio settings reset")
                        .to_string(),
                    is_warning: false,
                });
                false
            }
            SettingsRow::BloomEnabled => {
                ctx.settings.set_bloom_enabled(!effective.bloom_enabled);
                false
            }
            SettingsRow::BloomIntensity => {
                let next = quantize_step(effective.bloom_intensity + delta as f32 * BLOOM_STEP)
                    .clamp(0.0, MAX_BLOOM_INTENSITY);
                ctx.settings.set_bloom_intensity(next);
                false
            }
            SettingsRow::ScreenShake => {
                let current_index = ScreenShakeLevel::ALL
                    .iter()
                    .position(|&level| level == effective.screen_shake)
                    .unwrap_or(0);
                let step: isize = if delta < 0 { -1 } else { 1 };
                let next_index =
                    (current_index as isize + step).rem_euclid(ScreenShakeLevel::ALL.len() as isize)
                        as usize;
                ctx.settings.set_screen_shake(ScreenShakeLevel::ALL[next_index]);
                false
            }
            #[cfg(not(target_arch = "wasm32"))]
            SettingsRow::Fullscreen => {
                ctx.settings.set_fullscreen(!effective.fullscreen);
                false
            }
            #[cfg(not(target_arch = "wasm32"))]
            SettingsRow::VSync => {
                ctx.settings.set_vsync(!effective.vsync);
                false
            }
            SettingsRow::ResetVisual => {
                ctx.settings.reset_visual();
                self.banner = Some(BannerMessage {
                    text: ctx
                        .strings
                        .tr_or("settings.banner.visual_reset", "Visual settings reset")
                        .to_string(),
                    is_warning: false,
                });
                false
            }
            SettingsRow::PlayerSelect => {
                let count = self.descriptor.effective_player_count();
                if count > 1 {
                    let step: isize = if delta < 0 { -1 } else { 1 };
                    let next = (self.selected_player.index() as isize + step)
                        .rem_euclid(count as isize) as u8;
                    self.selected_player = PlayerId(next);
                }
                false
            }
            SettingsRow::GamepadSelect => {
                self.cycle_gamepad(delta, ctx);
                false
            }
            SettingsRow::PauseReadOnly => {
                self.banner = Some(BannerMessage {
                    text: ctx
                        .strings
                        .tr_or(
                            "settings.controls.pause_reserved",
                            "Escape and Start are reserved for Pause",
                        )
                        .to_string(),
                    is_warning: false,
                });
                false
            }
            SettingsRow::ActionRebind(index) => {
                if let Some(spec) = self.descriptor.actions.get(index) {
                    self.capture = CapturePhase::ArmedNextFrame {
                        player: self.selected_player,
                        action: spec.action,
                        prefer_analog_triggers: spec.prefer_analog_triggers,
                        neutral_mask: AxisNeutralMask::from_input(ctx.input),
                    };
                    self.banner = None;
                }
                false
            }
            SettingsRow::ResetPlayer => {
                let required = self.descriptor.required_actions();
                let reset = match self.descriptor.default_bindings.get(self.selected_player.index()) {
                    Some(defaults) => ctx.players.reset_player_to(self.selected_player, defaults.clone(), &required),
                    None => ctx.players.reset_player_to_defaults_for_actions(self.selected_player, &required),
                };
                match reset {
                    Ok(_) => {
                        self.banner = Some(BannerMessage {
                            text: format!(
                                "P{} {}",
                                self.selected_player.index() + 1,
                                ctx.strings
                                    .tr_or("settings.controls.player_reset_done", "controls reset")
                            ),
                            is_warning: false,
                        });
                    }
                    Err(ResetConflict { blocked_by, action }) => {
                        let action_name = self.action_display_name(action, ctx.strings);
                        self.banner = Some(BannerMessage {
                            text: format!(
                                "{} P{} ({action_name})",
                                ctx.strings.tr_or(
                                    "settings.controls.reset_blocked",
                                    "Reset blocked by"
                                ),
                                blocked_by.index() + 1
                            ),
                            is_warning: true,
                        });
                    }
                }
                false
            }
            SettingsRow::ResetAllControls => {
                ctx.players.reset_all_to(&self.descriptor.default_bindings);
                self.banner = Some(BannerMessage {
                    text: ctx
                        .strings
                        .tr_or("settings.controls.all_reset_done", "All controls reset to defaults")
                        .to_string(),
                    is_warning: false,
                });
                false
            }
            SettingsRow::Language => self.cycle_language(delta, ctx),
            SettingsRow::Custom(index) => {
                step_custom_setting(&self.descriptor, ctx.settings, index, delta);
                false
            }
            SettingsRow::ResetAllPreferences => {
                let before_locale = ctx.strings.current_locale().to_string();
                ctx.settings.reset_all();
                let resolved_locale = resolve_locale_id(
                    ctx.settings.effective().preferred_locale.as_deref(),
                    ctx.settings.config_default_locale(),
                    ctx.strings,
                );
                let locale_changed = resolved_locale != before_locale;
                if locale_changed {
                    ctx.strings.set_locale(resolved_locale);
                }
                ctx.settings.clear_locale_apply_dirty();
                self.banner = Some(BannerMessage {
                    text: ctx
                        .strings
                        .tr_or("settings.banner.all_reset", "All preferences reset to defaults")
                        .to_string(),
                    is_warning: false,
                });
                locale_changed
            }
        }
    }

    fn cycle_gamepad(&mut self, delta: i8, ctx: &mut GameContext) {
        let connected = ctx.input.gamepads().connected_ids();
        let options = gamepad_options(
            ctx.players,
            &connected,
            self.descriptor.effective_player_count(),
        );
        if options.len() <= 1 {
            return;
        }
        let current = ctx.players.pad_of(self.selected_player);
        let pos = options.iter().position(|&opt| opt == current).unwrap_or(0);
        let step: isize = if delta < 0 { -1 } else { 1 };
        let next_pad = options[(pos as isize + step).rem_euclid(options.len() as isize) as usize];
        let required = self.descriptor.required_actions();
        match ctx
            .players
            .assign_pad_swap_for_actions(self.selected_player, next_pad, &required)
        {
            Ok(Some(swapped)) => {
                let pad_desc = match next_pad {
                    Some(id) => format!("Pad {}", id + 1),
                    None => ctx
                        .strings
                        .tr_or("settings.controls.keyboard_only", "Keyboard Only")
                        .to_string(),
                };
                self.banner = Some(BannerMessage {
                    text: format!(
                        "P{} -> {pad_desc} (swapped with P{})",
                        self.selected_player.index() + 1,
                        swapped.index() + 1
                    ),
                    is_warning: false,
                });
            }
            Ok(None) => {
                self.banner = None;
            }
            Err(error) => {
                self.banner = Some(BannerMessage {
                    text: self.format_rebind_error(error, ctx.strings),
                    is_warning: true,
                });
            }
        }
    }

    fn cycle_language(&mut self, delta: i8, ctx: &mut GameContext) -> bool {
        let locales: Vec<String> = ctx
            .strings
            .available_locales()
            .into_iter()
            .map(|(id, _)| id.to_string())
            .collect();
        if locales.len() <= 1 {
            return false;
        }
        let current = ctx.strings.current_locale();
        let pos = locales.iter().position(|id| id == current).unwrap_or(0);
        let step: isize = if delta < 0 { -1 } else { 1 };
        let next_id =
            locales[(pos as isize + step).rem_euclid(locales.len() as isize) as usize].clone();
        if next_id == current {
            return false;
        }
        ctx.strings.set_locale(next_id.clone());
        ctx.settings.set_preferred_locale(Some(next_id));
        true
    }

    pub(super) fn action_display_name(&self, action: GameAction, strings: &Strings) -> String {
        if let Some(spec) = self.descriptor.actions.iter().find(|entry| entry.action == action) {
            return strings.tr_or(&spec.label_key, &spec.default_label).to_string();
        }
        format!("{action:?}")
    }

    fn format_rebind_error(&self, error: RebindError, strings: &Strings) -> String {
        match error {
            RebindError::ReservedAction | RebindError::ReservedSource => strings
                .tr_or(
                    "settings.controls.pause_reserved",
                    "Escape and Start are reserved for Pause",
                )
                .to_string(),
            RebindError::WouldStrand { player, action } => {
                let action_name = self.action_display_name(action, strings);
                format!(
                    "{} P{} ({action_name})",
                    strings.tr_or("settings.controls.would_strand", "Cannot unbind — would strand"),
                    player.index() + 1
                )
            }
            RebindError::UnknownPlayer => strings
                .tr_or("settings.controls.unknown_player", "Unknown player slot")
                .to_string(),
        }
    }
}

pub(super) fn is_slider_row(row: SettingsRow) -> bool {
    matches!(
        row,
        SettingsRow::MasterVolume
            | SettingsRow::MusicVolume
            | SettingsRow::SfxVolume
            | SettingsRow::BloomIntensity
    )
}

pub(super) fn apply_slider_fraction(
    row: SettingsRow,
    fraction: f32,
    settings: &mut SettingsManager,
) {
    let clamped = fraction.clamp(0.0, 1.0);
    match row {
        SettingsRow::MasterVolume => settings.set_master_volume(quantize_step(clamped)),
        SettingsRow::MusicVolume => settings.set_music_volume(quantize_step(clamped)),
        SettingsRow::SfxVolume => settings.set_sfx_volume(quantize_step(clamped)),
        SettingsRow::BloomIntensity => {
            settings.set_bloom_intensity(quantize_step(clamped * MAX_BLOOM_INTENSITY));
        }
        _ => {}
    }
}

fn quantize_step(value: f32) -> f32 {
    (value * 100.0).round() / 100.0
}
