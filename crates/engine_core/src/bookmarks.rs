//! Physical gameplay input only. Pinned windows never enter the chat transcript.

use glam::Vec2;
use input::{InputEvent, InputHandler};
use serde::{Deserialize, Serialize};
use std::{collections::VecDeque, fmt::Write, fs::File, io, time::SystemTime};

const FRAMES: usize = 300;
const EVENTS: usize = u64::BITS as usize;
const CONTROLS: &str = "F12 pin    F11 export pins    F6 clear";

#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Frame {
    pub number: u64,
    pub delta_seconds: f32,
    pub size: [f32; 2],
    pub entities: usize,
    pub time_scale: f32,
    pub events: Vec<InputEvent>,
    pub repeats: u64,
    pub dropped: usize,
}

#[derive(Default)]
pub(crate) struct Bookmarks {
    recent: VecDeque<Frame>,
    pins: VecDeque<VecDeque<Frame>>,
    repeats: u64,
    status: String,
    directory: Option<std::path::PathBuf>,
}

impl Bookmarks {
    pub fn recording() -> Self {
        Self {
            directory: std::env::current_dir()
                .ok()
                .map(|root| root.join("target/gameplay")),
            ..Self::default()
        }
    }

    pub fn repeat_last(&mut self, input: &InputHandler) {
        if let Some(index) = input
            .queued_events()
            .len()
            .checked_sub(1)
            .filter(|index| *index < EVENTS)
        {
            self.repeats |= 1 << index;
        }
    }

    pub fn begin(&mut self, input: &InputHandler, number: u64, delta_seconds: f32, size: Vec2) {
        // Reuse the oldest allocation once the window fills. Never truncate the real queue.
        let mut events = if self.recent.len() == FRAMES {
            self.recent
                .pop_front()
                .map(|frame| frame.events)
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        events.clear();
        let queued = input.queued_events();
        let dropped = queued.len().saturating_sub(EVENTS);
        events.extend(queued.take(EVENTS).cloned());
        self.recent.push_back(Frame {
            number,
            delta_seconds,
            size: size.to_array(),
            time_scale: 1.0,
            entities: 0,
            events,
            dropped,
            repeats: std::mem::take(&mut self.repeats),
        });
    }

    pub fn finish(&mut self, entities: usize, time_scale: f32) {
        if let Some(frame) = self.recent.back_mut() {
            frame.entities = entities;
            frame.time_scale = time_scale;
        }
    }

    pub fn clear(&mut self) {
        *self = Self {
            directory: self.directory.take(),
            ..Self::default()
        };
    }

    pub fn pin(&mut self) {
        if self.recent.is_empty() {
            self.status = format!("{CONTROLS}\nNo completed frame yet.");
            return;
        }
        if self.pins.len() == 2 {
            self.pins.pop_front();
        }
        self.pins.push_back(self.recent.clone());
        self.describe();
    }

    fn describe(&mut self) {
        self.status = CONTROLS.into();
        let mut baseline = None;
        for (label, frames) in ["A", "B"].iter().zip(&self.pins) {
            let (Some(first), Some(last)) = (frames.front(), frames.back()) else {
                continue;
            };
            let inputs: usize = frames.iter().map(|frame| frame.events.len()).sum();
            let dropped: usize = frames.iter().map(|frame| frame.dropped).sum();
            let mut seconds = 0.0_f64;
            let mut peak = 0.0_f64;
            for frame in frames {
                let delta = f64::from(frame.delta_seconds);
                seconds += delta;
                peak = peak.max(delta * 1000.0);
            }
            let peak = seconds.is_finite().then_some(peak);
            let timing = match peak {
                Some(value) => format!("{seconds:.2}s   peak {value:.1}ms"),
                None => "timing unavailable".into(),
            };
            let _ = write!(self.status,
                "\n{label}  Frames {}-{}   {timing}\n    Entities {} to {}   {inputs} inputs   {dropped} lost",
                first.number, last.number, first.entities, last.entities);
            if let Some((earlier_peak, earlier_entities, earlier_end)) = baseline {
                let entities = last.entities as i128 - earlier_entities;
                let _ = write!(self.status, "\nB - A   final entities {entities:+}");
                match peak.zip(earlier_peak) {
                    Some((later, earlier)) => {
                        let change: f64 = later - earlier;
                        let _ = write!(
                            self.status,
                            "\nWindow peak change {change:+.1} ms (clamped)"
                        );
                    }
                    None => self.status.push_str("\nWindow peak change unavailable"),
                }
                if first.number <= earlier_end {
                    self.status
                        .push_str("\nWindows overlap. Both can include the same peak.");
                }
            } else {
                baseline = Some((peak, last.entities as i128, last.number));
            }
        }
    }

    pub fn summary(&self) -> &str {
        if self.status.is_empty() {
            CONTROLS
        } else {
            &self.status
        }
    }

    fn save(&self, directory: &std::path::Path, timestamp_millis: u128) -> io::Result<String> {
        let bytes = serde_json::to_vec(&self.pins)?;
        // JSON encodes non-finite floats as null. Verify the replay schema before creating a file.
        serde_json::from_slice::<Vec<Vec<Frame>>>(&bytes)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        std::fs::create_dir_all(directory)?;
        let mut options = File::options();
        options.create_new(true).write(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut suffix = 0;
        loop {
            let name = format!("gameplay-{timestamp_millis}-{suffix}.json");
            let path = directory.join(&name);
            let mut file = match options.open(&path) {
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    suffix += 1;
                    continue;
                }
                result => result?,
            };
            if let Err(error) = io::Write::write_all(&mut file, &bytes) {
                drop(file);
                let _ = std::fs::remove_file(path);
                return Err(error);
            }
            return Ok(name);
        }
    }

    pub fn export(&mut self) {
        self.describe();
        if self.pins.is_empty() {
            self.status.push_str("\nPin a window first.");
            return;
        }
        let Some(directory) = &self.directory else {
            self.status
                .push_str("\nExport failed. Launch directory unavailable.");
            return;
        };
        let stamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default();
        match self.save(directory, stamp.as_millis()) {
            Ok(name) => {
                let _ = write!(self.status, "\nSaved target/gameplay/{name}");
            }
            Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                self.status
                    .push_str("\nExport failed. Check for non-finite values.");
            }
            Err(error) => {
                let _ = write!(self.status, "\nExport failed ({})", error.kind());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{contexts::GameContext, test_support::GameHarness, Game, GameConfig};
    use winit::keyboard::KeyCode;

    const SIZE: Vec2 = Vec2::new(800.0, 600.0);

    fn record(bookmarks: &mut Bookmarks, input: &InputHandler, number: u64) {
        bookmarks.begin(input, number, 0.016, SIZE);
        bookmarks.finish(number as usize, 1.0);
    }

    #[test]
    fn pin_comparison_is_signed_and_local() {
        let mut bookmarks = Bookmarks::default();
        let input = InputHandler::new();
        record(&mut bookmarks, &input, 12);
        bookmarks.pin();
        assert!(!bookmarks.summary().contains("B - A"));
        bookmarks.begin(&input, 13, 0.020, SIZE);
        bookmarks.finish(2, 1.0);
        bookmarks.pin();
        assert!(bookmarks.summary().contains("final entities -10"));
        assert!(bookmarks
            .summary()
            .contains("Window peak change +4.0 ms (clamped)"));
        assert!(bookmarks.summary().contains("Windows overlap"));
        bookmarks.pins[0][0].delta_seconds = f32::NAN;
        bookmarks.describe();
        let text = bookmarks.summary();
        assert!(text.contains("timing unavailable") && !text.contains("NaN"));
        assert!(text.contains("Window peak change unavailable"));
        assert!(text.contains("final entities -10"));
    }
    #[test]
    fn wrapping_preserves_two_independent_pins_until_eviction_or_clear() {
        let mut bookmarks = Bookmarks::default();
        let input = InputHandler::new();
        for number in 1..=FRAMES as u64 + 1 {
            record(&mut bookmarks, &input, number);
        }
        bookmarks.pin();
        for number in 302..=601 {
            record(&mut bookmarks, &input, number);
        }
        bookmarks.pin();
        assert_eq!(bookmarks.pins[0].len(), FRAMES);
        assert_eq!(bookmarks.pins[0][0].number, 2);
        assert_eq!(bookmarks.pins[1][0].number, 302);
        assert!(bookmarks.summary().contains("Entities 2 to 301"));
        assert!(bookmarks.summary().contains("Entities 302 to 601"));
        assert!(!bookmarks.summary().contains("Windows overlap"));
        record(&mut bookmarks, &input, 602);
        bookmarks.pin();
        assert_eq!(bookmarks.pins.len(), 2);
        assert_eq!(bookmarks.pins[0][0].number, 302);
        bookmarks.clear();
        bookmarks.pin();
        assert!(bookmarks.pins.is_empty() && bookmarks.recent.is_empty());
    }

    #[derive(Default)]
    struct Probe {
        repeats: Vec<bool>,
        held: Vec<bool>,
    }

    impl Game for Probe {
        fn on_key_pressed(&mut self, _: KeyCode, context: &mut GameContext) {
            self.repeats.push(context.is_key_repeat());
        }

        fn update(&mut self, context: &mut GameContext) {
            self.held.push(context.input.is_key_pressed(KeyCode::Space));
        }
    }

    #[test]
    fn export_replays_repeats_holds_and_focus_loss_in_order() {
        let mut bookmarks = Bookmarks::default();
        let mut input = InputHandler::new();
        input.queue_event(InputEvent::KeyPressed(KeyCode::Space));
        input.queue_event(InputEvent::KeyPressed(KeyCode::Space));
        bookmarks.repeat_last(&input);
        record(&mut bookmarks, &input, 1);
        input.process_queued_events();
        record(&mut bookmarks, &input, 2);
        bookmarks.pin();
        input.queue_event(InputEvent::FocusLost);
        record(&mut bookmarks, &input, 3);
        bookmarks.pin();
        let directory = tempfile::tempdir().unwrap();
        let file = bookmarks.save(directory.path(), 42).unwrap();
        let second = bookmarks.save(directory.path(), 42).unwrap();
        assert_ne!(file, second);
        let bytes = std::fs::read(directory.path().join(file)).unwrap();
        let mut game = GameHarness::new(Probe::default(), GameConfig::default());
        assert_eq!(game.replay_bookmark(&bytes, 1), Ok(3));
        assert_eq!(game.game().held, [true, true, false]);
        assert_eq!(game.game().repeats, [false, true]);
    }

    #[test]
    fn non_finite_state_or_input_cannot_leave_an_unreadable_export() {
        let directory = tempfile::tempdir().unwrap();
        let mut bookmarks = Bookmarks::default();
        let mut input = InputHandler::new();
        record(&mut bookmarks, &input, 1);
        bookmarks.finish(1, f32::NAN);
        bookmarks.pin();
        assert_eq!(
            bookmarks.save(directory.path(), 1).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        bookmarks.clear();
        input.queue_event(InputEvent::MouseMoved(0.0, f32::INFINITY));
        record(&mut bookmarks, &input, 2);
        bookmarks.pin();
        assert_eq!(
            bookmarks.save(directory.path(), 2).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(directory.path().read_dir().unwrap().count(), 0);
    }

    #[test]
    fn overflow_keeps_game_input_intact_and_rejects_partial_replay_before_first_step() {
        let mut bookmarks = Bookmarks::default();
        let mut input = InputHandler::new();
        record(&mut bookmarks, &input, 1);
        for _ in 0..EVENTS {
            input.queue_event(InputEvent::CursorEntered);
        }
        input.queue_event(InputEvent::KeyPressed(KeyCode::Space));
        record(&mut bookmarks, &input, 2);
        input.process_queued_events();
        assert!(input.is_key_pressed(KeyCode::Space));
        bookmarks.pin();
        assert!(bookmarks.summary().contains("1 lost"));
        let mut game = GameHarness::new(Probe::default(), GameConfig::default());
        let bytes = serde_json::to_vec(&bookmarks.pins).unwrap();
        assert!(game.replay_bookmark(&bytes, 0).is_err());
        assert!(game.game().held.is_empty());
    }

    #[test]
    fn measure_full_window_cost() {
        use std::{hint::black_box, mem::size_of, time::Instant};
        let mut input = InputHandler::new();
        for _ in 0..EVENTS {
            input.queue_event(InputEvent::MouseMoved(1.0, 2.0));
        }
        let mut bookmarks = Bookmarks::default();
        for number in 0..FRAMES as u64 {
            record(&mut bookmarks, &input, number);
        }
        let start = Instant::now();
        for number in 0..10000 {
            record(black_box(&mut bookmarks), &input, number);
        }
        let frame_cost = start.elapsed() / 10000;
        let start = Instant::now();
        for _ in 0..100 {
            bookmarks.pin();
        }
        let pin_cost = start.elapsed() / 100;
        let bytes: usize = bookmarks
            .pins
            .iter()
            .chain([&bookmarks.recent])
            .map(|frames| {
                frames.capacity() * size_of::<Frame>()
                    + frames
                        .iter()
                        .map(|frame| frame.events.capacity() * size_of::<InputEvent>())
                        .sum::<usize>()
            })
            .sum();
        eprintln!("frame {frame_cost:?}, pin {pin_cost:?}, frame and event buffers {bytes} bytes");
        assert!(bytes < 2 * 1024 * 1024);
    }
}
