//! Load/save for player input bindings ([`InputSettings`]).
//!
//! The on-disk shape is a versioned JSON DTO with bindings stored as sorted
//! entry lists (not maps), so the file diffs cleanly and stays hand-editable.
//! Robustness contract: a missing file writes the defaults (hand-edit
//! rebinding works without a UI); a corrupt or wrong-version file logs a
//! warning and falls back to defaults — loading never panics.

mod reconcile;
mod reconcile_baseline;
mod reconcile_effects;
mod reconcile_ops;
mod reconcile_replay;

use std::path::Path;
use std::time::Duration;

use input::{
    GameAction, InputSettings, PlayerBindings, PlayerId, PlayerSource, SwappedIn, LEGACY_AXIS_ALL,
};
use serde::{Deserialize, Serialize};

pub(crate) use reconcile::reconcile_recovered_input_checked;
pub(crate) use reconcile_baseline::preserve_runtime_slots;
#[cfg(test)]
use reconcile::reconcile_recovered_input;
use crate::user_settings::LoadStatus;

/// Legacy schema version where left-stick movement axes were implicit in `move_x`/`move_y`.
const LEGACY_SETTINGS_VERSION: u32 = 1;
/// Current settings-file schema version (explicit axis-driven movement bindings).
const SETTINGS_VERSION: u32 = 2;

fn is_supported_version(version: u32) -> bool {
    version == LEGACY_SETTINGS_VERSION || version == SETTINGS_VERSION
}

/// Errors from saving input settings
#[derive(Debug, thiserror::Error)]
pub enum InputSettingsError {
    #[error("Input settings IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Input settings serialization error: {0}")]
    Serde(#[from] serde_json::Error),

    #[error("Input settings slot is protected ({0:?}) and will not be overwritten")]
    ProtectedSlot(LoadStatus),
}

#[derive(Debug, Serialize, Deserialize)]
struct BindingEntry {
    action: GameAction,
    sources: Vec<PlayerSource>,
}

#[derive(Debug, Serialize, Deserialize)]
struct PlayerEntry {
    pad: Option<u32>,
    bindings: Vec<BindingEntry>,
    /// Per-direction bitmask preserving legacy v1 implicit left-stick analog
    /// evaluation across v2 saves without injecting digital stick bindings.
    #[serde(default, skip_serializing_if = "is_zero")]
    legacy_implicit_axes: u8,
    /// Bindings that arrived by a swap with another player, which one-player modes leave out.
    /// A mark that cannot be read is dropped: it must not cost the player their bindings.
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "readable_marks")]
    swapped_in: Vec<SwappedIn>,
}

fn readable_marks<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Vec<SwappedIn>, D::Error> {
    let marks = match serde_json::Value::deserialize(deserializer)? {
        serde_json::Value::Array(marks) => marks,
        _ => Vec::new(),
    };
    Ok(marks.into_iter().filter_map(|mark| serde_json::from_value(mark).ok()).collect())
}

fn is_zero(value: &u8) -> bool {
    *value == 0
}

#[derive(Debug, Serialize, Deserialize)]
struct SettingsFile {
    version: u32,
    players: Vec<PlayerEntry>,
}

impl From<&InputSettings> for SettingsFile {
    fn from(settings: &InputSettings) -> Self {
        let count = settings.persisted_player_count().min(u8::MAX as usize) as u8;
        let players = (0..count)
            .filter_map(|i| settings.player(PlayerId(i)))
            .map(|player| {
                let mut bindings: Vec<BindingEntry> = player
                    .all_bindings()
                    .map(|(action, sources)| BindingEntry {
                        action,
                        sources: sources.to_vec(),
                    })
                    .collect();
                // HashMap iteration order is arbitrary — sort by the action's
                // debug form so the file is stable across saves.
                bindings.sort_by_key(|entry| format!("{:?}", entry.action));
                PlayerEntry {
                    pad: player.pad(),
                    bindings,
                    legacy_implicit_axes: player.legacy_implicit_axes(),
                    swapped_in: player.swapped_in().to_vec(),
                }
            })
            .collect();
        Self {
            version: SETTINGS_VERSION,
            players,
        }
    }
}

impl From<SettingsFile> for InputSettings {
    fn from(file: SettingsFile) -> Self {
        let is_legacy_v1 = file.version == LEGACY_SETTINGS_VERSION;
        let players = file
            .players
            .into_iter()
            .map(|entry| {
                let mut bindings = PlayerBindings::new();
                bindings.set_pad(entry.pad);
                for binding in entry.bindings {
                    for source in binding.sources {
                        bindings.bind(binding.action, source);
                    }
                }
                let mask = if is_legacy_v1 {
                    LEGACY_AXIS_ALL
                } else {
                    entry.legacy_implicit_axes & LEGACY_AXIS_ALL
                };
                bindings.init_legacy_implicit_axes(mask);
                bindings.init_swapped_in(entry.swapped_in);
                bindings
            })
            .collect();
        InputSettings::from_players(players)
    }
}

/// Load input settings from `path`.
///
/// - File exists and parses at the current version → those settings.
/// - File missing → the default two-player settings are written to `path`
///   (so players can hand-edit bindings) and returned.
/// - File unreadable, corrupt, or wrong version → warn + defaults; the file
///   is left untouched.
pub fn load_or_create(path: &Path) -> InputSettings {
    load_or_create_from(path, None)
}

/// [`load_or_create`] for a renamed game, whose players' bindings sit at
/// `former_path`, the slot it saved to before. The former slot is consulted
/// only when `path` is missing: its settings, if they parse at the current
/// version, are written to `path` and returned in place of the defaults, so the
/// two slots stop being two sources of truth at the first boot. A former slot
/// that is missing, corrupt, at another version or unreadable gives the
/// defaults, written to `path` as for a plain missing file — a read fault at
/// that one boot therefore costs the former bindings, since the primary now
/// exists and the former is never looked at again; the engine's exit save
/// would write the same defaults anyway, bindings being last-writer-wins by
/// design. Every other case is [`load_or_create`]'s, and the former slot is
/// never written.
pub fn load_or_create_with_former(path: &Path, former_path: &Path) -> InputSettings {
    load_or_create_from(path, Some(former_path))
}

fn load_or_create_from(path: &Path, former_path: Option<&Path>) -> InputSettings {
    // Absence is queried through the save_store seam, not Path::exists() — the
    // latter is always false on wasm, where the slot is a localStorage key.
    let contents = match crate::save_store::read(path) {
        Ok(Some(contents)) => contents,
        Ok(None) => {
            let settings = former_path
                .and_then(read_former)
                .unwrap_or_else(InputSettings::default_two_player);
            if let Err(e) = save(path, &settings) {
                log::warn!(
                    "Could not write input settings to {}: {}",
                    path.display(),
                    e
                );
            }
            return settings;
        }
        Err(e) => {
            log::warn!(
                "Could not read input settings {}: {} — using defaults",
                path.display(),
                e
            );
            return InputSettings::default_two_player();
        }
    };
    parse(path, &contents).unwrap_or_else(InputSettings::default_two_player)
}

/// The settings in a former slot, or `None` — logged — when it is missing,
/// unreadable, corrupt or at another version.
fn read_former(former_path: &Path) -> Option<InputSettings> {
    match crate::save_store::read(former_path) {
        Ok(Some(contents)) => parse(former_path, &contents),
        Ok(None) => None,
        Err(e) => {
            log::warn!(
                "Could not read former input settings {}: {} — using defaults",
                former_path.display(),
                e
            );
            None
        }
    }
}

/// `contents` as settings at the current version, or `None` with a warning.
fn parse(path: &Path, contents: &str) -> Option<InputSettings> {
    match serde_json::from_str::<SettingsFile>(contents) {
        Ok(file) if is_supported_version(file.version) => Some(file.into()),
        Ok(file) => {
            log::warn!(
                "Input settings {} has version {} (expected {}) — using defaults",
                path.display(),
                file.version,
                SETTINGS_VERSION
            );
            None
        }
        Err(e) => {
            log::warn!(
                "Could not parse input settings {}: {} — using defaults",
                path.display(),
                e
            );
            None
        }
    }
}

/// Load input settings from `path` with explicit [`LoadStatus`], without
/// writing or creating a file on absence or read failure.
pub fn load_with_status(path: &Path) -> (InputSettings, LoadStatus) {
    load_with_status_from(path, None)
}

/// [`load_with_status`] for a renamed game whose previous bindings sit at
/// `former_path`. Consults `former_path` only when `path` is absent.
pub fn load_with_former_and_status(path: &Path, former_path: &Path) -> (InputSettings, LoadStatus) {
    let (settings, status, _) = load_with_former_and_presence(path, Some(former_path));
    (settings, status)
}

/// Where loaded input settings came from so absence can queue initial creation
/// without confusing a migrated or existing file with defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InputPresence {
    Primary,
    Former,
    Default,
}

/// Load input settings with [`LoadStatus`] and where the bindings originated.
pub(crate) fn load_with_former_and_presence(
    path: &Path,
    former_path: Option<&Path>,
) -> (InputSettings, LoadStatus, InputPresence) {
    match crate::save_store::read(path) {
        Ok(Some(contents)) => {
            let (settings, status) = parse_with_status(path, &contents);
            (settings, status, InputPresence::Primary)
        }
        Ok(None) => match former_path.and_then(read_former) {
            Some(former) => (former, LoadStatus::Clean, InputPresence::Former),
            None => (InputSettings::default_two_player(), LoadStatus::Clean, InputPresence::Default),
        },
        Err(error) if error.kind() == std::io::ErrorKind::InvalidData => {
            log::warn!(
                "Input settings {} is not valid UTF-8 ({}) — keeping read-only",
                path.display(),
                error
            );
            (InputSettings::default_two_player(), LoadStatus::Corrupt, InputPresence::Primary)
        }
        Err(error) => {
            log::warn!(
                "Could not read input settings {}: {} — using defaults",
                path.display(),
                error
            );
            (InputSettings::default_two_player(), LoadStatus::Unreadable, InputPresence::Default)
        }
    }
}

fn load_with_status_from(path: &Path, former_path: Option<&Path>) -> (InputSettings, LoadStatus) {
    let (settings, status, _) = load_with_former_and_presence(path, former_path);
    (settings, status)
}

fn parse_with_status(path: &Path, contents: &str) -> (InputSettings, LoadStatus) {
    match serde_json::from_str::<SettingsFile>(contents) {
        Ok(file) if is_supported_version(file.version) => (file.into(), LoadStatus::Clean),
        Ok(file) => {
            log::warn!(
                "Input settings {} has version {} (expected {}) — keeping read-only",
                path.display(),
                file.version,
                SETTINGS_VERSION
            );
            (
                InputSettings::default_two_player(),
                LoadStatus::UnsupportedVersion(file.version),
            )
        }
        Err(error) => {
            log::warn!(
                "Could not parse input settings {}: {} — keeping read-only",
                path.display(),
                error
            );
            (InputSettings::default_two_player(), LoadStatus::Corrupt)
        }
    }
}

/// Save input settings to `path` inside a slot lock, re-validating any existing
/// file's schema version before writing unless `force_replace` is explicitly true.
pub fn save_checked(
    path: &Path,
    settings: &InputSettings,
    force_replace: bool,
    bounded_wait: Option<Duration>,
) -> Result<(), InputSettingsError> {
    let run = || {
        if !force_replace {
            match crate::save_store::read(path) {
                Ok(None) => {}
                Ok(Some(existing)) => {
                    let (_, status) = parse_with_status(path, &existing);
                    if !status.is_writable() {
                        return Err(InputSettingsError::ProtectedSlot(status));
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::InvalidData => {
                    return Err(InputSettingsError::ProtectedSlot(LoadStatus::Corrupt));
                }
                Err(error) => return Err(InputSettingsError::Io(error)),
            }
        }
        let file = SettingsFile::from(settings);
        let json = serde_json::to_string_pretty(&file)?;
        crate::save_store::write(path, &json)?;
        Ok(())
    };
    match bounded_wait {
        Some(limit) => crate::save_store::with_slot_lock_bounded(path, limit, run),
        None => crate::save_store::with_slot_lock(path, run),
    }
}

/// Atomically reconcile or initialize an input slot inside a single slot lock:
/// re-reads disk state, validates schema version, and:
/// - if the primary file already exists on disk: adopts it when `!has_local_edits`,
///   or reconciles local edits onto it and writes when `has_local_edits`.
/// - if the primary file is absent: writes `local` when `has_local_edits || create_if_absent`,
///   otherwise returns the loaded defaults/former bindings without writing.
///
/// If the slot lock is busy (`WouldBlock`) or storage fails, returns `Err`
/// without mutating disk so the caller can retry later.
pub(crate) fn recover_and_save_input(
    path: &Path,
    former_path: Option<&Path>,
    local: &InputSettings,
    baseline: &InputSettings,
    has_local_edits: bool,
    create_if_absent: bool,
    bounded_wait: Option<Duration>,
) -> Result<(InputSettings, LoadStatus), InputSettingsError> {
    let run = || {
        let (mut fresh, status, presence) = load_with_former_and_presence(path, former_path);
        if status != LoadStatus::Clean {
            return Ok((local.clone(), status));
        }
        let effective_local_edits = has_local_edits || local.has_pending_recovery_intent();
        let mut merged = if presence == InputPresence::Primary {
            if !effective_local_edits {
                let _ = fresh.take_dirty();
                preserve_runtime_slots(&mut fresh, local);
                return Ok((fresh, LoadStatus::Clean));
            }
            let outcome = reconcile_recovered_input_checked(fresh, local, baseline);
            if !outcome.rejected_pad_transfers.is_empty() {
                log::warn!(
                    "Input recovery for {} skipped {} conflicting pad transfer(s) to avoid stranding players",
                    path.display(),
                    outcome.rejected_pad_transfers.len()
                );
            }
            outcome.settings
        } else {
            if !effective_local_edits && !create_if_absent {
                let _ = fresh.take_dirty();
                preserve_runtime_slots(&mut fresh, local);
                return Ok((fresh, LoadStatus::Clean));
            }
            if effective_local_edits && presence == InputPresence::Former {
                let outcome = reconcile_recovered_input_checked(fresh, local, baseline);
                if !outcome.rejected_pad_transfers.is_empty() {
                    log::warn!(
                        "Input migration recovery for {} skipped {} conflicting pad transfer(s)",
                        path.display(),
                        outcome.rejected_pad_transfers.len()
                    );
                }
                outcome.settings
            } else {
                local.clone()
            }
        };
        let file = SettingsFile::from(&merged);
        let json = serde_json::to_string_pretty(&file)?;
        crate::save_store::write(path, &json)?;
        let _ = merged.take_dirty();
        Ok((merged, LoadStatus::Clean))
    };
    match bounded_wait {
        Some(limit) => crate::save_store::with_slot_lock_bounded(path, limit, run),
        None => crate::save_store::with_slot_lock(path, run),
    }
}

/// Parameters for non-destructive exit/pagehide input flushing.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) struct ExitInputFlush<'a> {
    pub(crate) path: &'a Path,
    pub(crate) former_path: Option<&'a Path>,
    pub(crate) local: &'a InputSettings,
    pub(crate) baseline: &'a InputSettings,
    pub(crate) has_local_edits: bool,
    pub(crate) was_unreadable: bool,
    pub(crate) create_if_absent: bool,
    pub(crate) force_replace: bool,
}

/// Non-destructive exit/pagehide flush for input bindings: when the slot was
/// `Unreadable` or awaiting first-run creation and not force-replaced, performs
/// locked read, validation, reconciliation, and write in one transaction.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn flush_input_for_exit(flush: &ExitInputFlush<'_>) -> Result<(), InputSettingsError> {
    if (flush.was_unreadable || flush.create_if_absent) && !flush.force_replace {
        let (_, status) = recover_and_save_input(
            flush.path,
            flush.former_path,
            flush.local,
            flush.baseline,
            flush.has_local_edits,
            flush.create_if_absent,
            None,
        )?;
        if status != LoadStatus::Clean {
            return Err(InputSettingsError::ProtectedSlot(status));
        }
        return Ok(());
    }
    save_checked(flush.path, flush.local, flush.force_replace, None)
}

/// Save input settings to `path` as pretty JSON through the [`crate::save_store`]
/// seam (native: atomic file write, parents created; web: localStorage).
pub fn save(path: &Path, settings: &InputSettings) -> Result<(), InputSettingsError> {
    let file = SettingsFile::from(settings);
    let json = serde_json::to_string_pretty(&file)?;
    crate::save_store::write(path, &json)?;
    Ok(())
}

#[cfg(test)]
mod legacy_tests;
#[cfg(test)]
mod provenance_tests;
#[cfg(test)]
mod reconcile_tests;
#[cfg(test)]
mod recovery_tests;
#[cfg(test)]
mod reorder_tests;
#[cfg(test)]
mod sharing_tests;
#[cfg(test)]
mod swap_mark_tests;
#[cfg(test)]
mod tests;
