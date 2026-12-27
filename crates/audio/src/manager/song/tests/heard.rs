//! The heard beat: the crossings of `beat_crossed`, each reported when its boundary reaches
//! the speaker by the output's latency. The song runs at ten beats a second.

use super::*;

const LATENCY_SECONDS: f64 = 0.093;
const STEP_SECONDS: f64 = 0.005;

fn playing_with_latency(assets: &AssetDirectory) -> (AudioManager, Instant) {
    let (mut manager, start) = playing(assets);
    manager.set_output_latency(seconds(LATENCY_SECONDS));
    (manager, start)
}

/// When each update that heard a `subdivision` came, in seconds from the start.
fn heard_at(manager: &mut AudioManager, start: Instant, steps: u32, subdivision: Subdivision) -> Vec<f64> {
    (1..=steps)
        .filter_map(|step| {
            let elapsed = STEP_SECONDS * f64::from(step);
            manager.update_at(start + seconds(elapsed));
            manager.beat_heard(subdivision).then_some(elapsed)
        })
        .collect()
}

fn assert_each_lands_after_the_latency(heard: &[f64], interval: f64) {
    for (index, elapsed) in heard.iter().enumerate() {
        let expected = interval * index as f64 + LATENCY_SECONDS;
        let lateness = elapsed - expected;
        assert!(
            (-2.0 * one_block_seconds()..=STEP_SECONDS + 2.0 * one_block_seconds()).contains(&lateness),
            "boundary {index} is heard at {expected}, and was reported at {elapsed}"
        );
    }
}

#[test]
fn each_beat_is_heard_once_the_latency_after_it_across_a_loop_wrap() {
    let assets = AssetDirectory::new();
    let (mut manager, start) = playing_with_latency(&assets);
    let heard = heard_at(&mut manager, start, 400, Subdivision::Beat);
    assert_eq!(snapshot(&manager).loop_wraps, 1, "sixteen beats, then the wrap");
    assert_eq!(heard.len(), 20, "a beat in every tenth of two seconds: {heard:?}");
    assert_each_lands_after_the_latency(&heard, 0.1);
}

#[test]
fn boundaries_closer_together_than_the_latency_are_all_heard() {
    let assets = AssetDirectory::new();
    let (mut manager, start) = playing_with_latency(&assets);
    let heard = heard_at(&mut manager, start, 100, Subdivision::Sixteenth);
    assert_eq!(heard.len(), 17, "forty a second, the first after the latency: {heard:?}");
    assert_each_lands_after_the_latency(&heard, 0.025);
}

#[test]
fn a_boundary_waits_longer_the_later_in_the_devices_pull_it_lies() {
    let period = 2_048;
    let rendered = Rendered { position: 3 * period, taken: 3 * period, pulled_at: Instant::now(), latency: duration_of(2 * period) };
    let within_a_microsecond = |actual: Duration, frames| actual.abs_diff(duration_of(frames)) < Duration::from_micros(1);
    assert!(within_a_microsecond(rendered.until_heard(2 * period), period), "the pull's first frame");
    assert!(within_a_microsecond(rendered.until_heard(3 * period - 1), 2 * period - 1), "its last");
    assert!(within_a_microsecond(rendered.until_heard(3 * period + 8), 2 * period + 8), "one not yet pulled");
    assert_eq!(rendered.until_heard(0), Duration::ZERO, "one heard already");
}

#[test]
fn the_latency_runs_from_the_devices_pull_and_not_from_a_late_update() {
    let assets = AssetDirectory::new();
    let (mut manager, start) = playing(&assets);
    manager.update_at(start + seconds(STEP_SECONDS));
    assert!(manager.beat_crossed(Subdivision::Bar));
    let playback = manager.songs.playback.as_ref().expect("playing");
    let tempo_map = playback.song.background().tempo_map();
    let latency = seconds(LATENCY_SECONDS);
    // The pull held one period up to the downbeat, and a hitch hid it for 60 ms.
    let rendered = Rendered { position: 0, taken: 0, pulled_at: start, latency };
    let noticed = start + seconds(0.06);
    let mut heard = HeardBeats::default();

    heard.update(noticed, &playback.edges, tempo_map, rendered);
    assert!(!heard.heard(Subdivision::Bar), "still 33 ms from the speaker");
    assert_eq!(
        heard.next_due(Subdivision::Bar),
        Some(start + latency),
        "due the latency after the pull"
    );

    let mut heard = HeardBeats::default();
    heard.update(start + seconds(0.2), &playback.edges, tempo_map, rendered);
    assert!(heard.heard(Subdivision::Bar), "a beat already sounded is reported at once");
}

#[test]
fn with_no_latency_a_beat_is_heard_at_the_update_that_crosses_it() {
    let assets = AssetDirectory::new();
    let (mut manager, start) = playing(&assets);
    let mut beats = 0;
    for step in 1..=95 {
        manager.update_at(start + seconds(STEP_SECONDS * f64::from(step)));
        for subdivision in Subdivision::ALL {
            assert_eq!(manager.beat_heard(subdivision), manager.beat_crossed(subdivision));
        }
        beats += usize::from(manager.beat_heard(Subdivision::Beat));
    }
    assert_eq!(beats, 5);
}

#[test]
fn a_seek_drops_the_beat_still_on_its_way() {
    let assets = AssetDirectory::new();
    let (mut manager, start) = playing_with_latency(&assets);
    manager.update_at(start + seconds(STEP_SECONDS));
    assert!(manager.beat_crossed(Subdivision::Bar), "the downbeat is rendered");
    assert!(!manager.beat_heard(Subdivision::Bar), "and not yet heard");
    manager.seek_song(4);
    // The next beat after the seek is a tenth of a second on, and heard the latency later.
    for step in 2..=30 {
        manager.update_at(start + seconds(STEP_SECONDS * f64::from(step)));
        assert!(!manager.beat_heard(Subdivision::Bar), "step {step}");
    }
}
