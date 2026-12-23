//! Pure data types and resolution logic for studio-wide and per-game settings.

use std::collections::{BTreeMap, BTreeSet};

use common::clamp_volume;
use serde::{Deserialize, Serialize};

/// Current on-disk schema version for studio and per-game settings JSON.
pub const USER_SETTINGS_VERSION: u32 = 1;

/// Upper bound for the user's bloom intensity multiplier over a game's base.
pub const MAX_BLOOM_INTENSITY: f32 = 1.5;

/// Backoff interval (wall seconds) between retries after a transient write or
/// lock-contention error.
pub const SAVE_RETRY_BACKOFF_SECONDS: f32 = 2.0;

fn default_unit_float() -> f32 {
    1.0
}

fn default_true() -> bool {
    true
}

/// Sanitize a volume scalar: non-finite values fall back to `1.0`, otherwise clamped `0.0..=1.0`.
pub(crate) fn sanitize_volume(value: f32) -> f32 {
    if value.is_finite() {
        clamp_volume(value)
    } else {
        1.0
    }
}

/// Sanitize a bloom multiplier: non-finite values fall back to `1.0`, otherwise `0.0..=MAX_BLOOM_INTENSITY`.
pub(crate) fn sanitize_bloom_intensity(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, MAX_BLOOM_INTENSITY)
    } else {
        1.0
    }
}

/// Outcome of loading or re-validating a persisted preference slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadStatus {
    /// Slot was absent or parsed cleanly at the supported schema version.
    Clean,
    /// Slot holds a newer or unknown schema version — never auto-overwrite.
    UnsupportedVersion(u32),
    /// Slot contains invalid JSON or incompatible structure — never auto-overwrite.
    Corrupt,
    /// Storage read failed transiently — retry non-destructively before saving.
    Unreadable,
}

impl LoadStatus {
    /// Whether this slot may be written without an explicit user reset/replace.
    #[must_use]
    pub fn is_writable(self) -> bool {
        matches!(self, Self::Clean)
    }

    /// Whether this slot is protected read-only due to incompatible or corrupt content.
    #[must_use]
    pub fn is_protected(self) -> bool {
        matches!(self, Self::UnsupportedVersion(_) | Self::Corrupt)
    }
}

/// User-facing screen-shake / reduced-motion preference.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScreenShakeLevel {
    /// Full game-authored screen shake (`1.0`).
    #[default]
    Full,
    /// Half-amplitude screen shake (`0.5`).
    Reduced,
    /// Disabled screen shake (`0.0`).
    Off,
}

impl ScreenShakeLevel {
    /// All variants in cycle order.
    pub const ALL: [Self; 3] = [Self::Full, Self::Reduced, Self::Off];

    /// Multiplier games apply to their camera shake amplitudes.
    #[must_use]
    pub fn multiplier(self) -> f32 {
        match self {
            Self::Full => 1.0,
            Self::Reduced => 0.5,
            Self::Off => 0.0,
        }
    }

    /// English display label for menus.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Full => "Full",
            Self::Reduced => "Reduced",
            Self::Off => "Off",
        }
    }
}

/// Typed custom gameplay setting value parsed from [`GameSettingsOverride::custom`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value")]
pub enum GameSettingValue {
    Bool(bool),
    Int(i64),
    Text(String),
}

/// Studio-wide defaults shared across all Be Insiculous games.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudioSettings {
    #[serde(default = "default_unit_float")]
    pub master_volume: f32,
    #[serde(default = "default_unit_float")]
    pub music_volume: f32,
    #[serde(default = "default_unit_float")]
    pub sfx_volume: f32,
    #[serde(default)]
    pub muted: bool,
    #[serde(default = "default_true")]
    pub bloom_enabled: bool,
    #[serde(default = "default_unit_float")]
    pub bloom_intensity: f32,
    #[serde(default)]
    pub screen_shake: ScreenShakeLevel,
    #[serde(default)]
    pub fullscreen: bool,
    /// Native-only vsync override; `None` inherits `GameConfig::vsync`.
    #[serde(default)]
    pub vsync: Option<bool>,
    /// Preferred locale id, applied only when a game ships that locale.
    #[serde(default)]
    pub preferred_locale: Option<String>,
    /// Forward-compatible preservation for fields written by newer engine builds.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl StudioSettings {
    /// Normalize all numeric fields to finite, clamped bounds so serialization
    /// can never emit `null` for an overflowing or `NaN` float.
    pub fn sanitize_in_place(&mut self) {
        self.master_volume = sanitize_volume(self.master_volume);
        self.music_volume = sanitize_volume(self.music_volume);
        self.sfx_volume = sanitize_volume(self.sfx_volume);
        self.bloom_intensity = sanitize_bloom_intensity(self.bloom_intensity);
    }
}

impl Default for StudioSettings {
    fn default() -> Self {
        Self {
            master_volume: 1.0,
            music_volume: 1.0,
            sfx_volume: 1.0,
            muted: false,
            bloom_enabled: true,
            bloom_intensity: 1.0,
            screen_shake: ScreenShakeLevel::Full,
            fullscreen: false,
            vsync: None,
            preferred_locale: None,
            extra: BTreeMap::new(),
        }
    }
}

/// Optional per-game sparse A/V overrides and custom persisted gameplay values.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GameSettingsOverride {
    #[serde(default)]
    pub master_volume: Option<f32>,
    #[serde(default)]
    pub music_volume: Option<f32>,
    #[serde(default)]
    pub sfx_volume: Option<f32>,
    #[serde(default)]
    pub muted: Option<bool>,
    #[serde(default)]
    pub bloom_enabled: Option<bool>,
    #[serde(default)]
    pub bloom_intensity: Option<f32>,
    #[serde(default)]
    pub screen_shake: Option<ScreenShakeLevel>,
    /// Stored as raw JSON so unknown or newer custom value shapes survive round-trips verbatim.
    #[serde(default)]
    pub custom: BTreeMap<String, serde_json::Value>,
    /// Forward-compatible preservation for top-level fields added by newer builds.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl GameSettingsOverride {
    /// Normalize all present numeric override fields to finite, clamped bounds
    /// so serialization can never emit `null` for an overflowing or `NaN` float.
    pub fn sanitize_in_place(&mut self) {
        if let Some(value) = self.master_volume.as_mut() {
            *value = sanitize_volume(*value);
        }
        if let Some(value) = self.music_volume.as_mut() {
            *value = sanitize_volume(*value);
        }
        if let Some(value) = self.sfx_volume.as_mut() {
            *value = sanitize_volume(*value);
        }
        if let Some(value) = self.bloom_intensity.as_mut() {
            *value = sanitize_bloom_intensity(*value);
        }
    }

    /// Whether any per-game audio or visual override field is active.
    #[must_use]
    pub fn has_av_overrides(&self) -> bool {
        self.master_volume.is_some()
            || self.music_volume.is_some()
            || self.sfx_volume.is_some()
            || self.muted.is_some()
            || self.bloom_enabled.is_some()
            || self.bloom_intensity.is_some()
            || self.screen_shake.is_some()
    }
}

/// Resolved, clamped runtime preferences for the active game.
#[derive(Debug, Clone, PartialEq)]
pub struct EffectiveSettings {
    pub master_volume: f32,
    pub music_volume: f32,
    pub sfx_volume: f32,
    pub muted: bool,
    pub bloom_enabled: bool,
    pub bloom_intensity: f32,
    pub screen_shake: ScreenShakeLevel,
    pub fullscreen: bool,
    pub vsync: bool,
    pub preferred_locale: Option<String>,
}

/// Resolve effective settings by overlaying sparse per-game overrides onto studio defaults.
#[must_use]
pub fn resolve_effective(
    studio: &StudioSettings,
    game_override: &GameSettingsOverride,
    config_default_vsync: bool,
) -> EffectiveSettings {
    EffectiveSettings {
        master_volume: sanitize_volume(game_override.master_volume.unwrap_or(studio.master_volume)),
        music_volume: sanitize_volume(game_override.music_volume.unwrap_or(studio.music_volume)),
        sfx_volume: sanitize_volume(game_override.sfx_volume.unwrap_or(studio.sfx_volume)),
        muted: game_override.muted.unwrap_or(studio.muted),
        bloom_enabled: game_override.bloom_enabled.unwrap_or(studio.bloom_enabled),
        bloom_intensity: sanitize_bloom_intensity(
            game_override.bloom_intensity.unwrap_or(studio.bloom_intensity),
        ),
        screen_shake: game_override.screen_shake.unwrap_or(studio.screen_shake),
        fullscreen: studio.fullscreen,
        vsync: studio.vsync.unwrap_or(config_default_vsync),
        preferred_locale: studio.preferred_locale.clone(),
    }
}

/// Per-subsystem dirty flags so editing audio never touches swapchain or locale.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ApplyDirty {
    pub audio: bool,
    pub bloom: bool,
    pub fullscreen: bool,
    pub vsync: bool,
    pub locale: bool,
}

impl ApplyDirty {
    #[must_use]
    pub fn any(self) -> bool {
        self.audio || self.bloom || self.fullscreen || self.vsync || self.locale
    }

    /// Mark every subsystem whose resolved preference changed between `before` and `after`.
    pub fn mark_effective_diff(
        &mut self,
        before: &EffectiveSettings,
        after: &EffectiveSettings,
        include_window: bool,
    ) {
        if (before.master_volume - after.master_volume).abs() >= f32::EPSILON
            || (before.music_volume - after.music_volume).abs() >= f32::EPSILON
            || (before.sfx_volume - after.sfx_volume).abs() >= f32::EPSILON
            || before.muted != after.muted
        {
            self.audio = true;
        }
        if before.bloom_enabled != after.bloom_enabled
            || (before.bloom_intensity - after.bloom_intensity).abs() >= f32::EPSILON
        {
            self.bloom = true;
        }
        if include_window {
            if before.fullscreen != after.fullscreen {
                self.fullscreen = true;
            }
            if before.vsync != after.vsync {
                self.vsync = true;
            }
        }
        if before.preferred_locale != after.preferred_locale {
            self.locale = true;
        }
    }
}

/// Locally modified leaf fields on [`StudioSettings`] awaiting field-level merge.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct StudioDirtyFields {
    pub master_volume: bool,
    pub music_volume: bool,
    pub sfx_volume: bool,
    pub muted: bool,
    pub bloom_enabled: bool,
    pub bloom_intensity: bool,
    pub screen_shake: bool,
    pub fullscreen: bool,
    pub vsync: bool,
    pub preferred_locale: bool,
    pub force_replace: bool,
}

impl StudioDirtyFields {
    #[must_use]
    pub fn any(&self) -> bool {
        self.master_volume
            || self.music_volume
            || self.sfx_volume
            || self.muted
            || self.bloom_enabled
            || self.bloom_intensity
            || self.screen_shake
            || self.fullscreen
            || self.vsync
            || self.preferred_locale
            || self.force_replace
    }

    /// Merge `other` flags into `self` (used when re-queuing after a failed write).
    pub fn merge_from(&mut self, other: &Self) {
        self.master_volume |= other.master_volume;
        self.music_volume |= other.music_volume;
        self.sfx_volume |= other.sfx_volume;
        self.muted |= other.muted;
        self.bloom_enabled |= other.bloom_enabled;
        self.bloom_intensity |= other.bloom_intensity;
        self.screen_shake |= other.screen_shake;
        self.fullscreen |= other.fullscreen;
        self.vsync |= other.vsync;
        self.preferred_locale |= other.preferred_locale;
        self.force_replace |= other.force_replace;
    }

    pub(crate) fn mark_all(&mut self, force_replace: bool) {
        self.master_volume = true;
        self.music_volume = true;
        self.sfx_volume = true;
        self.muted = true;
        self.bloom_enabled = true;
        self.bloom_intensity = true;
        self.screen_shake = true;
        self.fullscreen = true;
        self.vsync = true;
        self.preferred_locale = true;
        self.force_replace |= force_replace;
    }
}

/// Locally modified fields on [`GameSettingsOverride`] awaiting field-level merge.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct GameDirtyFields {
    pub master_volume: bool,
    pub music_volume: bool,
    pub sfx_volume: bool,
    pub muted: bool,
    pub bloom_enabled: bool,
    pub bloom_intensity: bool,
    pub screen_shake: bool,
    pub clear_custom: bool,
    pub custom_keys: BTreeSet<String>,
    pub force_replace: bool,
}

impl GameDirtyFields {
    #[must_use]
    pub fn any(&self) -> bool {
        self.master_volume
            || self.music_volume
            || self.sfx_volume
            || self.muted
            || self.bloom_enabled
            || self.bloom_intensity
            || self.screen_shake
            || self.clear_custom
            || !self.custom_keys.is_empty()
            || self.force_replace
    }

    pub fn merge_from(&mut self, other: &Self) {
        self.master_volume |= other.master_volume;
        self.music_volume |= other.music_volume;
        self.sfx_volume |= other.sfx_volume;
        self.muted |= other.muted;
        self.bloom_enabled |= other.bloom_enabled;
        self.bloom_intensity |= other.bloom_intensity;
        self.screen_shake |= other.screen_shake;
        self.clear_custom |= other.clear_custom;
        self.custom_keys.extend(other.custom_keys.iter().cloned());
        self.force_replace |= other.force_replace;
    }

    pub(crate) fn mark_av(&mut self) {
        self.master_volume = true;
        self.music_volume = true;
        self.sfx_volume = true;
        self.muted = true;
        self.bloom_enabled = true;
        self.bloom_intensity = true;
        self.screen_shake = true;
    }
}

/// Per-slot persistence state tracked across studio, game, and input slots.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlotPersistenceState {
    pub configured: bool,
    pub load_status: LoadStatus,
    pub retry_after_seconds: f32,
    pub save_failing: bool,
    pub has_pending_write: bool,
}

impl SlotPersistenceState {
    #[must_use]
    pub fn new(configured: bool, load_status: LoadStatus) -> Self {
        Self {
            configured,
            load_status,
            retry_after_seconds: 0.0,
            save_failing: false,
            has_pending_write: false,
        }
    }

    /// Advance the retry backoff timer by unclamped wall seconds.
    pub fn tick_backoff(&mut self, wall_delta_seconds: f32) {
        if self.retry_after_seconds > 0.0 {
            self.retry_after_seconds = (self.retry_after_seconds - wall_delta_seconds.max(0.0)).max(0.0);
        }
    }

    /// Whether a write or `Unreadable` recovery attempt is permitted this frame.
    #[must_use]
    pub fn ready_for_io(&self) -> bool {
        self.configured && self.retry_after_seconds <= 0.0
    }
}

/// Truthful combined persistence status surfaced to the Settings Menu footer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombinedSaveStatus {
    /// Every configured durable slot is up to date.
    Saved,
    /// One or more writes are pending retry or flush.
    Saving,
    /// Storage is in-memory only (no configured slots or wasm memory fallback).
    SessionOnly,
    /// At least one slot holds a newer version or corrupt file and will not be overwritten.
    ProtectedReadOnly(LoadStatus),
    /// A durable write failed and will retry on backoff.
    SaveFailed,
}

/// Initialization bundle for [`super::SettingsManager::from_loaded`].
pub(crate) struct LoadedSettingsInit {
    pub studio: StudioSettings,
    pub game_override: GameSettingsOverride,
    pub config_default_vsync: bool,
    pub config_default_locale: String,
    pub allow_window_settings: bool,
    pub allow_bloom: bool,
    pub has_studio_slot: bool,
    pub studio_status: LoadStatus,
    pub has_game_slot: bool,
    pub game_status: LoadStatus,
    pub has_input_slot: bool,
    pub input_status: LoadStatus,
}
