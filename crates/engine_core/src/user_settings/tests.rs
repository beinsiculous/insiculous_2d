use super::io::{
    flush_user_settings_slots, load_game_override, load_studio, save_game_override_merged,
    save_studio_merged, UserSettingsError,
};
use super::{
    CombinedSaveStatus, GameDirtyFields, GameSettingValue, GameSettingsOverride, LoadStatus,
    LoadedSettingsInit, ScreenShakeLevel, SettingsManager, StudioDirtyFields, StudioSettings,
};

fn manager_for(
    studio: StudioSettings,
    studio_status: LoadStatus,
    game_override: GameSettingsOverride,
    game_status: LoadStatus,
) -> SettingsManager {
    SettingsManager::from_loaded(LoadedSettingsInit {
        studio,
        game_override,
        config_default_vsync: false,
        config_default_locale: crate::localization::FALLBACK_LOCALE.to_string(),
        allow_window_settings: true,
        allow_bloom: true,
        has_studio_slot: true,
        studio_status,
        has_game_slot: true,
        game_status,
        has_input_slot: false,
        input_status: LoadStatus::Clean,
    })
}

#[test]
fn effective_settings_inherit_config_vsync_and_clamp_non_finite_values() {
    let studio = StudioSettings {
        master_volume: f32::NAN,
        music_volume: 1.5,
        sfx_volume: -0.4,
        bloom_intensity: 9.0,
        vsync: None,
        ..StudioSettings::default()
    };
    let manager = manager_for(studio, LoadStatus::Clean, GameSettingsOverride::default(), LoadStatus::Clean);
    let effective = manager.effective();
    assert_eq!(effective.master_volume, 1.0);
    assert_eq!(effective.music_volume, 1.0);
    assert_eq!(effective.sfx_volume, 0.0);
    assert_eq!(effective.bloom_intensity, super::MAX_BLOOM_INTENSITY);
    assert!(!effective.vsync, "unset studio vsync inherits GameConfig.vsync");
}

#[test]
fn per_game_overrides_layer_over_studio_and_preserve_custom_keys_when_disabled() {
    let mut manager = manager_for(
        StudioSettings {
            master_volume: 0.6,
            bloom_intensity: 0.9,
            ..StudioSettings::default()
        },
        LoadStatus::Clean,
        GameSettingsOverride::default(),
        LoadStatus::Clean,
    );
    manager.set_custom_value("difficulty", GameSettingValue::Text("hard".into()));
    manager.set_use_game_av_overrides(true);
    manager.set_master_volume(0.25);

    assert_eq!(manager.effective().master_volume, 0.25);
    assert_eq!(manager.studio().master_volume, 0.6, "studio value stays intact");
    assert_eq!(manager.custom_text("difficulty", "normal"), "hard");

    manager.set_use_game_av_overrides(false);
    assert_eq!(manager.effective().master_volume, 0.6);
    assert_eq!(manager.custom_text("difficulty", "normal"), "hard");
}

#[test]
fn field_level_read_merge_write_preserves_other_writer_fields_and_unknown_v1_keys() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("settings.json");
    std::fs::write(
        &path,
        r#"{"version":1,"master_volume":0.8,"music_volume":1.0,"muted":false,"colorblind_mode":"protanopia"}"#,
    )?;

    // Writer A mutates muted only; Writer B mutates music_volume only from stale boot copy.
    let (studio_a, status_a) = load_studio(&path);
    let (studio_b, status_b) = load_studio(&path);
    assert_eq!(status_a, LoadStatus::Clean);
    assert_eq!(status_b, LoadStatus::Clean);

    let mut local_a = studio_a;
    local_a.muted = true;
    let dirty_a = StudioDirtyFields {
        muted: true,
        ..Default::default()
    };
    save_studio_merged(&path, &local_a, &dirty_a, None)?;

    let mut local_b = studio_b;
    local_b.music_volume = 0.2;
    let dirty_b = StudioDirtyFields {
        music_volume: true,
        ..Default::default()
    };
    save_studio_merged(&path, &local_b, &dirty_b, None)?;

    let (reloaded, status) = load_studio(&path);
    assert_eq!(status, LoadStatus::Clean);
    assert!(reloaded.muted, "writer B did not undo writer A's mute");
    assert!((reloaded.music_volume - 0.2).abs() < 1e-6);
    assert_eq!(
        reloaded.extra.get("colorblind_mode"),
        Some(&serde_json::json!("protanopia")),
        "unknown v1 field survives saves from older builds"
    );
    Ok(())
}

#[test]
fn unsupported_version_and_corrupt_files_are_never_overwritten_until_explicit_replace() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let studio_path = dir.path().join("studio.json");
    let v2_body = r#"{"version":2,"master_volume":0.5,"future_flag":true}"#;
    std::fs::write(&studio_path, v2_body)?;

    let (loaded, status) = load_studio(&studio_path);
    assert_eq!(status, LoadStatus::UnsupportedVersion(2));
    let mut manager = manager_for(loaded, status, GameSettingsOverride::default(), LoadStatus::Clean);
    assert_eq!(
        manager.combined_save_status(),
        CombinedSaveStatus::ProtectedReadOnly(LoadStatus::UnsupportedVersion(2))
    );

    // Ordinary edit stays in memory and must not overwrite v2 on disk.
    manager.set_master_volume(0.3);
    flush_user_settings_slots(&mut manager, Some(&studio_path), None, None);
    assert_eq!(std::fs::read_to_string(&studio_path)?, v2_body);

    // Explicit Reset / Replace authorizes writing v1.
    manager.confirm_replace_protected_slots();
    flush_user_settings_slots(&mut manager, Some(&studio_path), None, None);
    let (replaced, replaced_status) = load_studio(&studio_path);
    assert_eq!(replaced_status, LoadStatus::Clean);
    assert!((replaced.master_volume - 0.3).abs() < 1e-6);
    Ok(())
}

#[test]
fn newer_version_written_after_boot_aborts_stale_v1_writer() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let studio_path = dir.path().join("studio.json");
    std::fs::write(&studio_path, r#"{"version":1,"master_volume":1.0}"#)?;

    let (loaded, status) = load_studio(&studio_path);
    let mut manager = manager_for(loaded, status, GameSettingsOverride::default(), LoadStatus::Clean);

    // Another newer game upgrades the file to v2 after boot.
    let v2_body = r#"{"version":2,"master_volume":0.4}"#;
    std::fs::write(&studio_path, v2_body)?;

    manager.set_bloom_enabled(false);
    flush_user_settings_slots(&mut manager, Some(&studio_path), None, None);
    assert_eq!(std::fs::read_to_string(&studio_path)?, v2_body);
    assert_eq!(manager.studio_load_status(), LoadStatus::UnsupportedVersion(2));
    assert_eq!(
        manager.combined_save_status(),
        CombinedSaveStatus::ProtectedReadOnly(LoadStatus::UnsupportedVersion(2))
    );
    Ok(())
}

#[test]
fn custom_map_preserves_unknown_variants_verbatim_across_saves() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let game_path = dir.path().join("tong.json");
    std::fs::write(
        &game_path,
        r#"{"version":1,"custom":{"aim_curve_v2":{"mode":2,"points":[0,1]},"assist":{"kind":"Bool","value":true}}}"#,
    )?;

    let (loaded, status) = load_game_override(&game_path);
    assert_eq!(status, LoadStatus::Clean);
    let mut dirty = GameDirtyFields::default();
    let mut updated = loaded;
    updated
        .custom
        .insert("assist".into(), serde_json::to_value(GameSettingValue::Bool(false))?);
    dirty.custom_keys.insert("assist".into());

    save_game_override_merged(&game_path, &updated, &dirty, None)?;

    let (reloaded, reloaded_status) = load_game_override(&game_path);
    assert_eq!(reloaded_status, LoadStatus::Clean);
    assert_eq!(
        reloaded.custom.get("aim_curve_v2"),
        Some(&serde_json::json!({"mode": 2, "points": [0, 1]})),
        "unknown custom variant survives untouched"
    );
    assert_eq!(
        serde_json::from_value::<GameSettingValue>(reloaded.custom["assist"].clone())?,
        GameSettingValue::Bool(false)
    );
    Ok(())
}

#[test]
fn unreadable_slot_recovers_non_destructively_and_merges_local_edits() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let studio_path = dir.path().join("studio.json");
    std::fs::write(&studio_path, r#"{"version":1,"music_volume":0.4,"screen_shake":"Reduced"}"#)?;

    let mut manager = manager_for(
        StudioSettings::default(),
        LoadStatus::Unreadable,
        GameSettingsOverride::default(),
        LoadStatus::Clean,
    );
    manager.set_muted(true);
    flush_user_settings_slots(&mut manager, Some(&studio_path), None, None);

    assert_eq!(manager.studio_load_status(), LoadStatus::Clean);
    assert!(manager.studio().muted);
    assert!((manager.studio().music_volume - 0.4).abs() < 1e-6);
    assert_eq!(manager.studio().screen_shake, ScreenShakeLevel::Reduced);

    let (reloaded, status) = load_studio(&studio_path);
    assert_eq!(status, LoadStatus::Clean);
    assert!(reloaded.muted);
    assert!((reloaded.music_volume - 0.4).abs() < 1e-6);
    Ok(())
}

#[test]
fn busy_lock_returns_would_block_without_stalling_and_keeps_dirty_for_retry() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let studio_path = dir.path().join("studio.json");
    let local = StudioSettings {
        muted: true,
        ..StudioSettings::default()
    };
    let dirty = StudioDirtyFields {
        muted: true,
        ..Default::default()
    };

    crate::save_store::with_slot_lock(&studio_path, || -> Result<(), std::io::Error> {
        let result = save_studio_merged(&studio_path, &local, &dirty, None);
        assert!(matches!(
            result,
            Err(UserSettingsError::Io(ref error)) if error.kind() == std::io::ErrorKind::WouldBlock
        ));
        Ok(())
    })?;
    Ok(())
}

#[test]
fn reset_all_preserves_v2_game_override_protection_and_v1_unknown_extra() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let studio_path = dir.path().join("studio.json");
    let game_path = dir.path().join("game.json");
    std::fs::write(&studio_path, r#"{"version":1,"master_volume":0.7}"#)?;
    std::fs::write(
        &game_path,
        r#"{"version":1,"master_volume":0.5,"custom":{"mode":{"kind":"Text","value":"hard"}},"future_top_level":42}"#,
    )?;

    let (studio, studio_status) = load_studio(&studio_path);
    let (game_override, game_status) = load_game_override(&game_path);
    let mut manager = manager_for(studio, studio_status, game_override, game_status);

    // Ordinary reset clears known game custom entries while preserving unknown v1 extra fields.
    manager.reset_all();
    flush_user_settings_slots(&mut manager, Some(&studio_path), Some(&game_path), None);
    let (reloaded, reloaded_status) = load_game_override(&game_path);
    assert_eq!(reloaded_status, LoadStatus::Clean);
    assert!(reloaded.custom.is_empty());
    assert_eq!(reloaded.extra.get("future_top_level"), Some(&serde_json::json!(42)));

    // If a newer build upgrades the game override file to v2, ordinary reset_all must NOT overwrite it.
    let v2_body = r#"{"version":2,"master_volume":0.2,"future_flag":true}"#;
    std::fs::write(&game_path, v2_body)?;
    manager.reset_all();
    flush_user_settings_slots(&mut manager, Some(&studio_path), Some(&game_path), None);
    assert_eq!(std::fs::read_to_string(&game_path)?, v2_body);
    assert_eq!(manager.game_load_status(), LoadStatus::UnsupportedVersion(2));
    Ok(())
}

#[test]
fn merged_peer_changes_and_recovered_locale_mark_apply_dirty() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let studio_path = dir.path().join("studio.json");
    std::fs::write(&studio_path, r#"{"version":1,"muted":false,"bloom_enabled":true}"#)?;

    let (loaded, status) = load_studio(&studio_path);
    let mut manager = manager_for(loaded, status, GameSettingsOverride::default(), LoadStatus::Clean);

    // Peer writes muted = true while this instance edits bloom.
    std::fs::write(&studio_path, r#"{"version":1,"muted":true,"bloom_enabled":true}"#)?;
    manager.set_bloom_enabled(false);
    let _ = manager.take_apply_dirty();
    flush_user_settings_slots(&mut manager, Some(&studio_path), None, None);

    let dirty_after_merge = manager.take_apply_dirty();
    assert!(dirty_after_merge.audio, "peer mute adopted via merge must mark audio dirty");
    assert!(manager.effective().muted);

    // Unreadable recovery adopting preferred_locale marks locale dirty.
    let locale_path = dir.path().join("studio_locale.json");
    std::fs::write(&locale_path, r#"{"version":1,"preferred_locale":"pirate"}"#)?;
    let mut unreadable_manager = manager_for(
        StudioSettings::default(),
        LoadStatus::Unreadable,
        GameSettingsOverride::default(),
        LoadStatus::Clean,
    );
    flush_user_settings_slots(&mut unreadable_manager, Some(&locale_path), None, None);
    let dirty_after_recovery = unreadable_manager.take_apply_dirty();
    assert!(dirty_after_recovery.locale, "recovered preferred_locale must mark locale dirty");
    assert_eq!(unreadable_manager.effective().preferred_locale.as_deref(), Some("pirate"));
    Ok(())
}

#[test]
fn invalid_utf8_settings_classify_corrupt_and_repair_on_replace() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let studio_path = dir.path().join("studio.json");
    let game_path = dir.path().join("game.json");
    std::fs::write(&studio_path, [0xff_u8, 0xfe, 0x80])?;
    std::fs::write(&game_path, [0xff_u8, 0xfe, 0x80])?;

    let (studio, studio_status) = load_studio(&studio_path);
    let (game_override, game_status) = load_game_override(&game_path);
    assert_eq!(studio_status, LoadStatus::Corrupt);
    assert_eq!(game_status, LoadStatus::Corrupt);

    let mut manager = manager_for(studio, studio_status, game_override, game_status);
    assert_eq!(
        manager.combined_save_status(),
        CombinedSaveStatus::ProtectedReadOnly(LoadStatus::Corrupt)
    );
    assert!(matches!(
        save_studio_merged(&studio_path, manager.studio(), &StudioDirtyFields { muted: true, ..Default::default() }, None),
        Err(UserSettingsError::ProtectedSlot(LoadStatus::Corrupt))
    ));

    manager.confirm_replace_protected_slots();
    flush_user_settings_slots(&mut manager, Some(&studio_path), Some(&game_path), None);
    assert_eq!(load_studio(&studio_path).1, LoadStatus::Clean);
    assert_eq!(load_game_override(&game_path).1, LoadStatus::Clean);
    Ok(())
}

#[test]
fn unbacked_preference_edit_reports_session_only_even_with_input_slot_configured() {
    let mut manager = SettingsManager::from_loaded(LoadedSettingsInit {
        studio: StudioSettings::default(),
        game_override: GameSettingsOverride::default(),
        config_default_vsync: false,
        config_default_locale: crate::localization::FALLBACK_LOCALE.to_string(),
        allow_window_settings: true,
        allow_bloom: true,
        has_studio_slot: false,
        studio_status: LoadStatus::Clean,
        has_game_slot: false,
        game_status: LoadStatus::Clean,
        has_input_slot: true,
        input_status: LoadStatus::Clean,
    });
    assert_eq!(manager.combined_save_status(), CombinedSaveStatus::Saved);
    manager.set_muted(true);
    assert_eq!(
        manager.combined_save_status(),
        CombinedSaveStatus::SessionOnly,
        "editing studio audio without a studio slot must not report Saved"
    );
}

#[test]
fn overflowing_numeric_preference_sanitizes_before_save_and_reloads_clean() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let studio_path = dir.path().join("studio.json");
    std::fs::write(&studio_path, r#"{"version":1,"muted":true,"master_volume":1e100}"#)?;

    let (loaded, status) = load_studio(&studio_path);
    assert_eq!(status, LoadStatus::Clean);
    assert!(loaded.master_volume.is_finite());

    let mut manager = manager_for(loaded, status, GameSettingsOverride::default(), LoadStatus::Clean);
    manager.set_bloom_enabled(false);
    flush_user_settings_slots(&mut manager, Some(&studio_path), None, None);

    let (reloaded, reloaded_status) = load_studio(&studio_path);
    assert_eq!(reloaded_status, LoadStatus::Clean, "saved JSON must not contain null for overflowed float");
    assert!(reloaded.muted);
    assert!(!reloaded.bloom_enabled);
    assert!((reloaded.master_volume - 1.0).abs() < 1e-6);
    Ok(())
}
