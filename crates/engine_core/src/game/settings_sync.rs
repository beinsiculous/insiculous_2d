//! Engine-side live application and unified persistence for studio settings,
//! per-game overrides, and player input bindings.

use std::path::Path;
use std::time::Duration;

use super::{Game, GameRunner};
use crate::input_settings_io::{
    recover_and_save_input, save_checked, InputSettingsError,
};
use crate::localization::Strings;
use crate::user_settings::io::flush_user_settings_slots;
use crate::user_settings::{
    EffectiveSettings, LoadStatus, SettingsManager, SAVE_RETRY_BACKOFF_SECONDS,
};

/// Apply saved studio/game audio gains and mute before `Game::init()` so muted
/// startups never emit sound during initialization.
pub(super) fn apply_startup_audio(settings: &SettingsManager, audio: &mut audio::AudioManager) {
    if !settings.has_studio_slot() && !settings.has_game_slot() {
        return;
    }
    let effective = settings.effective();
    audio.set_muted(effective.muted);
    audio.set_master_volume(effective.master_volume);
    audio.set_music_volume(effective.music_volume);
    audio.set_sfx_volume(effective.sfx_volume);
}

/// Apply saved `preferred_locale` before `register_achievements` when the game
/// ships that locale, otherwise fall back to `config_locale`.
pub(super) fn apply_startup_locale(
    effective: &EffectiveSettings,
    config_locale: &str,
    strings: &mut Strings,
) {
    let chosen = effective
        .preferred_locale
        .as_deref()
        .filter(|preferred| {
            strings
                .available_locales()
                .iter()
                .any(|(locale_id, _)| *locale_id == *preferred)
        })
        .unwrap_or(config_locale)
        .to_string();
    strings.set_locale(chosen);
}

impl<G: Game> GameRunner<G> {
    /// Apply resolved audio volumes and mute latch to [`AudioManager`].
    pub(super) fn apply_audio_settings(&mut self) {
        let effective = self.settings.effective();
        self.audio_manager.set_muted(effective.muted);
        self.audio_manager.set_master_volume(effective.master_volume);
        self.audio_manager.set_music_volume(effective.music_volume);
        self.audio_manager.set_sfx_volume(effective.sfx_volume);
    }

    /// Snapshot the game's authored `BloomConfig` once (after `Game::init()`) and
    /// apply the user's bloom toggle and intensity multiplier on top of it.
    pub(super) fn capture_and_apply_post_init_settings(&mut self) {
        if self.settings.has_studio_slot() || self.settings.has_game_slot() {
            self.apply_audio_settings();
        }
        if self.base_bloom_config.is_none() {
            self.base_bloom_config = self.render_manager.bloom_config().copied();
        }
        self.apply_bloom_settings();
    }

    /// Recompute live `BloomConfig` from the pristine post-init baseline.
    pub(super) fn apply_bloom_settings(&mut self) {
        let Some(base) = self.base_bloom_config else {
            return;
        };
        let effective = self.settings.effective();
        if let Some(bloom) = self.render_manager.bloom_config_mut() {
            bloom.enabled = base.enabled && self.config.allow_bloom && effective.bloom_enabled;
            bloom.intensity = base.intensity * effective.bloom_intensity;
        }
    }

    /// Apply only the subsystems whose preference values changed this frame.
    pub(super) fn apply_dirty_settings(&mut self) {
        let dirty = self.settings.take_apply_dirty();
        if !dirty.any() {
            return;
        }
        let effective = self.settings.effective();
        if dirty.audio {
            self.apply_audio_settings();
        }
        if dirty.bloom {
            self.apply_bloom_settings();
        }
        if dirty.fullscreen && self.config.allow_window_settings {
            self.window_manager.set_fullscreen(effective.fullscreen);
        }
        if dirty.vsync && self.config.allow_window_settings {
            self.render_manager.set_vsync(effective.vsync);
        }
        if dirty.locale {
            apply_startup_locale(&effective, &self.config.locale, &mut self.localization.strings);
        }
    }

    /// Advance backoff timers and flush dirty preference slots (`studio`, `game`, `input`).
    ///
    /// During ordinary frames `bounded_wait` is `None` (non-blocking native lock);
    /// during clean shutdown `bounded_wait` is `Some(SHUTDOWN_LOCK_BOUND)` so a
    /// momentary peer write can complete without hanging indefinitely.
    pub(super) fn flush_preference_slots(
        &mut self,
        wall_delta_seconds: f32,
        bounded_wait: Option<Duration>,
    ) {
        if bounded_wait.is_none() {
            self.settings.tick_retry_backoffs(wall_delta_seconds);
        }

        let studio_path = self.config.studio_settings_path.as_deref().map(Path::new);
        let game_path = self.config.game_settings_path.as_deref().map(Path::new);
        flush_user_settings_slots(&mut self.settings, studio_path, game_path, bounded_wait);
        self.flush_input_slot(bounded_wait);

        #[cfg(target_arch = "wasm32")]
        self.sync_pagehide_flush_queue();
    }

    fn flush_input_slot(&mut self, bounded_wait: Option<Duration>) {
        let Some(path_string) = self.config.input_settings_path.as_deref() else {
            // In-memory only: record unbacked edits so status never claims Saved.
            if self.player_input.take_dirty() {
                self.settings.mark_unbacked_input_dirty();
            }
            self.player_input.clear_pending_recovery_intent();
            self.settings.input_slot_mut().has_pending_write = false;
            return;
        };
        let path = Path::new(path_string);
        let slot = self.settings.input_slot();
        let bypass_backoff = bounded_wait.is_some();
        if !slot.configured || (!bypass_backoff && !slot.ready_for_io()) {
            if self.player_input.take_dirty() {
                self.player_input.mark_dirty();
                self.settings.input_slot_mut().has_pending_write = true;
            }
            return;
        }

        let needs_initial_create = self.settings.input_needs_initial_create();
        if slot.load_status == LoadStatus::Unreadable || needs_initial_create {
            let former = self.config.former_input_settings_path.as_deref().map(Path::new);
            let has_local_edits = self.player_input.is_dirty()
                || self.player_input.has_pending_recovery_intent()
                || (slot.has_pending_write && !needs_initial_create);
            let fallback_baseline = input::InputSettings::default_two_player();
            let baseline = self
                .settings
                .input_boot_baseline()
                .unwrap_or(&fallback_baseline);
            match recover_and_save_input(
                path,
                former,
                &self.player_input,
                baseline,
                has_local_edits,
                needs_initial_create,
                bounded_wait,
            ) {
                Ok((mut resolved, LoadStatus::Clean)) => {
                    let _ = resolved.take_dirty();
                    self.player_input = resolved;
                    self.settings.set_input_needs_initial_create(false);
                    self.settings.set_input_boot_baseline(None);
                    let state = self.settings.input_slot_mut();
                    state.load_status = LoadStatus::Clean;
                    state.save_failing = false;
                    state.has_pending_write = false;
                    state.retry_after_seconds = 0.0;
                }
                Ok((_, status)) => {
                    if status != LoadStatus::Unreadable {
                        self.settings.set_input_needs_initial_create(false);
                        self.settings.set_input_boot_baseline(None);
                    }
                    let state = self.settings.input_slot_mut();
                    state.load_status = status;
                    if status == LoadStatus::Unreadable {
                        state.retry_after_seconds = SAVE_RETRY_BACKOFF_SECONDS;
                    } else {
                        state.save_failing = false;
                        state.has_pending_write = false;
                    }
                }
                Err(error) => {
                    let state = self.settings.input_slot_mut();
                    if has_local_edits || needs_initial_create {
                        if !state.save_failing {
                            log::warn!("Could not recover and save input settings to {}: {}", path_string, error);
                        }
                        state.save_failing = true;
                        state.has_pending_write = true;
                    }
                    state.retry_after_seconds = SAVE_RETRY_BACKOFF_SECONDS;
                }
            }
            return;
        }

        let force_replace = self.settings.take_input_force_replace();
        let dirty = self.player_input.take_dirty() || force_replace;
        if !dirty {
            if self.settings.input_slot().load_status == LoadStatus::Clean {
                self.player_input.clear_pending_recovery_intent();
            }
            self.settings.input_slot_mut().has_pending_write = false;
            return;
        }
        if !self.settings.input_slot().load_status.is_writable() && !force_replace {
            self.player_input.mark_dirty();
            self.settings.input_slot_mut().has_pending_write = false;
            return;
        }

        match save_checked(path, &self.player_input, force_replace, bounded_wait) {
            Ok(()) => {
                self.player_input.clear_pending_recovery_intent();
                let state = self.settings.input_slot_mut();
                state.save_failing = false;
                state.has_pending_write = false;
                state.retry_after_seconds = 0.0;
            }
            Err(InputSettingsError::ProtectedSlot(status)) => {
                self.player_input.mark_dirty();
                let state = self.settings.input_slot_mut();
                state.load_status = status;
                state.save_failing = false;
                state.has_pending_write = false;
            }
            Err(error) => {
                self.player_input.mark_dirty();
                if force_replace {
                    self.settings.restore_input_force_replace();
                }
                let state = self.settings.input_slot_mut();
                if !state.save_failing {
                    log::warn!("Could not save input settings to {}: {}", path_string, error);
                }
                state.save_failing = true;
                state.has_pending_write = true;
                state.retry_after_seconds = SAVE_RETRY_BACKOFF_SECONDS;
            }
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn sync_pagehide_flush_queue(&self) {
        let can_flush = |status: LoadStatus| matches!(status, LoadStatus::Clean | LoadStatus::Unreadable);
        let mut pending = crate::web::PendingPagehidePreferences::default();
        if self.settings.has_studio_dirty() && can_flush(self.settings.studio_slot().load_status) {
            if let Some(path) = &self.config.studio_settings_path {
                pending.studio = Some((
                    path.clone(),
                    self.settings.studio().clone(),
                    self.settings.studio_dirty.clone(),
                ));
            }
        }
        if self.settings.has_game_dirty() && can_flush(self.settings.game_slot().load_status) {
            if let Some(path) = &self.config.game_settings_path {
                pending.game = Some((
                    path.clone(),
                    self.settings.game_override().clone(),
                    self.settings.game_dirty.clone(),
                ));
            }
        }
        let input_status = self.settings.input_slot().load_status;
        let create_if_absent = self.settings.input_needs_initial_create();
        let needs_recovery = input_status == LoadStatus::Unreadable || create_if_absent;
        let has_local_edits = self.player_input.is_dirty()
            || (needs_recovery && self.player_input.has_pending_recovery_intent())
            || (self.settings.input_slot().has_pending_write && !create_if_absent);
        if (has_local_edits || create_if_absent || self.settings.has_input_force_replace())
            && can_flush(input_status)
        {
            if let Some(path) = &self.config.input_settings_path {
                pending.input = Some(crate::web::PendingPagehideInput {
                    path: path.clone(),
                    former_path: self.config.former_input_settings_path.clone(),
                    settings: self.player_input.clone(),
                    baseline: self
                        .settings
                        .input_boot_baseline()
                        .cloned()
                        .unwrap_or_else(input::InputSettings::default_two_player),
                    has_local_edits,
                    was_unreadable: input_status == LoadStatus::Unreadable,
                    create_if_absent,
                    force_replace: self.settings.has_input_force_replace(),
                });
            }
        }
        crate::web::set_pending_pagehide_preferences(pending);
    }
}
