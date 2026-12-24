//! Locked, field-level read-validate-merge-write persistence for studio and
//! per-game user settings through [`crate::save_store`].

use std::io;
use std::path::Path;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::{
    GameDirtyFields, GameSettingsOverride, LoadStatus, SettingsManager, StudioDirtyFields,
    StudioSettings, SAVE_RETRY_BACKOFF_SECONDS, USER_SETTINGS_VERSION,
};

/// Default browser `localStorage` key for studio-wide settings.
pub const WEB_STUDIO_SETTINGS_KEY: &str = "beinsiculous.games.settings";

/// Prefix for per-game browser `localStorage` settings keys.
pub const WEB_GAME_SETTINGS_PREFIX: &str = "beinsiculous.games.";

/// Suffix for per-game browser `localStorage` settings keys.
pub const WEB_GAME_SETTINGS_SUFFIX: &str = ".settings";

/// Bounded wait used during clean shutdown flush so we never hang on a stalled peer.
pub const SHUTDOWN_LOCK_BOUND: Duration = Duration::from_millis(100);

/// Errors from persisting user settings.
#[derive(Debug, thiserror::Error)]
pub enum UserSettingsError {
    #[error("User settings IO error: {0}")]
    Io(#[from] io::Error),

    #[error("User settings serialization error: {0}")]
    Serde(#[from] serde_json::Error),

    #[error("User settings slot is protected ({0:?}) and will not be overwritten")]
    ProtectedSlot(LoadStatus),
}

#[derive(Debug, Serialize, Deserialize)]
struct StudioSettingsFile {
    version: u32,
    #[serde(flatten)]
    settings: StudioSettings,
}

#[derive(Debug, Serialize, Deserialize)]
struct GameSettingsFile {
    version: u32,
    #[serde(flatten)]
    settings: GameSettingsOverride,
}

/// Resolve the default studio-wide settings slot for the current target.
///
/// - On `wasm32`: `"beinsiculous.games.settings"` (`localStorage` key).
/// - On native: OS user config dir (`$XDG_CONFIG_HOME/beinsiculous/settings.json`,
///   `$HOME/.config/beinsiculous/settings.json`, `%APPDATA%\beinsiculous\settings.json`,
///   or `$HOME/Library/Application Support/beinsiculous/settings.json`), falling back
///   to `saves/studio_settings.json` when no config environment variable is present.
#[must_use]
pub fn default_studio_settings_path() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        WEB_STUDIO_SETTINGS_KEY.to_string()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        native_config_root()
            .map(|root| root.join("beinsiculous").join("settings.json"))
            .unwrap_or_else(|| PathBuf::from("saves/studio_settings.json"))
            .to_string_lossy()
            .into_owned()
    }
}

/// Resolve the default per-game settings slot for `site_slug` (the canonical
/// slug from `docs/WEB_SAVES.md`, e.g. `"tong"`, `"bratdog"`).
#[must_use]
pub fn default_game_settings_path(site_slug: &str) -> String {
    #[cfg(target_arch = "wasm32")]
    {
        format!("{WEB_GAME_SETTINGS_PREFIX}{site_slug}{WEB_GAME_SETTINGS_SUFFIX}")
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        native_config_root()
            .map(|root| {
                root.join("beinsiculous")
                    .join("games")
                    .join(format!("{site_slug}.json"))
            })
            .unwrap_or_else(|| PathBuf::from(format!("saves/{site_slug}_settings.json")))
            .to_string_lossy()
            .into_owned()
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn native_config_root() -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    {
        crate::native::android::data_directory()
    }
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("APPDATA")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    }
    // An iPhone's home is the application's own container.
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        std::env::var_os("HOME")
            .filter(|value| !value.is_empty())
            .map(|home| PathBuf::from(home).join("Library").join("Application Support"))
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "ios", target_os = "android")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|value| !value.is_empty()) {
            return Some(PathBuf::from(xdg));
        }
        std::env::var_os("HOME")
            .filter(|value| !value.is_empty())
            .map(|home| PathBuf::from(home).join(".config"))
    }
}

/// Load studio settings from `path` without creating or overwriting the slot.
pub fn load_studio(path: &Path) -> (StudioSettings, LoadStatus) {
    match crate::save_store::read(path) {
        Ok(None) => (StudioSettings::default(), LoadStatus::Clean),
        Ok(Some(contents)) => parse_studio(path, &contents),
        Err(error) if error.kind() == io::ErrorKind::InvalidData => {
            log::warn!(
                "Studio settings {} is not valid UTF-8 ({}) — keeping read-only",
                path.display(),
                error
            );
            (StudioSettings::default(), LoadStatus::Corrupt)
        }
        Err(error) => {
            log::warn!(
                "Could not read studio settings {}: {} — using defaults",
                path.display(),
                error
            );
            (StudioSettings::default(), LoadStatus::Unreadable)
        }
    }
}

/// Load per-game override settings from `path` without creating or overwriting the slot.
pub fn load_game_override(path: &Path) -> (GameSettingsOverride, LoadStatus) {
    match crate::save_store::read(path) {
        Ok(None) => (GameSettingsOverride::default(), LoadStatus::Clean),
        Ok(Some(contents)) => parse_game_override(path, &contents),
        Err(error) if error.kind() == io::ErrorKind::InvalidData => {
            log::warn!(
                "Game settings {} is not valid UTF-8 ({}) — keeping read-only",
                path.display(),
                error
            );
            (GameSettingsOverride::default(), LoadStatus::Corrupt)
        }
        Err(error) => {
            log::warn!(
                "Could not read game settings {}: {} — using defaults",
                path.display(),
                error
            );
            (GameSettingsOverride::default(), LoadStatus::Unreadable)
        }
    }
}

fn parse_studio(path: &Path, contents: &str) -> (StudioSettings, LoadStatus) {
    match serde_json::from_str::<StudioSettingsFile>(contents) {
        Ok(mut file) if file.version == USER_SETTINGS_VERSION => {
            file.settings.sanitize_in_place();
            (file.settings, LoadStatus::Clean)
        }
        Ok(file) => {
            log::warn!(
                "Studio settings {} has version {} (expected {}) — keeping read-only",
                path.display(),
                file.version,
                USER_SETTINGS_VERSION
            );
            (
                StudioSettings::default(),
                LoadStatus::UnsupportedVersion(file.version),
            )
        }
        Err(error) => {
            log::warn!(
                "Could not parse studio settings {}: {} — keeping read-only",
                path.display(),
                error
            );
            (StudioSettings::default(), LoadStatus::Corrupt)
        }
    }
}

fn parse_game_override(path: &Path, contents: &str) -> (GameSettingsOverride, LoadStatus) {
    match serde_json::from_str::<GameSettingsFile>(contents) {
        Ok(mut file) if file.version == USER_SETTINGS_VERSION => {
            file.settings.sanitize_in_place();
            (file.settings, LoadStatus::Clean)
        }
        Ok(file) => {
            log::warn!(
                "Game settings {} has version {} (expected {}) — keeping read-only",
                path.display(),
                file.version,
                USER_SETTINGS_VERSION
            );
            (
                GameSettingsOverride::default(),
                LoadStatus::UnsupportedVersion(file.version),
            )
        }
        Err(error) => {
            log::warn!(
                "Could not parse game settings {}: {} — keeping read-only",
                path.display(),
                error
            );
            (GameSettingsOverride::default(), LoadStatus::Corrupt)
        }
    }
}

/// Merge only locally dirtied fields of `local` onto the stored studio file inside
/// a slot lock, re-validating schema version before replacing.
pub fn save_studio_merged(
    path: &Path,
    local: &StudioSettings,
    dirty: &StudioDirtyFields,
    bounded_wait: Option<Duration>,
) -> Result<StudioSettings, UserSettingsError> {
    let run = || {
        let mut base = if dirty.force_replace {
            StudioSettings::default()
        } else {
            match crate::save_store::read(path) {
                Ok(None) => StudioSettings::default(),
                Ok(Some(raw)) => match parse_studio(path, &raw) {
                    (parsed, LoadStatus::Clean) => parsed,
                    (_, status) => return Err(UserSettingsError::ProtectedSlot(status)),
                },
                Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                    return Err(UserSettingsError::ProtectedSlot(LoadStatus::Corrupt));
                }
                Err(error) => return Err(UserSettingsError::Io(error)),
            }
        };

        if dirty.force_replace {
            base = local.clone();
        } else {
            if dirty.master_volume {
                base.master_volume = local.master_volume;
            }
            if dirty.music_volume {
                base.music_volume = local.music_volume;
            }
            if dirty.sfx_volume {
                base.sfx_volume = local.sfx_volume;
            }
            if dirty.muted {
                base.muted = local.muted;
            }
            if dirty.bloom_enabled {
                base.bloom_enabled = local.bloom_enabled;
            }
            if dirty.bloom_intensity {
                base.bloom_intensity = local.bloom_intensity;
            }
            if dirty.screen_shake {
                base.screen_shake = local.screen_shake;
            }
            if dirty.fullscreen {
                base.fullscreen = local.fullscreen;
            }
            if dirty.vsync {
                base.vsync = local.vsync;
            }
            if dirty.preferred_locale {
                base.preferred_locale = local.preferred_locale.clone();
            }
        }

        base.sanitize_in_place();
        let file = StudioSettingsFile {
            version: USER_SETTINGS_VERSION,
            settings: base.clone(),
        };
        let json = serde_json::to_string_pretty(&file)?;
        crate::save_store::write(path, &json)?;
        Ok(base)
    };

    match bounded_wait {
        Some(limit) => crate::save_store::with_slot_lock_bounded(path, limit, run),
        None => crate::save_store::with_slot_lock(path, run),
    }
}

/// Merge only locally dirtied fields and custom keys of `local` onto the stored
/// per-game override file inside a slot lock, re-validating schema version first.
pub fn save_game_override_merged(
    path: &Path,
    local: &GameSettingsOverride,
    dirty: &GameDirtyFields,
    bounded_wait: Option<Duration>,
) -> Result<GameSettingsOverride, UserSettingsError> {
    let run = || {
        let mut base = if dirty.force_replace {
            GameSettingsOverride::default()
        } else {
            match crate::save_store::read(path) {
                Ok(None) => GameSettingsOverride::default(),
                Ok(Some(raw)) => match parse_game_override(path, &raw) {
                    (parsed, LoadStatus::Clean) => parsed,
                    (_, status) => return Err(UserSettingsError::ProtectedSlot(status)),
                },
                Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                    return Err(UserSettingsError::ProtectedSlot(LoadStatus::Corrupt));
                }
                Err(error) => return Err(UserSettingsError::Io(error)),
            }
        };

        if dirty.force_replace {
            base = local.clone();
        } else {
            if dirty.master_volume {
                base.master_volume = local.master_volume;
            }
            if dirty.music_volume {
                base.music_volume = local.music_volume;
            }
            if dirty.sfx_volume {
                base.sfx_volume = local.sfx_volume;
            }
            if dirty.muted {
                base.muted = local.muted;
            }
            if dirty.bloom_enabled {
                base.bloom_enabled = local.bloom_enabled;
            }
            if dirty.bloom_intensity {
                base.bloom_intensity = local.bloom_intensity;
            }
            if dirty.screen_shake {
                base.screen_shake = local.screen_shake;
            }
            if dirty.clear_custom {
                base.custom.clear();
            }
            for key in &dirty.custom_keys {
                if let Some(value) = local.custom.get(key) {
                    base.custom.insert(key.clone(), value.clone());
                } else {
                    base.custom.remove(key);
                }
            }
        }

        base.sanitize_in_place();
        let file = GameSettingsFile {
            version: USER_SETTINGS_VERSION,
            settings: base.clone(),
        };
        let json = serde_json::to_string_pretty(&file)?;
        crate::save_store::write(path, &json)?;
        Ok(base)
    };

    match bounded_wait {
        Some(limit) => crate::save_store::with_slot_lock_bounded(path, limit, run),
        None => crate::save_store::with_slot_lock(path, run),
    }
}

/// Drive per-frame (or bounded shutdown) persistence and `Unreadable` recovery
/// for studio and per-game settings slots.
pub(crate) fn flush_user_settings_slots(
    settings: &mut SettingsManager,
    studio_path: Option<&Path>,
    game_path: Option<&Path>,
    bounded_wait: Option<Duration>,
) {
    if let Some(path) = studio_path {
        flush_studio_slot(settings, path, bounded_wait);
    }
    if let Some(path) = game_path {
        flush_game_slot(settings, path, bounded_wait);
    }
}

fn flush_studio_slot(
    settings: &mut SettingsManager,
    path: &Path,
    bounded_wait: Option<Duration>,
) {
    let slot = settings.studio_slot();
    let bypass_backoff = bounded_wait.is_some();
    if !slot.configured || (!bypass_backoff && !slot.ready_for_io()) {
        return;
    }

    if slot.load_status == LoadStatus::Unreadable {
        let (fresh, status) = load_studio(path);
        settings.studio_slot_mut().load_status = status;
        if status == LoadStatus::Unreadable {
            settings.studio_slot_mut().retry_after_seconds = SAVE_RETRY_BACKOFF_SECONDS;
            return;
        }
        if status == LoadStatus::Clean {
            let pending = settings.studio_dirty.clone();
            apply_recovered_studio(settings, fresh, &pending);
        } else {
            return;
        }
    }

    if !settings.studio_slot().load_status.is_writable() || !settings.has_studio_dirty() {
        settings.studio_slot_mut().has_pending_write = false;
        return;
    }

    let dirty = settings.take_studio_dirty();
    match save_studio_merged(path, settings.studio(), &dirty, bounded_wait) {
        Ok(merged) => {
            let before = settings.effective();
            settings.studio = merged;
            let after = settings.effective();
            settings.mark_apply_dirty_diff(&before, &after, true);
            let state = settings.studio_slot_mut();
            state.save_failing = false;
            state.has_pending_write = false;
            state.retry_after_seconds = 0.0;
        }
        Err(UserSettingsError::ProtectedSlot(status)) => {
            settings.restore_studio_dirty(&dirty);
            let state = settings.studio_slot_mut();
            state.load_status = status;
            state.save_failing = false;
            state.has_pending_write = false;
        }
        Err(error) => {
            settings.restore_studio_dirty(&dirty);
            let state = settings.studio_slot_mut();
            if !state.save_failing {
                log::warn!("Could not save studio settings to {}: {}", path.display(), error);
            }
            state.save_failing = true;
            state.retry_after_seconds = SAVE_RETRY_BACKOFF_SECONDS;
        }
    }
}

fn flush_game_slot(
    settings: &mut SettingsManager,
    path: &Path,
    bounded_wait: Option<Duration>,
) {
    let slot = settings.game_slot();
    let bypass_backoff = bounded_wait.is_some();
    if !slot.configured || (!bypass_backoff && !slot.ready_for_io()) {
        return;
    }

    if slot.load_status == LoadStatus::Unreadable {
        let (fresh, status) = load_game_override(path);
        settings.game_slot_mut().load_status = status;
        if status == LoadStatus::Unreadable {
            settings.game_slot_mut().retry_after_seconds = SAVE_RETRY_BACKOFF_SECONDS;
            return;
        }
        if status == LoadStatus::Clean {
            let pending = settings.game_dirty.clone();
            apply_recovered_game(settings, fresh, &pending);
        } else {
            return;
        }
    }

    if !settings.game_slot().load_status.is_writable() || !settings.has_game_dirty() {
        settings.game_slot_mut().has_pending_write = false;
        return;
    }

    let dirty = settings.take_game_dirty();
    match save_game_override_merged(path, settings.game_override(), &dirty, bounded_wait) {
        Ok(merged) => {
            let before = settings.effective();
            settings.game_override = merged;
            let after = settings.effective();
            settings.mark_apply_dirty_diff(&before, &after, false);
            let state = settings.game_slot_mut();
            state.save_failing = false;
            state.has_pending_write = false;
            state.retry_after_seconds = 0.0;
        }
        Err(UserSettingsError::ProtectedSlot(status)) => {
            settings.restore_game_dirty(&dirty);
            let state = settings.game_slot_mut();
            state.load_status = status;
            state.save_failing = false;
            state.has_pending_write = false;
        }
        Err(error) => {
            settings.restore_game_dirty(&dirty);
            let state = settings.game_slot_mut();
            if !state.save_failing {
                log::warn!("Could not save game settings to {}: {}", path.display(), error);
            }
            state.save_failing = true;
            state.retry_after_seconds = SAVE_RETRY_BACKOFF_SECONDS;
        }
    }
}

fn apply_recovered_studio(
    settings: &mut SettingsManager,
    fresh: StudioSettings,
    local_dirty: &StudioDirtyFields,
) {
    let before = settings.effective();
    let mut merged = fresh;
    if local_dirty.master_volume { merged.master_volume = settings.studio.master_volume; }
    if local_dirty.music_volume { merged.music_volume = settings.studio.music_volume; }
    if local_dirty.sfx_volume { merged.sfx_volume = settings.studio.sfx_volume; }
    if local_dirty.muted { merged.muted = settings.studio.muted; }
    if local_dirty.bloom_enabled { merged.bloom_enabled = settings.studio.bloom_enabled; }
    if local_dirty.bloom_intensity { merged.bloom_intensity = settings.studio.bloom_intensity; }
    if local_dirty.screen_shake { merged.screen_shake = settings.studio.screen_shake; }
    if local_dirty.fullscreen { merged.fullscreen = settings.studio.fullscreen; }
    if local_dirty.vsync { merged.vsync = settings.studio.vsync; }
    if local_dirty.preferred_locale { merged.preferred_locale = settings.studio.preferred_locale.clone(); }
    settings.studio = merged;
    let after = settings.effective();
    settings.mark_apply_after_recovery(&before, &after, true);
}

fn apply_recovered_game(
    settings: &mut SettingsManager,
    fresh: GameSettingsOverride,
    local_dirty: &GameDirtyFields,
) {
    let before = settings.effective();
    let mut merged = fresh;
    if local_dirty.master_volume { merged.master_volume = settings.game_override.master_volume; }
    if local_dirty.music_volume { merged.music_volume = settings.game_override.music_volume; }
    if local_dirty.sfx_volume { merged.sfx_volume = settings.game_override.sfx_volume; }
    if local_dirty.muted { merged.muted = settings.game_override.muted; }
    if local_dirty.bloom_enabled { merged.bloom_enabled = settings.game_override.bloom_enabled; }
    if local_dirty.bloom_intensity { merged.bloom_intensity = settings.game_override.bloom_intensity; }
    if local_dirty.screen_shake { merged.screen_shake = settings.game_override.screen_shake; }
    if local_dirty.clear_custom {
        merged.custom.clear();
    }
    for key in &local_dirty.custom_keys {
        if let Some(value) = settings.game_override.custom.get(key) {
            merged.custom.insert(key.clone(), value.clone());
        } else {
            merged.custom.remove(key);
        }
    }
    settings.game_override = merged;
    let after = settings.effective();
    settings.mark_apply_after_recovery(&before, &after, false);
}
