//! Studio-wide and per-game user preferences (`SettingsManager`).
//!
//! Preferences are split into two tiers:
//! - [`StudioSettings`] holds universal audio, visual/accessibility, window, and
//!   preferred-locale settings shared across every game on the machine/browser.
//! - [`GameSettingsOverride`] holds optional sparse per-game A/V overrides plus
//!   verbatim-preserved `custom` JSON entries for game-specific Gameplay rows.
//!
//! Persistence is explicit opt-in via `GameConfig`: when paths are `None`
//! (tests, manifest exports, editor sessions) everything stays in memory.

pub mod io;
mod types;

#[cfg(test)]
mod tests;

pub use types::{
    ApplyDirty, CombinedSaveStatus, EffectiveSettings, GameDirtyFields, GameSettingValue,
    GameSettingsOverride, LoadStatus, ScreenShakeLevel, SlotPersistenceState, StudioDirtyFields,
    StudioSettings, MAX_BLOOM_INTENSITY, SAVE_RETRY_BACKOFF_SECONDS, USER_SETTINGS_VERSION,
    resolve_effective,
};
pub(crate) use types::LoadedSettingsInit;

use types::{sanitize_bloom_intensity, sanitize_volume};

/// Resolve which locale should be active for `preferred_locale` and
/// `config_locale` given the locales loaded in `strings`.
pub(crate) fn resolve_locale_id(
    preferred_locale: Option<&str>,
    config_locale: &str,
    strings: &crate::localization::Strings,
) -> String {
    preferred_locale
        .filter(|preferred| {
            strings
                .available_locales()
                .iter()
                .any(|(locale_id, _)| *locale_id == *preferred)
        })
        .unwrap_or(config_locale)
        .to_string()
}

/// Engine-owned manager holding studio settings, optional per-game overrides,
/// and unified persistence status for studio, game, and input slots.
#[derive(Debug, Clone)]
pub struct SettingsManager {
    pub(crate) studio: StudioSettings,
    pub(crate) game_override: GameSettingsOverride,
    config_default_vsync: bool,
    config_default_locale: String,
    allow_window_settings: bool,
    allow_bloom: bool,
    apply_dirty: ApplyDirty,
    pub(crate) studio_dirty: StudioDirtyFields,
    pub(crate) game_dirty: GameDirtyFields,
    studio_slot: SlotPersistenceState,
    game_slot: SlotPersistenceState,
    input_slot: SlotPersistenceState,
    input_force_replace: bool,
    input_needs_initial_create: bool,
    input_boot_baseline: Option<input::InputSettings>,
    unbacked_input_dirty: bool,
}

impl Default for SettingsManager {
    fn default() -> Self {
        Self::in_memory(true, true, true)
    }
}

impl SettingsManager {
    /// Construct an in-memory manager with no backing paths (tests, editor, manifest export).
    #[must_use]
    pub fn in_memory(
        config_default_vsync: bool,
        allow_window_settings: bool,
        allow_bloom: bool,
    ) -> Self {
        Self {
            studio: StudioSettings::default(),
            game_override: GameSettingsOverride::default(),
            config_default_vsync,
            config_default_locale: crate::localization::FALLBACK_LOCALE.to_string(),
            allow_window_settings,
            allow_bloom,
            apply_dirty: ApplyDirty::default(),
            studio_dirty: StudioDirtyFields::default(),
            game_dirty: GameDirtyFields::default(),
            studio_slot: SlotPersistenceState::new(false, LoadStatus::Clean),
            game_slot: SlotPersistenceState::new(false, LoadStatus::Clean),
            input_slot: SlotPersistenceState::new(false, LoadStatus::Clean),
            input_force_replace: false,
            input_needs_initial_create: false,
            input_boot_baseline: None,
            unbacked_input_dirty: false,
        }
    }

    /// Construct a manager from loaded slot data and statuses.
    pub(crate) fn from_loaded(loaded: LoadedSettingsInit) -> Self {
        Self {
            studio: loaded.studio,
            game_override: loaded.game_override,
            config_default_vsync: loaded.config_default_vsync,
            config_default_locale: loaded.config_default_locale,
            allow_window_settings: loaded.allow_window_settings,
            allow_bloom: loaded.allow_bloom,
            apply_dirty: ApplyDirty::default(),
            studio_dirty: StudioDirtyFields::default(),
            game_dirty: GameDirtyFields::default(),
            studio_slot: SlotPersistenceState::new(loaded.has_studio_slot, loaded.studio_status),
            game_slot: SlotPersistenceState::new(loaded.has_game_slot, loaded.game_status),
            input_slot: SlotPersistenceState::new(loaded.has_input_slot, loaded.input_status),
            input_force_replace: false,
            input_needs_initial_create: false,
            input_boot_baseline: None,
            unbacked_input_dirty: false,
        }
    }

    /// Current resolved, clamped effective settings.
    #[must_use]
    pub fn effective(&self) -> EffectiveSettings {
        resolve_effective(&self.studio, &self.game_override, self.config_default_vsync)
    }

    /// Read-only view of studio-wide settings.
    #[must_use]
    pub fn studio(&self) -> &StudioSettings {
        &self.studio
    }

    /// Read-only view of per-game overrides and custom entries.
    #[must_use]
    pub fn game_override(&self) -> &GameSettingsOverride {
        &self.game_override
    }

    /// Whether a studio settings path is configured.
    #[must_use]
    pub fn has_studio_slot(&self) -> bool {
        self.studio_slot.configured
    }

    /// Whether a per-game settings path is configured.
    #[must_use]
    pub fn has_game_slot(&self) -> bool {
        self.game_slot.configured
    }

    /// Whether an input settings path is configured.
    #[must_use]
    pub fn has_input_slot(&self) -> bool {
        self.input_slot.configured
    }

    /// Default locale configured by the game's [`GameConfig::locale`](crate::GameConfig::locale).
    #[must_use]
    pub fn config_default_locale(&self) -> &str {
        &self.config_default_locale
    }

    pub(crate) fn clear_locale_apply_dirty(&mut self) {
        self.apply_dirty.locale = false;
    }

    /// Whether native window settings (`Fullscreen`, `VSync`) are allowed by the host.
    #[must_use]
    pub fn allow_window_settings(&self) -> bool {
        self.allow_window_settings
    }

    /// Whether bloom tuning is allowed for this game.
    #[must_use]
    pub fn allow_bloom(&self) -> bool {
        self.allow_bloom
    }

    /// Whether per-game audio/visual overrides are currently active.
    #[must_use]
    pub fn uses_game_av_overrides(&self) -> bool {
        self.game_override.has_av_overrides()
    }

    /// Current screen-shake multiplier (`1.0`, `0.5`, or `0.0`).
    #[must_use]
    pub fn screen_shake_multiplier(&self) -> f32 {
        self.effective().screen_shake.multiplier()
    }

    /// Toggle per-game A/V overrides on or off.
    ///
    /// Turning on copies current studio A/V values into the game override slot;
    /// turning off clears A/V overrides while preserving `custom` keys.
    pub fn set_use_game_av_overrides(&mut self, enabled: bool) {
        if enabled == self.uses_game_av_overrides() {
            return;
        }
        if enabled {
            self.game_override.master_volume = Some(sanitize_volume(self.studio.master_volume));
            self.game_override.music_volume = Some(sanitize_volume(self.studio.music_volume));
            self.game_override.sfx_volume = Some(sanitize_volume(self.studio.sfx_volume));
            self.game_override.muted = Some(self.studio.muted);
            self.game_override.bloom_enabled = Some(self.studio.bloom_enabled);
            self.game_override.bloom_intensity = Some(sanitize_bloom_intensity(self.studio.bloom_intensity));
            self.game_override.screen_shake = Some(self.studio.screen_shake);
        } else {
            self.game_override.master_volume = None;
            self.game_override.music_volume = None;
            self.game_override.sfx_volume = None;
            self.game_override.muted = None;
            self.game_override.bloom_enabled = None;
            self.game_override.bloom_intensity = None;
            self.game_override.screen_shake = None;
        }
        self.game_dirty.mark_av();
        self.game_slot.has_pending_write = self.game_slot.configured;
        self.apply_dirty.audio = true;
        self.apply_dirty.bloom = true;
    }

    /// Set master volume (`0.0..=1.0`), routing to per-game overrides when enabled, else studio.
    pub fn set_master_volume(&mut self, volume: f32) {
        let clamped = sanitize_volume(volume);
        if self.uses_game_av_overrides() {
            if self.game_override.master_volume == Some(clamped) {
                return;
            }
            self.game_override.master_volume = Some(clamped);
            self.game_dirty.master_volume = true;
            self.game_slot.has_pending_write = self.game_slot.configured;
        } else {
            if (self.studio.master_volume - clamped).abs() < f32::EPSILON {
                return;
            }
            self.studio.master_volume = clamped;
            self.studio_dirty.master_volume = true;
            self.studio_slot.has_pending_write = self.studio_slot.configured;
        }
        self.apply_dirty.audio = true;
    }

    /// Set music volume (`0.0..=1.0`).
    pub fn set_music_volume(&mut self, volume: f32) {
        let clamped = sanitize_volume(volume);
        if self.uses_game_av_overrides() {
            if self.game_override.music_volume == Some(clamped) {
                return;
            }
            self.game_override.music_volume = Some(clamped);
            self.game_dirty.music_volume = true;
            self.game_slot.has_pending_write = self.game_slot.configured;
        } else {
            if (self.studio.music_volume - clamped).abs() < f32::EPSILON {
                return;
            }
            self.studio.music_volume = clamped;
            self.studio_dirty.music_volume = true;
            self.studio_slot.has_pending_write = self.studio_slot.configured;
        }
        self.apply_dirty.audio = true;
    }

    /// Set sound effects volume (`0.0..=1.0`).
    pub fn set_sfx_volume(&mut self, volume: f32) {
        let clamped = sanitize_volume(volume);
        if self.uses_game_av_overrides() {
            if self.game_override.sfx_volume == Some(clamped) {
                return;
            }
            self.game_override.sfx_volume = Some(clamped);
            self.game_dirty.sfx_volume = true;
            self.game_slot.has_pending_write = self.game_slot.configured;
        } else {
            if (self.studio.sfx_volume - clamped).abs() < f32::EPSILON {
                return;
            }
            self.studio.sfx_volume = clamped;
            self.studio_dirty.sfx_volume = true;
            self.studio_slot.has_pending_write = self.studio_slot.configured;
        }
        self.apply_dirty.audio = true;
    }

    /// Mute or unmute all audio output without altering stored volume levels.
    pub fn set_muted(&mut self, muted: bool) {
        if self.uses_game_av_overrides() {
            if self.game_override.muted == Some(muted) {
                return;
            }
            self.game_override.muted = Some(muted);
            self.game_dirty.muted = true;
            self.game_slot.has_pending_write = self.game_slot.configured;
        } else {
            if self.studio.muted == muted {
                return;
            }
            self.studio.muted = muted;
            self.studio_dirty.muted = true;
            self.studio_slot.has_pending_write = self.studio_slot.configured;
        }
        self.apply_dirty.audio = true;
    }

    /// Enable or disable bloom post-processing.
    pub fn set_bloom_enabled(&mut self, enabled: bool) {
        if self.uses_game_av_overrides() {
            if self.game_override.bloom_enabled == Some(enabled) {
                return;
            }
            self.game_override.bloom_enabled = Some(enabled);
            self.game_dirty.bloom_enabled = true;
            self.game_slot.has_pending_write = self.game_slot.configured;
        } else {
            if self.studio.bloom_enabled == enabled {
                return;
            }
            self.studio.bloom_enabled = enabled;
            self.studio_dirty.bloom_enabled = true;
            self.studio_slot.has_pending_write = self.studio_slot.configured;
        }
        self.apply_dirty.bloom = true;
    }

    /// Set bloom intensity multiplier (`0.0..=1.5`) over the game's authored base.
    pub fn set_bloom_intensity(&mut self, intensity: f32) {
        let clamped = sanitize_bloom_intensity(intensity);
        if self.uses_game_av_overrides() {
            if self.game_override.bloom_intensity == Some(clamped) {
                return;
            }
            self.game_override.bloom_intensity = Some(clamped);
            self.game_dirty.bloom_intensity = true;
            self.game_slot.has_pending_write = self.game_slot.configured;
        } else {
            if (self.studio.bloom_intensity - clamped).abs() < f32::EPSILON {
                return;
            }
            self.studio.bloom_intensity = clamped;
            self.studio_dirty.bloom_intensity = true;
            self.studio_slot.has_pending_write = self.studio_slot.configured;
        }
        self.apply_dirty.bloom = true;
    }

    /// Set screen-shake / reduced-motion level.
    pub fn set_screen_shake(&mut self, level: ScreenShakeLevel) {
        if self.uses_game_av_overrides() {
            if self.game_override.screen_shake == Some(level) {
                return;
            }
            self.game_override.screen_shake = Some(level);
            self.game_dirty.screen_shake = true;
            self.game_slot.has_pending_write = self.game_slot.configured;
        } else {
            if self.studio.screen_shake == level {
                return;
            }
            self.studio.screen_shake = level;
            self.studio_dirty.screen_shake = true;
            self.studio_slot.has_pending_write = self.studio_slot.configured;
        }
    }

    /// Set native studio-only borderless fullscreen preference.
    pub fn set_fullscreen(&mut self, fullscreen: bool) {
        if self.studio.fullscreen == fullscreen {
            return;
        }
        self.studio.fullscreen = fullscreen;
        self.studio_dirty.fullscreen = true;
        self.studio_slot.has_pending_write = self.studio_slot.configured;
        self.apply_dirty.fullscreen = true;
    }

    /// Set native studio-only vsync preference.
    pub fn set_vsync(&mut self, vsync: bool) {
        if self.studio.vsync == Some(vsync) {
            return;
        }
        self.studio.vsync = Some(vsync);
        self.studio_dirty.vsync = true;
        self.studio_slot.has_pending_write = self.studio_slot.configured;
        self.apply_dirty.vsync = true;
    }

    /// Set studio-wide preferred locale id (applied immediately by callers on `ctx.strings`).
    pub fn set_preferred_locale(&mut self, locale: Option<String>) {
        if self.studio.preferred_locale == locale {
            return;
        }
        self.studio.preferred_locale = locale;
        self.studio_dirty.preferred_locale = true;
        self.studio_slot.has_pending_write = self.studio_slot.configured;
    }

    /// Read a typed custom gameplay value from per-game overrides, returning `None` if absent
    /// or stored in an unrecognized newer format.
    #[must_use]
    pub fn custom_value(&self, key: &str) -> Option<GameSettingValue> {
        let raw = self.game_override.custom.get(key)?;
        serde_json::from_value(raw.clone()).ok()
    }

    /// Read a custom boolean gameplay preference, falling back to `default`.
    #[must_use]
    pub fn custom_bool(&self, key: &str, default: bool) -> bool {
        match self.custom_value(key) {
            Some(GameSettingValue::Bool(value)) => value,
            _ => default,
        }
    }

    /// Read a custom integer gameplay preference, falling back to `default`.
    #[must_use]
    pub fn custom_int(&self, key: &str, default: i64) -> i64 {
        match self.custom_value(key) {
            Some(GameSettingValue::Int(value)) => value,
            _ => default,
        }
    }

    /// Read a custom text gameplay preference, falling back to `default`.
    #[must_use]
    pub fn custom_text(&self, key: &str, default: &str) -> String {
        match self.custom_value(key) {
            Some(GameSettingValue::Text(value)) => value,
            _ => default.to_string(),
        }
    }

    /// Store a typed custom gameplay preference under `key`.
    pub fn set_custom_value(&mut self, key: impl Into<String>, value: GameSettingValue) {
        let key = key.into();
        let Ok(encoded) = serde_json::to_value(&value) else {
            return;
        };
        if self.game_override.custom.get(&key) == Some(&encoded) {
            return;
        }
        self.game_override.custom.insert(key.clone(), encoded);
        self.game_dirty.custom_keys.insert(key);
        self.game_slot.has_pending_write = self.game_slot.configured;
    }

    /// Reset audio fields on the active target tier (per-game override if enabled, else studio).
    pub fn reset_audio(&mut self) {
        self.set_master_volume(1.0);
        self.set_music_volume(1.0);
        self.set_sfx_volume(1.0);
        self.set_muted(false);
    }

    /// Reset visual/window fields on the active target tier (fullscreen/vsync always studio).
    pub fn reset_visual(&mut self) {
        self.set_bloom_enabled(true);
        self.set_bloom_intensity(1.0);
        self.set_screen_shake(ScreenShakeLevel::Full);
        if self.studio.fullscreen {
            self.set_fullscreen(false);
        }
        if self.studio.vsync.is_some() {
            self.studio.vsync = None;
            self.studio_dirty.vsync = true;
            self.studio_slot.has_pending_write = self.studio_slot.configured;
            self.apply_dirty.vsync = true;
        }
    }

    /// Reset all studio and per-game preferences to defaults without bypassing
    /// version protection on incompatible files.
    pub fn reset_all(&mut self) {
        let had_preferred_locale = self.studio.preferred_locale.is_some();
        let extra = std::mem::take(&mut self.studio.extra);
        self.studio = StudioSettings {
            extra,
            ..StudioSettings::default()
        };
        self.studio_dirty.mark_all(false);
        self.studio_slot.has_pending_write = self.studio_slot.configured;

        let game_extra = std::mem::take(&mut self.game_override.extra);
        self.game_override = GameSettingsOverride {
            extra: game_extra,
            ..GameSettingsOverride::default()
        };
        self.game_dirty.mark_av();
        self.game_dirty.clear_custom = true;
        self.game_dirty.custom_keys.clear();
        self.game_slot.has_pending_write = self.game_slot.configured;

        self.apply_dirty = ApplyDirty {
            audio: true,
            bloom: true,
            fullscreen: true,
            vsync: true,
            locale: had_preferred_locale,
        };
    }

    /// Explicitly authorize replacing protected (`UnsupportedVersion` / `Corrupt`)
    /// preference slots with the current in-memory defaults/values.
    pub fn confirm_replace_protected_slots(&mut self) {
        if self.studio_slot.load_status.is_protected() {
            self.studio_slot.load_status = LoadStatus::Clean;
            self.studio_slot.retry_after_seconds = 0.0;
            self.studio_dirty.mark_all(true);
            self.studio_slot.has_pending_write = self.studio_slot.configured;
        }
        if self.game_slot.load_status.is_protected() {
            self.game_slot.load_status = LoadStatus::Clean;
            self.game_slot.retry_after_seconds = 0.0;
            self.game_dirty.mark_av();
            self.game_dirty.force_replace = true;
            self.game_slot.has_pending_write = self.game_slot.configured;
        }
        if self.input_slot.load_status.is_protected() {
            self.input_slot.load_status = LoadStatus::Clean;
            self.input_slot.retry_after_seconds = 0.0;
            self.input_force_replace = true;
            self.input_slot.has_pending_write = self.input_slot.configured;
        }
    }

    /// Combined truthful persistence status across studio, game, and input slots.
    #[must_use]
    pub fn combined_save_status(&self) -> CombinedSaveStatus {
        let slots = [self.studio_slot, self.game_slot, self.input_slot];
        if slots.iter().any(|slot| slot.configured && slot.save_failing) {
            return CombinedSaveStatus::SaveFailed;
        }
        for slot in slots {
            if slot.configured && slot.load_status.is_protected() {
                return CombinedSaveStatus::ProtectedReadOnly(slot.load_status);
            }
        }
        let has_unbacked_edits = (!self.studio_slot.configured && self.studio_dirty.any())
            || (!self.game_slot.configured && self.game_dirty.any())
            || (!self.input_slot.configured && self.unbacked_input_dirty);
        let any_configured = slots.iter().any(|slot| slot.configured);
        if !any_configured || has_unbacked_edits || !crate::save_store::is_durable() {
            return CombinedSaveStatus::SessionOnly;
        }
        if slots
            .iter()
            .any(|slot| slot.configured && (slot.has_pending_write || slot.load_status == LoadStatus::Unreadable))
        {
            return CombinedSaveStatus::Saving;
        }
        CombinedSaveStatus::Saved
    }

    #[must_use] pub fn studio_load_status(&self) -> LoadStatus { self.studio_slot.load_status }
    #[must_use] pub fn game_load_status(&self) -> LoadStatus { self.game_slot.load_status }
    #[must_use] pub fn input_load_status(&self) -> LoadStatus { self.input_slot.load_status }
    pub(crate) fn take_apply_dirty(&mut self) -> ApplyDirty { std::mem::take(&mut self.apply_dirty) }
    pub(crate) fn tick_retry_backoffs(&mut self, wall_delta_seconds: f32) {
        self.studio_slot.tick_backoff(wall_delta_seconds);
        self.game_slot.tick_backoff(wall_delta_seconds);
        self.input_slot.tick_backoff(wall_delta_seconds);
    }
    pub(crate) fn studio_slot(&self) -> SlotPersistenceState { self.studio_slot }
    pub(crate) fn game_slot(&self) -> SlotPersistenceState { self.game_slot }
    pub(crate) fn input_slot(&self) -> SlotPersistenceState { self.input_slot }
    pub(crate) fn studio_slot_mut(&mut self) -> &mut SlotPersistenceState { &mut self.studio_slot }
    pub(crate) fn game_slot_mut(&mut self) -> &mut SlotPersistenceState { &mut self.game_slot }
    pub(crate) fn input_slot_mut(&mut self) -> &mut SlotPersistenceState { &mut self.input_slot }
    pub(crate) fn take_input_force_replace(&mut self) -> bool { std::mem::take(&mut self.input_force_replace) }
    pub(crate) fn restore_input_force_replace(&mut self) { self.input_force_replace = true; }
    pub(crate) fn input_needs_initial_create(&self) -> bool { self.input_needs_initial_create }
    pub(crate) fn set_input_needs_initial_create(&mut self, pending: bool) { self.input_needs_initial_create = pending; }
    pub(crate) fn input_boot_baseline(&self) -> Option<&input::InputSettings> { self.input_boot_baseline.as_ref() }
    pub(crate) fn set_input_boot_baseline(&mut self, baseline: Option<input::InputSettings>) { self.input_boot_baseline = baseline; }
    pub(crate) fn mark_unbacked_input_dirty(&mut self) { self.unbacked_input_dirty = true; }
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn has_input_force_replace(&self) -> bool { self.input_force_replace }
    pub(crate) fn has_studio_dirty(&self) -> bool { self.studio_dirty.any() }
    pub(crate) fn has_game_dirty(&self) -> bool { self.game_dirty.any() }
    pub(crate) fn take_studio_dirty(&mut self) -> StudioDirtyFields { std::mem::take(&mut self.studio_dirty) }
    pub(crate) fn restore_studio_dirty(&mut self, dirty: &StudioDirtyFields) {
        self.studio_dirty.merge_from(dirty);
        self.studio_slot.has_pending_write = self.studio_slot.configured && self.studio_dirty.any();
    }
    pub(crate) fn take_game_dirty(&mut self) -> GameDirtyFields { std::mem::take(&mut self.game_dirty) }
    pub(crate) fn restore_game_dirty(&mut self, dirty: &GameDirtyFields) {
        self.game_dirty.merge_from(dirty);
        self.game_slot.has_pending_write = self.game_slot.configured && self.game_dirty.any();
    }
    pub(crate) fn mark_apply_dirty_diff(&mut self, before: &EffectiveSettings, after: &EffectiveSettings, include_window: bool) {
        self.apply_dirty.mark_effective_diff(before, after, include_window);
    }
    pub(crate) fn mark_apply_after_recovery(&mut self, before: &EffectiveSettings, after: &EffectiveSettings, include_window: bool) {
        self.apply_dirty.audio = true;
        self.apply_dirty.bloom = true;
        self.apply_dirty.mark_effective_diff(before, after, include_window);
    }
}
