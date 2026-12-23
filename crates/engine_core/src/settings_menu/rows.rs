//! Row catalog and display formatting shared by [`SettingsMenu`](super::SettingsMenu)
//! update handling and rendering.

use input::{is_reserved_action, GameAction, InputSettings, PlayerId};

use crate::localization::Strings;
use crate::user_settings::{
    CombinedSaveStatus, GameSettingValue, LoadStatus, ScreenShakeLevel, SettingsManager,
    MAX_BLOOM_INTENSITY,
};

use super::descriptor::{CustomSettingKind, SettingsDescriptor, SettingsTab};

/// One logical row in the active tab of the Settings Menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SettingsRow {
    ReplaceProtectedFiles,
    UseGameOverrides,
    MasterVolume,
    MusicVolume,
    SfxVolume,
    Muted,
    ResetAudio,
    BloomEnabled,
    BloomIntensity,
    ScreenShake,
    #[cfg(not(target_arch = "wasm32"))]
    Fullscreen,
    #[cfg(not(target_arch = "wasm32"))]
    VSync,
    ResetVisual,
    PlayerSelect,
    GamepadSelect,
    PauseReadOnly,
    ActionRebind(usize),
    ResetPlayer,
    ResetAllControls,
    Language,
    Custom(usize),
    ResetAllPreferences,
}

/// Formatted text and widget hints for rendering one [`SettingsRow`].
#[derive(Debug, Clone)]
pub(super) struct RowDisplay {
    pub label: String,
    pub value: String,
    pub slider_fraction: Option<f32>,
    pub read_only: bool,
    pub is_action: bool,
}

/// Whether any configured persistence slot is currently read-only protected.
#[must_use]
pub(super) fn has_protected_slot(settings: &SettingsManager) -> bool {
    (settings.has_studio_slot() && settings.studio_load_status().is_protected())
        || (settings.has_game_slot() && settings.game_load_status().is_protected())
        || (settings.has_input_slot() && settings.input_load_status().is_protected())
}

/// Build the ordered list of rows for `tab` from live engine capabilities.
#[must_use]
pub(super) fn build_rows(
    tab: SettingsTab,
    descriptor: &SettingsDescriptor,
    settings: &SettingsManager,
    strings: &Strings,
) -> Vec<SettingsRow> {
    let mut rows = Vec::new();
    if has_protected_slot(settings) {
        rows.push(SettingsRow::ReplaceProtectedFiles);
    }
    match tab {
        SettingsTab::Audio => {
            if settings.has_game_slot() && descriptor.allow_game_overrides {
                rows.push(SettingsRow::UseGameOverrides);
            }
            rows.push(SettingsRow::MasterVolume);
            rows.push(SettingsRow::MusicVolume);
            rows.push(SettingsRow::SfxVolume);
            rows.push(SettingsRow::Muted);
            rows.push(SettingsRow::ResetAudio);
        }
        SettingsTab::Visual => {
            if settings.has_game_slot() && descriptor.allow_game_overrides {
                rows.push(SettingsRow::UseGameOverrides);
            }
            if settings.allow_bloom() {
                rows.push(SettingsRow::BloomEnabled);
                rows.push(SettingsRow::BloomIntensity);
            }
            rows.push(SettingsRow::ScreenShake);
            #[cfg(not(target_arch = "wasm32"))]
            if settings.allow_window_settings() {
                rows.push(SettingsRow::Fullscreen);
                rows.push(SettingsRow::VSync);
            }
            rows.push(SettingsRow::ResetVisual);
        }
        SettingsTab::Controls => {
            rows.push(SettingsRow::PlayerSelect);
            rows.push(SettingsRow::GamepadSelect);
            rows.push(SettingsRow::PauseReadOnly);
            for (index, action_label) in descriptor.actions.iter().enumerate() {
                if !is_reserved_action(action_label.action) {
                    rows.push(SettingsRow::ActionRebind(index));
                }
            }
            rows.push(SettingsRow::ResetPlayer);
            rows.push(SettingsRow::ResetAllControls);
        }
        SettingsTab::Gameplay => {
            if strings.available_locales().len() > 1 {
                rows.push(SettingsRow::Language);
            }
            for index in 0..descriptor.custom_settings.len() {
                rows.push(SettingsRow::Custom(index));
            }
            rows.push(SettingsRow::ResetAllPreferences);
        }
    }
    rows
}

/// Build the sorted list of gamepad options for the Controls gamepad selector:
/// `None` (`Keyboard Only`) followed by every connected or currently assigned pad ID.
#[must_use]
pub(super) fn gamepad_options(
    players: &InputSettings,
    connected_pads: &[u32],
    player_count: usize,
) -> Vec<Option<u32>> {
    let mut ids: Vec<u32> = connected_pads.to_vec();
    for slot in 0..player_count.max(players.player_count()) {
        if let Some(pad_id) = players.pad_of(PlayerId(slot as u8)) {
            if !ids.contains(&pad_id) {
                ids.push(pad_id);
            }
        }
    }
    ids.sort_unstable();
    ids.dedup();
    let mut options = Vec::with_capacity(ids.len() + 1);
    options.push(None);
    for id in ids {
        options.push(Some(id));
    }
    options
}

/// Format display strings and slider state for one row.
#[must_use]
pub(super) fn format_row(
    row: SettingsRow,
    descriptor: &SettingsDescriptor,
    settings: &SettingsManager,
    players: &InputSettings,
    strings: &Strings,
    selected_player: PlayerId,
    capturing_action: Option<GameAction>,
) -> RowDisplay {
    let effective = settings.effective();
    let on_text = strings.tr_or("settings.value.on", "On");
    let off_text = strings.tr_or("settings.value.off", "Off");
    let bool_text = |enabled: bool| if enabled { on_text } else { off_text }.to_string();

    match row {
        SettingsRow::ReplaceProtectedFiles => RowDisplay {
            label: strings.tr_or("settings.action.replace_protected", "Reset / Replace File").to_string(),
            value: String::new(),
            slider_fraction: None,
            read_only: false,
            is_action: true,
        },
        SettingsRow::UseGameOverrides => RowDisplay {
            label: strings.tr_or("settings.audio.per_game_overrides", "Per-Game A/V Overrides").to_string(),
            value: bool_text(settings.uses_game_av_overrides()),
            slider_fraction: None,
            read_only: false,
            is_action: false,
        },
        SettingsRow::MasterVolume => RowDisplay {
            label: strings.tr_or("settings.audio.master", "Master Volume").to_string(),
            value: format!("{}%", (effective.master_volume * 100.0).round() as i32),
            slider_fraction: Some(effective.master_volume.clamp(0.0, 1.0)),
            read_only: false,
            is_action: false,
        },
        SettingsRow::MusicVolume => RowDisplay {
            label: strings.tr_or("settings.audio.music", "Music Volume").to_string(),
            value: format!("{}%", (effective.music_volume * 100.0).round() as i32),
            slider_fraction: Some(effective.music_volume.clamp(0.0, 1.0)),
            read_only: false,
            is_action: false,
        },
        SettingsRow::SfxVolume => RowDisplay {
            label: strings.tr_or("settings.audio.sfx", "SFX Volume").to_string(),
            value: format!("{}%", (effective.sfx_volume * 100.0).round() as i32),
            slider_fraction: Some(effective.sfx_volume.clamp(0.0, 1.0)),
            read_only: false,
            is_action: false,
        },
        SettingsRow::Muted => RowDisplay {
            label: strings.tr_or("settings.audio.mute", "Mute All").to_string(),
            value: bool_text(effective.muted),
            slider_fraction: None,
            read_only: false,
            is_action: false,
        },
        SettingsRow::ResetAudio => RowDisplay {
            label: strings.tr_or("settings.audio.reset", "Reset Audio").to_string(),
            value: String::new(),
            slider_fraction: None,
            read_only: false,
            is_action: true,
        },
        SettingsRow::BloomEnabled => RowDisplay {
            label: strings.tr_or("settings.visual.bloom", "Bloom").to_string(),
            value: bool_text(effective.bloom_enabled),
            slider_fraction: None,
            read_only: false,
            is_action: false,
        },
        SettingsRow::BloomIntensity => RowDisplay {
            label: strings.tr_or("settings.visual.bloom_intensity", "Bloom Intensity").to_string(),
            value: format!("{}%", (effective.bloom_intensity * 100.0).round() as i32),
            slider_fraction: Some((effective.bloom_intensity / MAX_BLOOM_INTENSITY).clamp(0.0, 1.0)),
            read_only: false,
            is_action: false,
        },
        SettingsRow::ScreenShake => {
            let shake_text = match effective.screen_shake {
                ScreenShakeLevel::Full => strings.tr_or("settings.visual.shake.full", "Full"),
                ScreenShakeLevel::Reduced => strings.tr_or("settings.visual.shake.reduced", "Reduced"),
                ScreenShakeLevel::Off => strings.tr_or("settings.visual.shake.off", "Off"),
            };
            RowDisplay {
                label: strings.tr_or("settings.visual.screen_shake", "Screen Shake").to_string(),
                value: format!("< {shake_text} >"),
                slider_fraction: None,
                read_only: false,
                is_action: false,
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        SettingsRow::Fullscreen => RowDisplay {
            label: strings.tr_or("settings.visual.fullscreen", "Fullscreen").to_string(),
            value: bool_text(effective.fullscreen),
            slider_fraction: None,
            read_only: false,
            is_action: false,
        },
        #[cfg(not(target_arch = "wasm32"))]
        SettingsRow::VSync => RowDisplay {
            label: strings.tr_or("settings.visual.vsync", "VSync").to_string(),
            value: bool_text(effective.vsync),
            slider_fraction: None,
            read_only: false,
            is_action: false,
        },
        SettingsRow::ResetVisual => RowDisplay {
            label: strings.tr_or("settings.visual.reset", "Reset Visual").to_string(),
            value: String::new(),
            slider_fraction: None,
            read_only: false,
            is_action: true,
        },
        SettingsRow::PlayerSelect => {
            let player_num = selected_player.index() + 1;
            let value = if descriptor.effective_player_count() > 1 {
                format!("< P{player_num} >")
            } else {
                format!("P{player_num}")
            };
            RowDisplay {
                label: strings.tr_or("settings.controls.player", "Player").to_string(),
                value,
                slider_fraction: None,
                read_only: descriptor.effective_player_count() <= 1,
                is_action: false,
            }
        }
        SettingsRow::GamepadSelect => {
            let pad_text = match players.pad_of(selected_player) {
                Some(pad_id) => format!(
                    "{} {}",
                    strings.tr_or("settings.controls.pad_prefix", "Pad"),
                    pad_id + 1
                ),
                None => strings.tr_or("settings.controls.keyboard_only", "Keyboard Only").to_string(),
            };
            RowDisplay {
                label: strings.tr_or("settings.controls.gamepad", "Gamepad").to_string(),
                value: format!("< {pad_text} >"),
                slider_fraction: None,
                read_only: false,
                is_action: false,
            }
        }
        SettingsRow::PauseReadOnly => RowDisplay {
            label: strings.tr_or("settings.controls.pause", "Pause").to_string(),
            value: strings.tr_or("settings.controls.pause_fixed", "Escape / Start").to_string(),
            slider_fraction: None,
            read_only: true,
            is_action: false,
        },
        SettingsRow::ActionRebind(index) => {
            if let Some(spec) = descriptor.actions.get(index) {
                let label = strings.tr_or(&spec.label_key, &spec.default_label).to_string();
                let value = if capturing_action == Some(spec.action) {
                    strings.tr_or("settings.controls.listening_short", "[ Press input... ]").to_string()
                } else {
                    players.action_summary(selected_player, spec.action)
                };
                RowDisplay {
                    label,
                    value,
                    slider_fraction: None,
                    read_only: false,
                    is_action: false,
                }
            } else {
                RowDisplay {
                    label: String::new(),
                    value: String::new(),
                    slider_fraction: None,
                    read_only: true,
                    is_action: false,
                }
            }
        }
        SettingsRow::ResetPlayer => RowDisplay {
            label: format!(
                "{} (P{})",
                strings.tr_or("settings.controls.reset_player", "Reset Player"),
                selected_player.index() + 1
            ),
            value: String::new(),
            slider_fraction: None,
            read_only: false,
            is_action: true,
        },
        SettingsRow::ResetAllControls => RowDisplay {
            label: strings.tr_or("settings.controls.reset_all", "Reset All Controls").to_string(),
            value: String::new(),
            slider_fraction: None,
            read_only: false,
            is_action: true,
        },
        SettingsRow::Language => RowDisplay {
            label: strings.tr_or("settings.gameplay.language", "Language").to_string(),
            value: format!("< {} >", strings.current_display_name()),
            slider_fraction: None,
            read_only: false,
            is_action: false,
        },
        SettingsRow::Custom(index) => format_custom_row(descriptor, settings, strings, index),
        SettingsRow::ResetAllPreferences => RowDisplay {
            label: strings.tr_or("settings.gameplay.reset_all", "Reset All Preferences").to_string(),
            value: String::new(),
            slider_fraction: None,
            read_only: false,
            is_action: true,
        },
    }
}

fn format_custom_row(
    descriptor: &SettingsDescriptor,
    settings: &SettingsManager,
    strings: &Strings,
    index: usize,
) -> RowDisplay {
    let Some(spec) = descriptor.custom_settings.get(index) else {
        return RowDisplay {
            label: String::new(),
            value: String::new(),
            slider_fraction: None,
            read_only: true,
            is_action: false,
        };
    };
    let label = strings.tr_or(&spec.label_key, &spec.default_label).to_string();
    let value = match &spec.kind {
        CustomSettingKind::Toggle { default } => {
            let current = settings.custom_bool(&spec.key, *default);
            if current {
                strings.tr_or("settings.value.on", "On").to_string()
            } else {
                strings.tr_or("settings.value.off", "Off").to_string()
            }
        }
        CustomSettingKind::IntRange { min, max, default, .. } => {
            let current = settings.custom_int(&spec.key, *default).clamp(*min, *max);
            format!("< {current} >")
        }
        CustomSettingKind::Cycle { options, default } => {
            let current = settings.custom_text(&spec.key, default);
            let display = options
                .iter()
                .find(|option| option.value == current)
                .map(|option| strings.tr_or(&option.label_key, &option.default_label).to_string())
                .unwrap_or(current);
            format!("< {display} >")
        }
    };
    RowDisplay {
        label,
        value,
        slider_fraction: None,
        read_only: false,
        is_action: false,
    }
}

/// Format the truthful footer persistence label from [`CombinedSaveStatus`].
#[must_use]
pub(super) fn format_save_status(status: CombinedSaveStatus, strings: &Strings) -> String {
    match status {
        CombinedSaveStatus::Saved => strings.tr_or("settings.status.saved", "Saved").to_string(),
        CombinedSaveStatus::Saving => strings.tr_or("settings.status.saving", "Saving...").to_string(),
        CombinedSaveStatus::SessionOnly => {
            strings.tr_or("settings.status.session_only", "Session only").to_string()
        }
        CombinedSaveStatus::ProtectedReadOnly(LoadStatus::UnsupportedVersion(version)) => format!(
            "{} (v{version})",
            strings.tr_or("settings.status.protected_version", "Read-only — newer file")
        ),
        CombinedSaveStatus::ProtectedReadOnly(LoadStatus::Corrupt) => {
            strings.tr_or("settings.status.protected_corrupt", "Read-only — corrupt file").to_string()
        }
        CombinedSaveStatus::ProtectedReadOnly(_) => {
            strings.tr_or("settings.status.protected", "Read-only (protected)").to_string()
        }
        CombinedSaveStatus::SaveFailed => {
            strings.tr_or("settings.status.save_failed", "Save failed — retrying").to_string()
        }
    }
}

/// Apply one step or toggle to a custom Gameplay setting row.
pub(super) fn step_custom_setting(
    descriptor: &SettingsDescriptor,
    settings: &mut SettingsManager,
    index: usize,
    delta: i8,
) {
    let Some(spec) = descriptor.custom_settings.get(index) else {
        return;
    };
    match &spec.kind {
        CustomSettingKind::Toggle { default } => {
            let current = settings.custom_bool(&spec.key, *default);
            settings.set_custom_value(spec.key.clone(), GameSettingValue::Bool(!current));
        }
        CustomSettingKind::IntRange { min, max, step, default } => {
            let current = settings.custom_int(&spec.key, *default).clamp(*min, *max);
            let step_dir = if delta < 0 { -1 } else { 1 };
            let next = current.saturating_add(step_dir * (*step).max(1)).clamp(*min, *max);
            settings.set_custom_value(spec.key.clone(), GameSettingValue::Int(next));
        }
        CustomSettingKind::Cycle { options, default } => {
            if options.is_empty() {
                return;
            }
            let current = settings.custom_text(&spec.key, default);
            let pos = options.iter().position(|option| option.value == current).unwrap_or(0);
            let step_dir: isize = if delta < 0 { -1 } else { 1 };
            let next_index = (pos as isize + step_dir).rem_euclid(options.len() as isize) as usize;
            settings.set_custom_value(
                spec.key.clone(),
                GameSettingValue::Text(options[next_index].value.clone()),
            );
        }
    }
}
