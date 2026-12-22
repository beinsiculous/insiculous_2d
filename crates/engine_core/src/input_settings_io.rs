//! Load/save for player input bindings ([`InputSettings`]).
//!
//! The on-disk shape is a versioned JSON DTO with bindings stored as sorted
//! entry lists (not maps), so the file diffs cleanly and stays hand-editable.
//! Robustness contract: a missing file writes the defaults (hand-edit
//! rebinding works without a UI); a corrupt or wrong-version file logs a
//! warning and falls back to defaults — loading never panics.

use std::path::Path;
use std::time::Duration;

use input::{GameAction, InputSettings, PlayerBindings, PlayerId, PlayerSource};
use serde::{Deserialize, Serialize};

use crate::user_settings::LoadStatus;

/// Current settings-file schema version.
const SETTINGS_VERSION: u32 = 1;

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
}

#[derive(Debug, Serialize, Deserialize)]
struct SettingsFile {
    version: u32,
    players: Vec<PlayerEntry>,
}

impl From<&InputSettings> for SettingsFile {
    fn from(settings: &InputSettings) -> Self {
        let players = (0..settings.player_count() as u8)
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
        Ok(file) if file.version == SETTINGS_VERSION => Some(file.into()),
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

/// Reconcile local input edits made while a slot was `Unreadable` onto `fresh`
/// recovered bindings by replaying only players' pads and actions that diverged
/// from the `baseline` defaults the runner booted with.
pub(crate) fn reconcile_recovered_input(
    fresh: InputSettings,
    local: &InputSettings,
    baseline: &InputSettings,
) -> InputSettings {
    let player_count = fresh.player_count().max(local.player_count());
    let mut players: Vec<PlayerBindings> = (0..player_count)
        .map(|index| {
            let player_id = PlayerId(index as u8);
            fresh
                .player(player_id)
                .cloned()
                .unwrap_or_else(PlayerBindings::new)
        })
        .collect();

    let mut changed_pads: Vec<(usize, Option<u32>)> = Vec::new();
    let mut pad_only_edited_actions: Vec<(usize, GameAction)> = Vec::new();
    for (index, merged_player) in players.iter_mut().enumerate() {
        let player_id = PlayerId(index as u8);
        let Some(local_player) = local.player(player_id) else {
            continue;
        };
        let baseline_player = baseline.player(player_id);
        let baseline_pad = baseline_player.and_then(PlayerBindings::pad);
        let mut pad_requested = false;
        if local_player.pad() != baseline_pad {
            changed_pads.push((index, local_player.pad()));
            pad_requested = true;
        }

        let mut actions: Vec<GameAction> = local_player
            .all_bindings()
            .map(|(action, _)| action)
            .collect();
        if let Some(base) = baseline_player {
            for (action, _) in base.all_bindings() {
                if !actions.contains(&action) {
                    actions.push(action);
                }
            }
        }
        for action in actions {
            let local_sources = local_player.bindings(action);
            let baseline_sources = baseline_player.map_or(&[][..], |base| base.bindings(action));
            if local_sources != baseline_sources {
                let existing: Vec<PlayerSource> = merged_player.bindings(action).to_vec();
                for source in existing {
                    merged_player.unbind(action, &source);
                }
                for &source in local_sources {
                    merged_player.bind(action, source);
                }
                let is_pad_only = !local_sources.is_empty()
                    && local_sources
                        .iter()
                        .all(|source| matches!(source, PlayerSource::PadButton(_) | PlayerSource::PadAxis(_, _)));
                if is_pad_only {
                    pad_only_edited_actions.push((index, action));
                    if !pad_requested && merged_player.pad().is_none() && local_player.pad().is_some() {
                        changed_pads.push((index, local_player.pad()));
                        pad_requested = true;
                    }
                }
            }
        }
    }

    // Reconcile changed pad assignments transactionally: swap when another player
    // owns the target pad, and reject any transfer that would leave a gamepad-only
    // player with no usable controls.
    for (index, desired_pad) in changed_pads {
        let previous_pad = players[index].pad();
        if previous_pad == desired_pad {
            continue;
        }
        match desired_pad {
            None => {
                if player_can_drop_pad(&players[index]) {
                    players[index].set_pad(None);
                }
            }
            Some(target_pad) => {
                let conflicting_owner = players
                    .iter()
                    .enumerate()
                    .find(|(other_index, player)| *other_index != index && player.pad() == Some(target_pad))
                    .map(|(other_index, _)| other_index);
                if let Some(other_index) = conflicting_owner {
                    if previous_pad.is_some() || player_can_drop_pad(&players[other_index]) {
                        players[other_index].set_pad(previous_pad);
                        players[index].set_pad(Some(target_pad));
                    }
                } else {
                    players[index].set_pad(Some(target_pad));
                }
            }
        }
    }

    // Never persist a locally edited pad-only action on a player whose merged
    // pad remained None (for example if the required pad was locked to a
    // gamepad-only peer): restore that action's recovered bindings instead.
    for (index, action) in pad_only_edited_actions {
        if players[index].pad().is_none() {
            let existing: Vec<PlayerSource> = players[index].bindings(action).to_vec();
            for source in existing {
                players[index].unbind(action, &source);
            }
            if let Some(fresh_player) = fresh.player(PlayerId(index as u8)) {
                for &source in fresh_player.bindings(action) {
                    players[index].bind(action, source);
                }
            }
        }
    }

    InputSettings::from_players(players)
}

/// Whether clearing `player`'s gamepad assignment leaves every bound gameplay
/// action with at least one keyboard or mouse source.
fn player_can_drop_pad(player: &PlayerBindings) -> bool {
    player.all_bindings().all(|(action, sources)| {
        action == GameAction::Menu
            || sources.is_empty()
            || sources
                .iter()
                .any(|source| matches!(source, PlayerSource::Keyboard(_) | PlayerSource::Mouse(_)))
    })
}

fn load_with_status_from(path: &Path, former_path: Option<&Path>) -> (InputSettings, LoadStatus) {
    let (settings, status, _) = load_with_former_and_presence(path, former_path);
    (settings, status)
}

fn parse_with_status(path: &Path, contents: &str) -> (InputSettings, LoadStatus) {
    match serde_json::from_str::<SettingsFile>(contents) {
        Ok(file) if file.version == SETTINGS_VERSION => (file.into(), LoadStatus::Clean),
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
        let mut merged = if presence == InputPresence::Primary {
            if !has_local_edits {
                let _ = fresh.take_dirty();
                return Ok((fresh, LoadStatus::Clean));
            }
            reconcile_recovered_input(fresh, local, baseline)
        } else {
            if !has_local_edits && !create_if_absent {
                let _ = fresh.take_dirty();
                return Ok((fresh, LoadStatus::Clean));
            }
            if has_local_edits && presence == InputPresence::Former {
                reconcile_recovered_input(fresh, local, baseline)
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
mod tests;
