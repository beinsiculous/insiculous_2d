//! Native audio reconnect pacing after a stream loss (`DeviceNotAvailable` or
//! `StreamInvalidated`).
//!
//! Spaced retries keep a native game from probing the OS audio backend every
//! frame when no headset or speakers are attached, while recovering promptly
//! after a default-device switch or headset reconnect.

/// Wait briefly after a stream loss before the first reconnect probe so a
/// default-device switch settles without stalling the frame that noticed it.
pub(crate) const INITIAL_RETRY_SECONDS: f32 = 0.25;

/// Space subsequent probes while no output device is available.
pub(crate) const RETRY_INTERVAL_SECONDS: f32 = 1.0;

/// Paces native calls to `AudioManager::enable_output()` after an active
/// stream is lost.
#[derive(Debug, Default)]
pub(crate) struct AudioReconnect {
    active: bool,
    cooldown_seconds: f32,
}

impl AudioReconnect {
    /// Poll `audio_manager` on a native frame and retry `enable_output()` when due.
    pub(crate) fn poll(&mut self, audio_manager: &mut audio::AudioManager, wall_delta_seconds: f32) {
        let needs_reconnect = audio_manager.needs_reconnect();
        self.update(needs_reconnect, wall_delta_seconds, || {
            match audio_manager.enable_output() {
                Ok(()) => true,
                Err(error) => {
                    log::debug!("Audio reconnect attempt failed: {error}");
                    false
                }
            }
        });
    }

    /// Advance the retry timer by `wall_delta_seconds` and invoke `attempt`
    /// when a reconnect probe is due. Returns `true` when `attempt` ran and
    /// succeeded.
    pub(crate) fn update(
        &mut self,
        needs_reconnect: bool,
        wall_delta_seconds: f32,
        mut attempt: impl FnMut() -> bool,
    ) -> bool {
        if !needs_reconnect {
            self.active = false;
            self.cooldown_seconds = 0.0;
            return false;
        }
        if !self.active {
            self.active = true;
            self.cooldown_seconds = INITIAL_RETRY_SECONDS;
        }
        self.cooldown_seconds -= wall_delta_seconds.max(0.0);
        if self.cooldown_seconds > 0.0 {
            return false;
        }
        if attempt() {
            self.active = false;
            self.cooldown_seconds = 0.0;
            true
        } else {
            self.cooldown_seconds = RETRY_INTERVAL_SECONDS;
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_headless_disabled_audio_is_never_probed() {
        let mut reconnect = AudioReconnect::default();
        let mut attempts = 0usize;
        for _ in 0..120 {
            assert!(!reconnect.update(false, 0.1, || {
                attempts += 1;
                true
            }));
        }
        assert_eq!(attempts, 0);
    }

    #[test]
    fn test_lost_output_retries_at_spaced_intervals_until_connected() {
        let mut reconnect = AudioReconnect::default();
        let mut attempts = 0usize;

        // Before the initial debounce elapses, nothing probes.
        assert!(!reconnect.update(true, 0.1, || {
            attempts += 1;
            false
        }));
        assert_eq!(attempts, 0);

        // Once the initial delay elapses, one probe fires and fails.
        assert!(!reconnect.update(true, 0.2, || {
            attempts += 1;
            false
        }));
        assert_eq!(attempts, 1);

        // Subsequent frames inside the 1-second backoff do not probe.
        for _ in 0..9 {
            assert!(!reconnect.update(true, 0.1, || {
                attempts += 1;
                false
            }));
        }
        assert_eq!(attempts, 1);

        // After the full interval, the next probe runs and succeeds.
        assert!(reconnect.update(true, 0.15, || {
            attempts += 1;
            true
        }));
        assert_eq!(attempts, 2);

        // Once connected, no further probes run.
        assert!(!reconnect.update(false, 2.0, || {
            attempts += 1;
            true
        }));
        assert_eq!(attempts, 2);
    }
}
