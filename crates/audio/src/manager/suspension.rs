//! Holding every sound while the application is off the screen, and letting go of only what
//! that held: a track the game had paused stays paused.

use rodio::Player;

use super::{AudioManager, AudioOutput};

/// Whether the music and the song play on at the resume: what a game last asked of each.
pub(super) struct Suspension {
    pub(super) music_plays_on: bool,
    pub(super) song_plays_on: bool,
}

impl AudioManager {
    /// Hold every sound, the music and the song where they are. What starts meanwhile, as in a
    /// hidden page's game, which runs on, starts held. A second call does nothing.
    pub fn suspend(&mut self) {
        if self.suspension.is_some() {
            return;
        }
        let music_plays_on = self.music_sink.as_ref().is_some_and(|sink| !sink.is_paused());
        let song_plays_on = self.is_song_playing();
        self.active_sounds.iter().for_each(|active| active.sink.pause());
        self.active_sources.iter().for_each(|active| active.sink.pause());
        self.pause_music();
        self.pause_song();
        self.suspension = Some(Suspension { music_plays_on, song_plays_on });
    }

    /// A sink that sounds at once, or while suspended, at the resume.
    pub(super) fn new_sink(&self, output: &AudioOutput) -> Player {
        let sink = Player::connect_new(&output.mixer);
        if self.is_suspended() {
            sink.pause();
        }
        sink
    }

    /// Whether everything is held.
    #[must_use]
    pub fn is_suspended(&self) -> bool {
        self.suspension.is_some()
    }

    /// Play on from where [`AudioManager::suspend`] held everything.
    pub fn resume(&mut self) {
        if self.suspension.is_none() {
            return;
        }
        // While the song is still held: its virtual clock counts from the last update, and
        // the time away is not the song's.
        self.update();
        let Some(suspension) = self.suspension.take() else {
            return;
        };
        self.active_sounds.iter().for_each(|active| active.sink.play());
        self.active_sources.iter().for_each(|active| active.sink.play());
        // A song's sink made meanwhile was held too; its transport is the game's own.
        if let Some(sink) = self.song_sink() {
            sink.play();
        }
        if suspension.music_plays_on {
            self.resume_music();
        }
        if suspension.song_plays_on {
            self.resume_song();
        }
    }
}
