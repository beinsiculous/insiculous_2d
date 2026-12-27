//! The beat edges again, each held until its boundary reaches the speaker. The conductor
//! renders a device pull ahead of the sound, so an edge is seen before it is heard, by the
//! output's latency less how far into the pull the boundary lies. The latency runs from the
//! pull, not from the update that notices the edge a frame or a hitch later.
//!
//! An edge is queued with the instant it is due rather than read off a delayed position: a
//! position moved back by the latency falls into the pass before a loop's wrap, and stands
//! still between two pulls.

use std::time::Duration;

use common::clock::Instant;
use music_midi::TempoMap;

use super::edges::{BeatEdges, Subdivision};
use super::{duration_of, SONG_SAMPLE_RATE};

/// How far the song has got at an update.
#[derive(Debug, Clone, Copy)]
pub(super) struct Rendered {
    /// Where the conductor has rendered to.
    pub(super) position: u64,
    /// Where the device has taken it to.
    pub(super) taken: u64,
    /// When the device took it.
    pub(super) pulled_at: Instant,
    /// How long after that the last frame taken is heard.
    pub(super) latency: Duration,
}

/// The edges on their way to the speaker, and those the last update heard.
#[derive(Debug, Default)]
pub(super) struct HeardBeats {
    waiting: Vec<(Subdivision, Instant)>,
    heard: [bool; 4],
}

impl HeardBeats {
    pub(super) fn heard(&self, subdivision: Subdivision) -> bool {
        self.heard[subdivision.index()]
    }

    #[cfg(test)]
    pub(super) fn next_due(&self, subdivision: Subdivision) -> Option<Instant> {
        self.waiting.iter().find(|(waiting, _)| *waiting == subdivision).map(|(_, due)| *due)
    }

    /// Queue what `edges` crossed at this update and latch what is due by `now`.
    /// A seek in flight drops what waits, as the edges count nothing across it.
    pub(super) fn update(
        &mut self,
        now: Instant,
        edges: &BeatEdges,
        tempo_map: &TempoMap,
        rendered: Rendered,
    ) {
        self.heard = [false; 4];
        if edges.seek_in_flight() {
            self.waiting.clear();
            return;
        }
        for subdivision in Subdivision::ALL {
            if edges.crossed(subdivision) {
                let boundary = subdivision.boundary_at(tempo_map, rendered.position, SONG_SAMPLE_RATE);
                self.waiting.push((subdivision, rendered.pulled_at.min(now) + rendered.until_heard(boundary)));
            }
        }
        let heard = &mut self.heard;
        self.waiting.retain(|(subdivision, due)| {
            let is_due = *due <= now;
            heard[subdivision.index()] |= is_due;
            !is_due
        });
    }
}

impl Rendered {
    /// How long after the pull the frame at `boundary` is heard. Without a latency nothing waits, not
    /// even for the rest of a block.
    pub(super) fn until_heard(self, boundary: u64) -> Duration {
        if self.latency.is_zero() {
            Duration::ZERO
        } else if boundary > self.taken {
            self.latency + duration_of(boundary - self.taken)
        } else {
            self.latency.saturating_sub(duration_of(self.taken - boundary))
        }
    }
}
