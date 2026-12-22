//! Headless integration tests for the settings lifecycle: pre/post-init
//! mute guarantee, startup locale before achievement registration, modal key
//! suppression, `Strings::tr_or`, and version-checked input persistence.

use std::path::Path;

use engine_core::input_settings_io::{load_with_status, save_checked, InputSettingsError};
use engine_core::prelude::*;
use engine_core::test_support::{GameHarness, InputEvent};
use input::PlayerSource;

struct MuteProbeGame {
    muted_on_init_entry: bool,
    effective_master_after_init_override: f32,
    observed_post_init_master: f32,
    observed_post_init_muted: bool,
}

impl Default for MuteProbeGame {
    fn default() -> Self {
        Self {
            muted_on_init_entry: false,
            effective_master_after_init_override: -1.0,
            observed_post_init_master: -1.0,
            observed_post_init_muted: false,
        }
    }
}

impl Game for MuteProbeGame {
    fn init(&mut self, ctx: &mut GameContext) {
        self.muted_on_init_entry = ctx.audio.is_muted();
        // A game setting master volume during init must not defeat saved mute.
        ctx.audio.set_master_volume(0.95);
        self.effective_master_after_init_override = ctx.audio.effective_master_volume();
    }

    fn update(&mut self, ctx: &mut GameContext) {
        self.observed_post_init_master = ctx.audio.master_volume();
        self.observed_post_init_muted = ctx.audio.is_muted();
    }
}

#[test]
fn saved_mute_stays_silent_throughout_init_even_when_game_sets_master_volume() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let studio_path = dir.path().join("studio.json");
    std::fs::write(&studio_path, r#"{"version":1,"muted":true,"master_volume":0.45}"#)?;

    let config = GameConfig::new("MuteProbe")
        .with_studio_settings_path(studio_path.to_string_lossy());
    let mut harness = GameHarness::new(MuteProbeGame::default(), config);
    harness.step(1.0 / 60.0, &[]);

    assert!(harness.game().muted_on_init_entry, "mute applied before Game::init");
    assert_eq!(
        harness.game().effective_master_after_init_override,
        0.0,
        "set_master_volume inside init cannot unmute"
    );
    assert!(harness.game().observed_post_init_muted);
    assert!((harness.game().observed_post_init_master - 0.45).abs() < 1e-6);
    Ok(())
}

struct LocaleProbeGame {
    registered_locale: std::cell::RefCell<String>,
}

impl Default for LocaleProbeGame {
    fn default() -> Self {
        Self {
            registered_locale: std::cell::RefCell::new(String::new()),
        }
    }
}

impl Game for LocaleProbeGame {
    fn register_achievements(&self, _achievements: &mut AchievementManager, strings: &Strings) {
        *self.registered_locale.borrow_mut() = strings.current_locale().to_string();
    }

    fn update(&mut self, _ctx: &mut GameContext) {}
}

#[test]
fn preferred_locale_applies_before_register_achievements_when_shipped() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let locales_dir = dir.path().join("locales");
    std::fs::create_dir_all(&locales_dir)?;
    std::fs::write(
        locales_dir.join("en.ron"),
        r#"LocaleFile(version: 1, display_name: "English", strings: {"settings.title": "Settings"})"#,
    )?;
    std::fs::write(
        locales_dir.join("pirate.ron"),
        r#"LocaleFile(version: 1, display_name: "Pirate", strings: {"settings.title": "Ship Riggin'"})"#,
    )?;
    let studio_path = dir.path().join("studio.json");
    std::fs::write(&studio_path, r#"{"version":1,"preferred_locale":"pirate"}"#)?;

    let config = GameConfig::new("LocaleProbe")
        .with_asset_base_path(dir.path().to_string_lossy())
        .with_studio_settings_path(studio_path.to_string_lossy());
    let harness = GameHarness::new(LocaleProbeGame::default(), config);
    assert_eq!(harness.game().registered_locale.borrow().as_str(), "pirate");

    // Verify Strings::tr_or falls back without error when a key is missing.
    let strings = Strings::load_dir(&locales_dir);
    assert_eq!(strings.tr_or("settings.title", "Fallback"), "Settings");
    assert_eq!(strings.tr_or("settings.unknown", "Audio"), "Audio");
    Ok(())
}

struct ModalProbeGame {
    hold_modal: bool,
    key_press_callbacks: usize,
}

impl Game for ModalProbeGame {
    fn update(&mut self, ctx: &mut GameContext) {
        if self.hold_modal {
            ctx.request_modal_input_capture();
        }
    }

    fn on_key_pressed(&mut self, _key: KeyCode, _ctx: &mut GameContext) {
        self.key_press_callbacks += 1;
    }
}

#[test]
fn modal_input_capture_suppresses_on_key_pressed_until_released() {
    let mut harness = GameHarness::new(
        ModalProbeGame {
            hold_modal: true,
            key_press_callbacks: 0,
        },
        GameConfig::new("ModalProbe"),
    );

    // Frame 1 requests modal input capture.
    harness.step(1.0 / 60.0, &[]);
    // Frame 2 delivers a key press while modal capture is active from frame 1, then releases capture.
    harness.game_mut().hold_modal = false;
    harness.step(1.0 / 60.0, &[InputEvent::KeyPressed(KeyCode::Space)]);
    assert_eq!(
        harness.game().key_press_callbacks,
        0,
        "key press suppressed while modal capture is active"
    );

    // Frame 3 delivers a key press after modal capture was cleared; reaches on_key_pressed.
    harness.step(1.0 / 60.0, &[InputEvent::KeyPressed(KeyCode::Space)]);
    assert_eq!(harness.game().key_press_callbacks, 1);
}

#[test]
fn version_checked_input_save_protects_future_schema_until_forced() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let input_path = dir.path().join("input.json");
    let future_body = r#"{"version":99,"players":[]}"#;
    std::fs::write(&input_path, future_body)?;

    let (settings, status) = load_with_status(&input_path);
    assert_eq!(status, LoadStatus::UnsupportedVersion(99));

    let refused = save_checked(&input_path, &settings, false, None);
    assert!(matches!(
        refused,
        Err(InputSettingsError::ProtectedSlot(LoadStatus::UnsupportedVersion(99)))
    ));
    assert_eq!(std::fs::read_to_string(&input_path)?, future_body);

    save_checked(&input_path, &settings, true, None)?;
    let (_, after_replace) = load_with_status(Path::new(&input_path));
    assert_eq!(after_replace, LoadStatus::Clean);
    Ok(())
}

#[derive(Default)]
struct RecoveryProbeGame {
    edit_p2_pad: Option<u32>,
    toggle_bloom: bool,
    confirm_replace: bool,
    observed_locale: String,
    observed_muted: bool,
    observed_p1_has_q: bool,
    observed_p2_pad: Option<u32>,
}

impl Game for RecoveryProbeGame {
    fn update(&mut self, ctx: &mut GameContext) {
        if let Some(pad) = self.edit_p2_pad.take() {
            ctx.players.assign_pad(PlayerId::P2, Some(pad));
        }
        if self.toggle_bloom {
            self.toggle_bloom = false;
            let next = !ctx.settings.effective().bloom_enabled;
            ctx.settings.set_bloom_enabled(next);
        }
        if self.confirm_replace {
            self.confirm_replace = false;
            ctx.settings.confirm_replace_protected_slots();
        }
        self.observed_locale = ctx.strings.current_locale().to_string();
        self.observed_muted = ctx.audio.is_muted();
        self.observed_p1_has_q = ctx
            .players
            .player(PlayerId::P1)
            .is_some_and(|p1| p1.bindings(GameAction::Action3).contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
        self.observed_p2_pad = ctx.players.pad_of(PlayerId::P2);
    }
}

#[test]
fn unreadable_input_recovers_saved_bindings_and_reconciles_local_edits() -> Result<(), Box<dyn std::error::Error>> {
    // Sub-case 1: no local edits -> recovered bindings become active immediately.
    let dir = tempfile::tempdir()?;
    let input_path = dir.path().join("input.json");
    std::fs::create_dir(&input_path)?;

    let config = GameConfig::new("InputRecover")
        .with_input_settings_path(input_path.to_string_lossy());
    let mut harness = GameHarness::new(RecoveryProbeGame::default(), config);
    harness.step(1.0 / 60.0, &[]);
    assert!(!harness.game().observed_p1_has_q);

    // Replace unreadable directory with a real saved file containing custom P1 Action3 = KeyQ.
    std::fs::remove_dir(&input_path)?;
    let mut saved = InputSettings::default_two_player();
    if let Some(p1) = saved.player_mut(PlayerId::P1) {
        p1.bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ));
    }
    engine_core::input_settings_io::save(&input_path, &saved)?;

    // Advance past retry backoff so recovery runs, then step once more to observe live bindings.
    harness.step(3.0, &[]);
    harness.step(1.0 / 60.0, &[]);
    assert!(harness.game().observed_p1_has_q, "recovered custom binding must become active");

    // Sub-case 2: local pad edit made while unreadable reconciles with recovered custom bindings.
    let dir2 = tempfile::tempdir()?;
    let input_path2 = dir2.path().join("input.json");
    std::fs::create_dir(&input_path2)?;
    let config2 = GameConfig::new("InputReconcile")
        .with_input_settings_path(input_path2.to_string_lossy());
    let mut harness2 = GameHarness::new(RecoveryProbeGame::default(), config2);
    harness2.game_mut().edit_p2_pad = Some(3);
    harness2.step(1.0 / 60.0, &[]);

    std::fs::remove_dir(&input_path2)?;
    engine_core::input_settings_io::save(&input_path2, &saved)?;
    harness2.step(3.0, &[]);
    harness2.step(1.0 / 60.0, &[]);

    assert!(harness2.game().observed_p1_has_q, "reconciliation preserved recovered KeyQ");
    assert_eq!(harness2.game().observed_p2_pad, Some(3), "reconciliation kept local P2 pad edit");
    let (on_disk, status) = load_with_status(&input_path2);
    assert_eq!(status, LoadStatus::Clean);
    assert_eq!(on_disk.pad_of(PlayerId::P2), Some(3));
    assert!(on_disk
        .player(PlayerId::P1)
        .expect("P1")
        .bindings(GameAction::Action3)
        .contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
    Ok(())
}

#[test]
fn recovered_locale_and_peer_merged_mute_apply_live() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let locales_dir = dir.path().join("locales");
    std::fs::create_dir_all(&locales_dir)?;
    std::fs::write(
        locales_dir.join("en.ron"),
        r#"LocaleFile(version: 1, display_name: "English", strings: {"ok": "OK"})"#,
    )?;
    std::fs::write(
        locales_dir.join("pirate.ron"),
        r#"LocaleFile(version: 1, display_name: "Pirate", strings: {"ok": "Aye"})"#,
    )?;
    let studio_path = dir.path().join("studio.json");
    std::fs::create_dir(&studio_path)?;

    let config = GameConfig::new("LocaleRecover")
        .with_asset_base_path(dir.path().to_string_lossy())
        .with_studio_settings_path(studio_path.to_string_lossy());
    let mut harness = GameHarness::new(RecoveryProbeGame::default(), config);
    harness.step(1.0 / 60.0, &[]);
    assert_eq!(harness.game().observed_locale, "en");

    // Storage recovers with preferred_locale = "pirate".
    std::fs::remove_dir(&studio_path)?;
    std::fs::write(&studio_path, r#"{"version":1,"preferred_locale":"pirate","muted":false}"#)?;
    harness.step(3.0, &[]);
    harness.step(1.0 / 60.0, &[]);
    assert_eq!(harness.game().observed_locale, "pirate", "recovered locale applies live");
    assert!(!harness.game().observed_muted);

    // Peer writes muted = true; local game toggles bloom and flushes -> mute applies live!
    std::fs::write(&studio_path, r#"{"version":1,"preferred_locale":"pirate","muted":true}"#)?;
    harness.game_mut().toggle_bloom = true;
    harness.step(1.0 / 60.0, &[]);
    harness.step(1.0 / 60.0, &[]);
    assert!(harness.game().observed_muted, "peer-merged mute applies live to audio manager");
    Ok(())
}

#[test]
fn input_force_replace_survives_lock_contention_and_retries() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let input_path = dir.path().join("input.json");
    let future_body = r#"{"version":99,"players":[]}"#;
    std::fs::write(&input_path, future_body)?;

    let config = GameConfig::new("InputReplaceRetry")
        .with_input_settings_path(input_path.to_string_lossy());
    let mut harness = GameHarness::new(RecoveryProbeGame::default(), config);
    harness.game_mut().confirm_replace = true;

    // Hold the slot lock during the first write attempt so save_checked fails with WouldBlock.
    engine_core::save_store::with_slot_lock(&input_path, || -> Result<(), std::io::Error> {
        harness.step(1.0 / 60.0, &[]);
        Ok(())
    })?;
    assert_eq!(std::fs::read_to_string(&input_path)?, future_body, "future schema untouched while lock held");

    // Once the lock releases and backoff elapses, the confirmed replacement must succeed.
    harness.step(3.0, &[]);
    let (_, status) = load_with_status(&input_path);
    assert_eq!(status, LoadStatus::Clean, "retained force_replace succeeded on retry");
    Ok(())
}

#[test]
fn first_run_creates_hand_editable_input_file_without_binding_mutations() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let input_path = dir.path().join("saves/input.json");
    let config = GameConfig::new("FirstRunInput")
        .with_input_settings_path(input_path.to_string_lossy());
    let mut harness = GameHarness::new(RecoveryProbeGame::default(), config);
    assert!(!input_path.exists(), "open_save_documents stays side-effect-free");

    harness.step(1.0 / 60.0, &[]);
    assert!(input_path.exists(), "first frame flushes initial hand-editable input settings");
    let (reloaded, status) = load_with_status(&input_path);
    assert_eq!(status, LoadStatus::Clean);
    assert_eq!(reloaded.pad_of(PlayerId::P1), Some(0));
    assert_eq!(reloaded.pad_of(PlayerId::P2), Some(1));
    Ok(())
}

#[test]
fn unbacked_input_edit_reports_session_only_when_studio_slot_configured() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let studio_path = dir.path().join("studio.json");
    let config = GameConfig::new("UnbackedInput")
        .with_studio_settings_path(studio_path.to_string_lossy());
    let mut harness = GameHarness::new(RecoveryProbeGame::default(), config);
    harness.step(1.0 / 60.0, &[]);
    assert_eq!(
        harness.context(|_, ctx| ctx.settings.combined_save_status()),
        engine_core::user_settings::CombinedSaveStatus::Saved
    );

    harness.game_mut().edit_p2_pad = Some(3);
    harness.step(1.0 / 60.0, &[]);
    assert_eq!(
        harness.context(|_, ctx| ctx.settings.combined_save_status()),
        engine_core::user_settings::CombinedSaveStatus::SessionOnly,
        "editing input bindings with input_settings_path = None must not report Saved"
    );
    Ok(())
}

#[test]
fn unreadable_input_recovery_waits_for_lock_and_preserves_peer_commit() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let input_path = dir.path().join("input.json");
    std::fs::create_dir(&input_path)?;

    let config = GameConfig::new("InputLockRecover")
        .with_input_settings_path(input_path.to_string_lossy());
    let mut harness = GameHarness::new(RecoveryProbeGame::default(), config);
    harness.game_mut().edit_p2_pad = Some(3);
    harness.step(1.0 / 60.0, &[]);

    // Storage recovers, but peer B holds the slot lock during A's first retry and
    // commits a new P1 Action3 = KeyQ binding before releasing the lock.
    std::fs::remove_dir(&input_path)?;
    engine_core::input_settings_io::save(&input_path, &InputSettings::default_two_player())?;
    engine_core::save_store::with_slot_lock(&input_path, || -> Result<(), Box<dyn std::error::Error>> {
        harness.step(3.0, &[]);
        let mut peer = InputSettings::default_two_player();
        if let Some(p1) = peer.player_mut(PlayerId::P1) {
            p1.bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ));
        }
        engine_core::input_settings_io::save(&input_path, &peer)?;
        Ok(())
    })?;

    // Once the lock releases and backoff elapses, A recovers under the lock and preserves B's KeyQ.
    harness.step(3.0, &[]);
    let (on_disk, status) = load_with_status(&input_path);
    assert_eq!(status, LoadStatus::Clean);
    assert_eq!(on_disk.pad_of(PlayerId::P2), Some(3));
    assert!(on_disk
        .player(PlayerId::P1)
        .expect("P1")
        .bindings(GameAction::Action3)
        .contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
    Ok(())
}

#[test]
fn deferred_first_run_input_creation_adopts_peer_file_instead_of_overwriting() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let input_path = dir.path().join("saves/input.json");
    let config = GameConfig::new("DeferredFirstRun")
        .with_input_settings_path(input_path.to_string_lossy());
    // Instance A boots while input.json is absent.
    let mut harness = GameHarness::new(RecoveryProbeGame::default(), config);
    assert!(!input_path.exists());

    // Instance B creates input.json with a custom P1 KeyQ binding before A's first frame.
    let mut peer = InputSettings::default_two_player();
    if let Some(p1) = peer.player_mut(PlayerId::P1) {
        p1.bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ));
    }
    engine_core::input_settings_io::save(&input_path, &peer)?;

    // Instance A runs its first frame: must adopt B's file without erasing KeyQ.
    harness.step(1.0 / 60.0, &[]);
    harness.step(1.0 / 60.0, &[]);
    assert!(harness.game().observed_p1_has_q, "instance A must adopt B's saved bindings");
    let (on_disk, status) = load_with_status(&input_path);
    assert_eq!(status, LoadStatus::Clean);
    assert!(on_disk
        .player(PlayerId::P1)
        .expect("P1")
        .bindings(GameAction::Action3)
        .contains(&PlayerSource::Keyboard(KeyCode::KeyQ)));
    Ok(())
}

#[test]
fn initial_input_creation_clears_dirty_and_migration_keeps_edits_back_to_default() -> Result<(), Box<dyn std::error::Error>> {
    // Sub-case 1: A edits a binding before initial flush; after flush succeeds, peer B writes KeyQ;
    // A's next frame must NOT replay a stale write over B's KeyQ.
    let dir = tempfile::tempdir()?;
    let input_path = dir.path().join("saves/input.json");
    let config = GameConfig::new("NoStaleReplay")
        .with_input_settings_path(input_path.to_string_lossy());
    let mut harness = GameHarness::new(RecoveryProbeGame::default(), config);
    harness.game_mut().edit_p2_pad = Some(3);
    harness.step(1.0 / 60.0, &[]);

    let mut peer = InputSettings::default_two_player();
    peer.assign_pad(PlayerId::P2, Some(3));
    if let Some(p1) = peer.player_mut(PlayerId::P1) {
        p1.bind(GameAction::Action3, PlayerSource::Keyboard(KeyCode::KeyQ));
    }
    engine_core::input_settings_io::save(&input_path, &peer)?;

    harness.step(1.0 / 60.0, &[]);
    let (on_disk, status) = load_with_status(&input_path);
    assert_eq!(status, LoadStatus::Clean);
    assert!(
        on_disk
            .player(PlayerId::P1)
            .expect("P1")
            .bindings(GameAction::Action3)
            .contains(&PlayerSource::Keyboard(KeyCode::KeyQ)),
        "cleared dirty flags after initial creation must not replay stale snapshot over peer save"
    );

    // Sub-case 2: Former slot has P2 pad 3; before migration flushes, player changes P2 back to default pad 1.
    let dir2 = tempfile::tempdir()?;
    let primary = dir2.path().join("new_input.json");
    let former = dir2.path().join("old_input.json");
    let mut old_settings = InputSettings::default_two_player();
    old_settings.assign_pad(PlayerId::P2, Some(3));
    engine_core::input_settings_io::save(&former, &old_settings)?;

    let config2 = GameConfig::new("MigrationEditToDefault")
        .with_input_settings_path(primary.to_string_lossy())
        .with_former_input_settings_path(former.to_string_lossy());
    let mut harness2 = GameHarness::new(RecoveryProbeGame::default(), config2);
    harness2.game_mut().edit_p2_pad = Some(1);
    harness2.step(1.0 / 60.0, &[]);

    let (migrated, migrated_status) = load_with_status(&primary);
    assert_eq!(migrated_status, LoadStatus::Clean);
    assert_eq!(migrated.pad_of(PlayerId::P2), Some(1), "local change back to default pad 1 survives migration");
    Ok(())
}
