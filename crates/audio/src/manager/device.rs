//! Platform output device opening and stream-loss reconnect state.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use rodio::cpal;
use rodio::{DeviceSinkBuilder, MixerDeviceSink};

use crate::error::{AudioError, AudioResult};

use super::AudioManager;

/// The callback a stream reports its errors to, on a thread of the audio backend: an error
/// that ends the stream sets `lost`, which the next `update` acts on. A backend also reports
/// errors its stream plays on after, a busy device among them, so only the two kinds that
/// mean the stream is gone count.
pub(super) fn stream_error_callback(
    lost: Arc<AtomicBool>,
) -> impl FnMut(cpal::Error) + Clone + Send + 'static {
    move |error| match error.kind() {
        cpal::ErrorKind::DeviceNotAvailable | cpal::ErrorKind::StreamInvalidated => {
            if !lost.swap(true, Ordering::AcqRel) {
                log::warn!("Audio stream lost: {error}");
            }
        }
        _ => log::debug!("Audio stream: {error}"),
    }
}

/// Open the default output device, or failing that any other that opens. This is rodio's
/// `open_default_sink`, which takes no error callback, with one.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn open_device(lost: Arc<AtomicBool>) -> AudioResult<MixerDeviceSink> {
    use cpal::traits::{DeviceTrait, HostTrait};

    let on_error = stream_error_callback(lost);
    DeviceSinkBuilder::from_default_device()
        .and_then(|builder| builder.with_error_callback(on_error.clone()).open_stream())
        .or_else(|default_error| {
            let Ok(devices) = cpal::default_host().output_devices() else {
                return Err(default_error);
            };
            devices
                .filter(|device| {
                    device.description().is_ok_and(|description| {
                        description.driver().is_some_and(|driver| driver != "null")
                    })
                })
                .find_map(|device| {
                    DeviceSinkBuilder::from_device(device)
                        .and_then(|builder| {
                            builder.with_error_callback(on_error.clone()).open_sink_or_fallback()
                        })
                        .ok()
                })
                .ok_or(default_error)
        })
        .map_err(|error| AudioError::DeviceInitError(error.to_string()))
}

/// Open the browser's output. The host is asked for by name because cpal's default host
/// panics in a browser without Web Audio, which would stop the game over its sound.
#[cfg(target_arch = "wasm32")]
pub(super) fn open_device(lost: Arc<AtomicBool>) -> AudioResult<MixerDeviceSink> {
    use cpal::{host_from_id, traits::HostTrait, HostId};

    let host = host_from_id(HostId::WebAudio)
        .map_err(|error| AudioError::DeviceInitError(error.to_string()))?;
    let device = host
        .default_output_device()
        .ok_or_else(|| AudioError::DeviceInitError("the browser has no audio output".to_string()))?;
    DeviceSinkBuilder::from_device(device)
        .and_then(|builder| {
            builder
                .with_error_callback(stream_error_callback(lost))
                .open_stream()
        })
        .map_err(|error| AudioError::DeviceInitError(error.to_string()))
}

impl AudioManager {
    /// Whether this manager previously had an active output device that was
    /// lost and has not yet reconnected. False when a manager started disabled
    /// on a headless machine so the host does not probe missing hardware.
    #[must_use]
    pub fn needs_reconnect(&self) -> bool {
        self.output.is_none() && self.output_lost
    }

    /// Monotonic counter incremented each time an output reconnects after a
    /// stream loss. Hosts and music drivers compare against their last seen
    /// generation to restart songs or loops after recovery; `AudioManager`
    /// itself intentionally does not auto-resume dropped playback.
    #[must_use]
    pub fn reconnect_generation(&self) -> u64 {
        self.reconnect_generation
    }

    /// Whether this manager is waiting for a browser user activation gesture
    /// (keyboard, pointer, or touch) before opening its output device.
    #[must_use]
    pub fn awaits_gesture(&self) -> bool {
        self.output.is_none() && self.awaits_gesture
    }
}
