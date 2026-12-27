//! Tests for a lost output device: what its error callback takes for a loss, and what the
//! manager forgets and keeps. The outputs here mix into a mixer nothing plays, so they run
//! the same with an audio device and without one.

use rodio::cpal::{Error, ErrorKind};
use rodio::source::Zero;

use super::*;
use crate::test_support::{sidecar, song_midi, AssetDirectory, SAMPLE_PATH, SINE_WAV};

/// An output as `enable_output` connects one, and the callback its stream would report to.
fn simulated_output() -> (AudioOutput, impl FnMut(Error)) {
    let channels = std::num::NonZero::new(2).expect("two channels");
    let sample_rate = std::num::NonZero::new(44_100).expect("a sample rate");
    let (mixer, _undrained) = rodio::mixer::mixer(channels, sample_rate);
    let lost = Arc::new(AtomicBool::new(false));
    let on_error = stream_error_callback(Arc::clone(&lost));
    (AudioOutput { mixer, lost, latency: Duration::ZERO, _device: None }, on_error)
}

#[test]
fn test_a_lost_stream_ends_all_playback_and_a_new_output_plays_the_loaded_sounds() {
    let assets = AssetDirectory::new();
    let mut manager = AudioManager::disabled();
    let sound = manager.load_sound_from_bytes(SINE_WAV.to_vec()).expect("the sine loads");
    let (output, mut report_error) = simulated_output();
    manager.connect_output(output);
    manager.play_music(assets.path().join(SAMPLE_PATH)).expect("music plays");
    let playback = manager.play_with_settings(&sound, SoundSettings::default().with_looping(true)).expect("plays");
    let silence = Zero::new(std::num::NonZero::<u16>::MIN, std::num::NonZero::new(44_100).expect("a rate"));
    manager.play_source(silence, Bus::Sfx).expect("the source plays");

    for survived in [ErrorKind::Xrun, ErrorKind::DeviceBusy, ErrorKind::BackendError] {
        report_error(Error::new(survived));
        manager.update();
        assert!(manager.is_enabled() && manager.is_music_playing(), "a stream survives {survived:?}");
    }

    report_error(Error::new(ErrorKind::DeviceNotAvailable));
    manager.update();
    assert!(!manager.is_enabled());
    assert!(manager.needs_reconnect(), "a lost stream asks the host to reconnect");
    assert_eq!(manager.reconnect_generation(), 0);
    assert!(!manager.is_music_playing() && manager.music_request().is_none());
    assert!(!manager.is_playing(playback));
    assert!(manager.active_sources.is_empty());

    manager.connect_output(simulated_output().0);
    assert!(manager.is_enabled() && !manager.needs_reconnect());
    assert_eq!(manager.reconnect_generation(), 1, "reconnecting after loss bumps the generation");
    assert!(!manager.is_music_playing(), "nothing resumes by itself");
    let playback = manager.play(sound).expect("the sound is still loaded");
    assert!(manager.is_playing(playback) && manager.active_sounds.len() == 1);
}

#[test]
fn test_a_manager_started_disabled_does_not_request_reconnect() {
    let manager = AudioManager::disabled();
    assert!(!manager.is_enabled());
    assert!(!manager.needs_reconnect());
    assert_eq!(manager.reconnect_generation(), 0);
}

#[test]
fn test_a_lost_stream_stops_the_song_and_refuses_its_triggers_until_it_is_played_again() {
    let assets = AssetDirectory::new();
    let song = assets.write_song("song", &song_midi(true), &sidecar(None));
    let mut manager = AudioManager::disabled();
    manager.set_asset_base(assets.path());
    let (output, mut report_error) = simulated_output();
    manager.connect_output(output);
    manager.play_song(&song).expect("the song plays");
    assert!(manager.is_song_playing());

    report_error(Error::new(ErrorKind::StreamInvalidated));
    manager.update();
    assert!(!manager.is_song_playing() && !manager.song_ended());
    let refused = manager.trigger("tone", crate::test_support::keyboard());
    assert!(matches!(refused, Err(AudioError::SongNotPlaying)), "got {refused:?}");

    manager.connect_output(simulated_output().0);
    manager.play_song(&song).expect("the song plays again");
    assert!(manager.is_song_playing());
}
