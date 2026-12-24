//! A recorded sound, decoded as it is pulled, with every sample held to what a speaker can
//! play.
//!
//! A float WAV may hold a NaN, an infinity or a value far past full scale, and rodio hands
//! those on as it finds them: one NaN silences or breaks everything mixed with it, and an
//! imported file is not ours to trust. [`RecordedSound`] turns what is not a number into
//! silence and clamps the rest to −1..=1; a file within range passes untouched.

use std::io::Cursor;
use std::sync::Arc;
use std::time::Duration;

use rodio::decoder::DecoderError;
use rodio::{ChannelCount, Decoder, Sample, SampleRate, Source};

/// See the module docs. The bytes are shared, so opening one copies nothing.
pub(crate) struct RecordedSound(Decoder<Cursor<Arc<[u8]>>>);

impl RecordedSound {
    /// Open `bytes` in whichever format they are in. Reads the header alone.
    pub(crate) fn open(bytes: Arc<[u8]>) -> Result<Self, DecoderError> {
        Decoder::new(Cursor::new(bytes)).map(Self)
    }

    /// Open `bytes`, known to be a WAV.
    pub(crate) fn open_wav(bytes: Arc<[u8]>) -> Result<Self, DecoderError> {
        Decoder::new_wav(Cursor::new(bytes)).map(Self)
    }
}

/// `sample` as a speaker can play it.
fn playable(sample: Sample) -> Sample {
    if sample.is_nan() {
        0.0
    } else {
        sample.clamp(-1.0, 1.0)
    }
}

impl Iterator for RecordedSound {
    type Item = Sample;

    fn next(&mut self) -> Option<Sample> {
        self.0.next().map(playable)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl Source for RecordedSound {
    fn current_span_len(&self) -> Option<usize> {
        self.0.current_span_len()
    }

    fn channels(&self) -> ChannelCount {
        self.0.channels()
    }

    fn sample_rate(&self) -> SampleRate {
        self.0.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.0.total_duration()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sample_no_speaker_can_play_is_silenced_or_clamped_and_the_rest_pass_untouched() {
        let written = [0.25, Sample::NAN, 7.0, -7.0, Sample::INFINITY, -1.0];
        assert_eq!(written.map(playable), [0.25, 0.0, 1.0, -1.0, 1.0, -1.0]);
    }
}
