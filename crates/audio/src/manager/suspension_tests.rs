//! Tests for holding every sound while the application is off the screen.

use rodio::source::Zero;

use super::*;
use crate::test_support::{sidecar, song_midi, AssetDirectory, SAMPLE_PATH, SINE_WAV};

/// A manager playing into a mixer nothing drains: the same with an audio device and without.
fn playing_manager(assets: &AssetDirectory) -> AudioManager {
    let mut manager = AudioManager::disabled();
    let rate = std::num::NonZero::new(44_100).expect("a sample rate");
    let (mixer, _undrained) = rodio::mixer::mixer(std::num::NonZero::new(2).expect("two channels"), rate);
    manager.connect_output(AudioOutput { mixer, lost: Arc::default(), latency: Duration::ZERO, _device: None });
    manager.play_music(assets.path().join(SAMPLE_PATH)).expect("music plays");
    let sound = manager.load_sound_from_bytes(SINE_WAV.to_vec()).expect("the sine loads");
    manager.play_with_settings(&sound, SoundSettings::default().with_looping(true)).expect("plays");
    manager.play_source(Zero::new(std::num::NonZero::<u16>::MIN, rate), Bus::Sfx).expect("the source plays");
    manager
}

/// Whether the sound, the caller-built source and the music are each paused.
fn paused(manager: &AudioManager) -> [bool; 3] {
    [
        manager.active_sounds[0].sink.is_paused(),
        manager.active_sources[0].sink.is_paused(),
        manager.music_sink.as_ref().expect("music has a sink").is_paused(),
    ]
}

#[test]
fn a_suspension_holds_every_sound_and_a_resume_plays_them_on() {
    let assets = AssetDirectory::new();
    let mut manager = playing_manager(&assets);
    manager.suspend();
    manager.suspend();
    assert_eq!(paused(&manager), [true; 3]);
    manager.resume();
    assert_eq!(paused(&manager), [false; 3]);
}

#[test]
fn a_sound_started_while_suspended_waits_for_the_resume() {
    let assets = AssetDirectory::new();
    let mut manager = playing_manager(&assets);
    manager.stop_music();
    manager.suspend();
    let sound = manager.load_sound_from_bytes(SINE_WAV.to_vec()).expect("the sine loads");
    manager.play(sound).expect("plays");
    manager.play_music(assets.path().join(SAMPLE_PATH)).expect("music plays");
    assert!(manager.active_sounds.iter().all(|active| active.sink.is_paused()));
    assert_eq!(paused(&manager), [true; 3]);
    manager.resume();
    assert!(manager.active_sounds.iter().all(|active| !active.sink.is_paused()));
    assert_eq!(paused(&manager), [false; 3]);
}

#[test]
fn music_the_game_had_paused_stays_paused() {
    let assets = AssetDirectory::new();
    let mut manager = playing_manager(&assets);
    manager.pause_music();
    manager.suspend();
    manager.resume();
    assert_eq!(paused(&manager), [false, false, true]);
    manager.resume_music();
    manager.resume();
    assert_eq!(paused(&manager), [false; 3], "a resume without a suspension changes nothing");
}

#[test]
fn a_song_plays_on_only_if_the_suspension_paused_it() {
    let assets = AssetDirectory::new();
    let song = assets.write_song("song", &song_midi(true), &sidecar(None));
    let mut manager = AudioManager::disabled();
    manager.set_asset_base(assets.path());
    manager.play_song(&song).expect("the song plays");
    manager.suspend();
    assert!(!manager.is_song_playing());
    manager.resume();
    assert!(manager.is_song_playing());
    manager.pause_song();
    manager.suspend();
    manager.resume();
    assert!(!manager.is_song_playing(), "the game paused it, so the game resumes it");
}

#[test]
fn what_the_game_pauses_while_suspended_stays_paused() {
    let assets = AssetDirectory::new();
    let song = assets.write_song("song", &song_midi(true), &sidecar(None));
    let mut manager = playing_manager(&assets);
    manager.suspend();
    manager.pause_music();
    manager.resume();
    assert_eq!(paused(&manager), [false, false, true]);

    manager.set_asset_base(assets.path());
    manager.play_song(&song).expect("the song plays");
    manager.suspend();
    manager.pause_song();
    manager.resume();
    assert!(!manager.is_song_playing());
    manager.suspend();
    manager.resume_song();
    assert!(!manager.is_song_playing(), "nothing sounds before the resume");
    manager.resume();
    assert!(manager.is_song_playing());
}

#[test]
fn a_song_started_while_suspended_waits_for_the_resume() {
    let assets = AssetDirectory::new();
    let song = assets.write_song("song", &song_midi(true), &sidecar(None));
    let mut manager = playing_manager(&assets);
    manager.set_asset_base(assets.path());
    manager.suspend();
    manager.play_song(&song).expect("the song plays");
    let sink_is_paused = |manager: &AudioManager| manager.song_sink().expect("the song has a sink").is_paused();
    assert!(sink_is_paused(&manager) && !manager.is_song_playing());
    manager.resume();
    assert!(!sink_is_paused(&manager) && manager.is_song_playing());
}
