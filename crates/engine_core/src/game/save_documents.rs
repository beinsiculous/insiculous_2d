//! The save documents a game runs with, opened from its `GameConfig`: the
//! achievements, the high scores and the player input bindings, each persisted
//! when the config names a save path and in memory otherwise. A config that also
//! names a former path — where a renamed game saved before — folds that slot in.

use std::path::Path;

use input::InputSettings;

use crate::achievements::AchievementManager;
use crate::game_config::GameConfig;
use crate::input_settings_io::{load_with_former_and_presence, InputPresence};
use crate::scores::Scores;
use crate::user_settings::io::{load_game_override, load_studio};
use crate::user_settings::{
    GameSettingsOverride, LoadStatus, LoadedSettingsInit, SettingsManager, StudioSettings,
};

/// The save documents `GameRunner` owns.
pub(super) struct SaveDocuments {
    pub(super) achievements: AchievementManager,
    pub(super) scores: Scores,
    pub(super) player_input: InputSettings,
    pub(super) settings: SettingsManager,
}

/// Clear all persisted save/preference slots and pin locale to the fallback
/// before running `--achievements-manifest`, guaranteeing exports perform zero
/// disk/storage reads or writes and emit English names.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn clear_for_manifest_export(config: &mut GameConfig) {
    config.achievement_save_path = None;
    config.score_save_path = None;
    config.input_settings_path = None;
    config.studio_settings_path = None;
    config.game_settings_path = None;
    config.former_achievement_save_path = None;
    config.former_score_save_path = None;
    config.former_input_settings_path = None;
    config.locale = crate::localization::FALLBACK_LOCALE.to_string();
}

/// Open each document from its save path, with its former path when the config
/// carries one. A former path without a save path is ignored: there is nowhere
/// to fold it into.
pub(super) fn open_save_documents(config: &GameConfig) -> SaveDocuments {
    let achievements = match (&config.achievement_save_path, &config.former_achievement_save_path) {
        (Some(path), Some(former_path)) => AchievementManager::with_save_path_and_former(path, former_path),
        (Some(path), None) => AchievementManager::with_save_path(path),
        (None, _) => AchievementManager::in_memory(),
    };
    let scores = match (&config.score_save_path, &config.former_score_save_path) {
        (Some(path), Some(former_path)) => Scores::with_save_path_and_former(path, former_path),
        (Some(path), None) => Scores::with_save_path(path),
        (None, _) => Scores::in_memory(),
    };
    let default_input = || {
        if config.default_bindings.is_empty() {
            InputSettings::default_two_player()
        } else {
            InputSettings::from_players(config.default_bindings.clone())
        }
    };
    let (mut player_input, input_status, queue_initial_input_write) =
        match &config.input_settings_path {
            Some(path) => {
                let former = config.former_input_settings_path.as_deref().map(Path::new);
                let (loaded, status, presence) = load_with_former_and_presence(Path::new(path), former);
                // Keep loading side-effect-free while queuing first-run creation
                // (or former-slot migration) when the primary file is absent.
                let queue_write = status == LoadStatus::Clean && presence != InputPresence::Primary;
                let is_saved = status == LoadStatus::Clean && presence != InputPresence::Default;
                (if is_saved { loaded } else { default_input() }, status, queue_write)
            }
            None => (default_input(), LoadStatus::Clean, false),
        };
    if config.input_settings_path.is_none() {
        let _ = player_input.take_dirty();
    }

    let (studio, studio_status) = match &config.studio_settings_path {
        Some(path) => load_studio(Path::new(path)),
        None => (StudioSettings::default(), LoadStatus::Clean),
    };
    let (game_override, game_status) = match &config.game_settings_path {
        Some(path) => load_game_override(Path::new(path)),
        None => (GameSettingsOverride::default(), LoadStatus::Clean),
    };
    let mut settings = SettingsManager::from_loaded(LoadedSettingsInit {
        studio,
        game_override,
        config_default_vsync: config.vsync,
        config_default_locale: config.locale.clone(),
        allow_window_settings: config.allow_window_settings,
        allow_bloom: config.allow_bloom,
        has_studio_slot: config.studio_settings_path.is_some(),
        studio_status,
        has_game_slot: config.game_settings_path.is_some(),
        game_status,
        has_input_slot: config.input_settings_path.is_some(),
        input_status,
    });
    if queue_initial_input_write {
        settings.set_input_needs_initial_create(true);
        settings.set_input_boot_baseline(Some(player_input.clone()));
        settings.input_slot_mut().has_pending_write = true;
    } else if input_status == LoadStatus::Unreadable {
        settings.set_input_boot_baseline(Some(player_input.clone()));
    }
    SaveDocuments {
        achievements,
        scores,
        player_input,
        settings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use input::PlayerId;

    fn path_string(path: &Path) -> String {
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn a_games_own_default_controls_stand_in_for_a_save_and_never_over_one() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let fire = |key| input::PlayerSource::Keyboard(key);
        let mut defaults = input::default_player_template(0);
        defaults.bind(input::GameAction::Custom(0), fire(winit::keyboard::KeyCode::KeyF));
        let boot = |path: &Path| {
            open_save_documents(
                &GameConfig::new("Test")
                    .with_input_settings_path(path_string(path))
                    .with_default_bindings(vec![defaults.clone(), input::default_player_template(1)]),
            )
        };
        let label = |documents: &SaveDocuments| documents.player_input.prompt_label(PlayerId::P1, input::GameAction::Custom(0));

        let absent = boot(&dir.path().join("absent.json"));
        assert_eq!(label(&absent), "F");

        let unreadable = dir.path().join("a_directory.json");
        std::fs::create_dir(&unreadable)?;
        let unreadable = boot(&unreadable);
        assert_eq!(label(&unreadable), "F");
        let baseline = unreadable.settings.input_boot_baseline().expect("recovery compares with the boot");
        assert_eq!(baseline.prompt_label(PlayerId::P1, input::GameAction::Custom(0)), "F");

        let saved = dir.path().join("saved.json");
        let mut chosen = InputSettings::from_players(vec![defaults.clone()]);
        chosen.rebind_with_swap(PlayerId::P1, input::GameAction::Custom(0), fire(winit::keyboard::KeyCode::KeyU)).expect("free");
        crate::input_settings_io::save(&saved, &chosen)?;
        assert_eq!(label(&boot(&saved)), "U");
        Ok(())
    }

    #[test]
    fn a_renamed_game_boots_holding_everything_its_former_slots_saved() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let former_achievements = dir.path().join("old_achievements.json");
        let former_scores = dir.path().join("old_scores.json");
        let former_input = dir.path().join("old_input.json");
        std::fs::write(&former_achievements, r#"{"unlocks":{"first_win":{"unlocked_at":5}}}"#)?;
        std::fs::write(&former_scores, r#"{"modes":{"solo":[{"score":120,"at":5}]}}"#)?;
        let mut remapped = InputSettings::default_two_player();
        remapped.assign_pad(PlayerId::P2, Some(3));
        crate::input_settings_io::save(&former_input, &remapped)?;

        let config = GameConfig::new("Renamed")
            .with_achievement_save_path(path_string(&dir.path().join("achievements.json")))
            .with_score_save_path(path_string(&dir.path().join("scores.json")))
            .with_input_settings_path(path_string(&dir.path().join("input.json")))
            .with_former_achievement_save_path(path_string(&former_achievements))
            .with_former_score_save_path(path_string(&former_scores))
            .with_former_input_settings_path(path_string(&former_input));

        let documents = open_save_documents(&config);

        assert!(documents.achievements.is_unlocked("first_win"));
        assert_eq!(documents.scores.best("solo"), Some(120));
        assert_eq!(documents.player_input.pad_of(PlayerId::P2), Some(3));
        Ok(())
    }

    #[test]
    fn a_config_without_former_paths_opens_only_its_own_slots() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let config = GameConfig::new("Plain")
            .with_achievement_save_path(path_string(&dir.path().join("achievements.json")))
            .with_score_save_path(path_string(&dir.path().join("scores.json")));

        let documents = open_save_documents(&config);

        assert!(!documents.achievements.is_unlocked("first_win"));
        assert_eq!(documents.scores.best("solo"), None);
        assert_eq!(documents.player_input.pad_of(PlayerId::P2), Some(1), "no input path: in-memory defaults");
        Ok(())
    }
}
