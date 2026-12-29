//! Pure floating thumbstick math shared conceptually with the Party Room phone controller.
//!
//! DRY twin: `insiculous_web/src/lib/party-room/touch-stick.js`.
//! Shared gesture fixtures: `crates/engine_core/fixtures/touch-stick-v1/gestures.json`
//! (mirrored at `insiculous_web/tests/fixtures/touch-stick-v1/gestures.json`).
//!
//! Separating `logical_origin` from `visual_anchor` guarantees that touching down anywhere
//! inside `bounds` (including right against an edge or corner) starts at `(0, 0)` neutral
//! with `deflected = false` until the finger actually drags past [`STICK_DEAD_ZONE`].

use common::Rect;
use glam::Vec2;

/// Fraction of `travel_radius` inside which deflection reports neutral `(0, 0)`.
pub(super) const STICK_DEAD_ZONE: f32 = 0.18;
/// Outer ring radius as a fraction of the stick control's shortest side.
pub(super) const STICK_RING_FRACTION: f32 = 0.35;
/// Thumb puck radius as a fraction of the stick control's shortest side.
pub(super) const STICK_PUCK_FRACTION: f32 = 0.145;

/// Outer ring, thumb puck, and maximum puck travel radii for `bounds`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct StickRadii {
    pub ring: f32,
    pub puck: f32,
    pub travel: f32,
}

/// Drawn geometry for an actively held stick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct StickVisual {
    pub anchor: Vec2,
    pub puck: Vec2,
    pub lit: bool,
}

/// Output of evaluating one pointer position against a floating stick zone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct StickSample {
    /// Touch origin in `bounds` coordinates (clamped only to the box edges).
    pub logical_origin: Vec2,
    /// Drawn outer ring center, clamped inward by `ring_radius` so the ring stays inside `bounds`.
    pub visual_anchor: Vec2,
    /// Drawn thumb puck center relative to `visual_anchor`.
    pub visual_puck: Vec2,
    pub ring_radius: f32,
    pub puck_radius: f32,
    /// Normalized stick vector with `+x` right and `+y` up.
    pub axes: Vec2,
    /// Whether deflection exceeded [`STICK_DEAD_ZONE`].
    pub deflected: bool,
}

/// Safe clamp that returns the midpoint when `low > high` instead of panicking.
fn clamp_within(value: f32, low: f32, high: f32) -> f32 {
    if low > high {
        (low + high) * 0.5
    } else {
        value.clamp(low, high)
    }
}

fn clamp_point(point: Vec2, bounds: Rect, inset: f32) -> Vec2 {
    Vec2::new(
        clamp_within(point.x, bounds.x + inset, bounds.x + bounds.width - inset),
        clamp_within(point.y, bounds.y + inset, bounds.y + bounds.height - inset),
    )
}

/// Compute ring, puck, and travel radii for a stick zone `bounds`.
pub(super) fn radii(bounds: Rect) -> StickRadii {
    let side = bounds.width.min(bounds.height).max(1.0);
    let ring = side * STICK_RING_FRACTION;
    let puck = side * STICK_PUCK_FRACTION;
    let travel = (ring - puck).max(1.0);
    StickRadii { ring, puck, travel }
}

/// Evaluate one floating stick sample. Pass `current_origin: None` on touchdown and
/// `Some(previous.logical_origin)` on subsequent moves and final lift.
pub(super) fn evaluate(bounds: Rect, current_origin: Option<Vec2>, finger_position: Vec2, aim: bool) -> StickSample {
    let radii = radii(bounds);
    let mut logical_origin = current_origin.unwrap_or_else(|| clamp_point(finger_position, bounds, 0.0));
    let raw_offset = finger_position - logical_origin;
    // Aim floats on touchdown but keeps that origin. Following overshoot would
    // reverse a throw when the thumb returned to its starting point.
    if !aim && raw_offset.length() > radii.travel {
        let direction = raw_offset.normalize_or_zero();
        logical_origin = clamp_point(finger_position - direction * radii.travel, bounds, 0.0);
    }
    let clamped_offset = (finger_position - logical_origin).clamp_length_max(radii.travel);
    let visual_anchor = clamp_point(logical_origin, bounds, radii.ring);
    let visual_puck = visual_anchor + clamped_offset;

    let distance = clamped_offset.length() / radii.travel;
    let (axes, deflected) = if distance <= STICK_DEAD_ZONE {
        (Vec2::ZERO, false)
    } else {
        let scaled = ((distance - STICK_DEAD_ZONE) / (1.0 - STICK_DEAD_ZONE)).min(1.0);
        let unit = clamped_offset.normalize_or_zero();
        // Screen coordinates increase downward while engine axes treat +Y as up.
        (Vec2::new(unit.x * scaled, -unit.y * scaled), true)
    };

    StickSample {
        logical_origin,
        visual_anchor,
        visual_puck,
        ring_radius: radii.ring,
        puck_radius: radii.puck,
        axes,
        deflected,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    const FIXTURE_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/touch-stick-v1");
    const EXPECTED_TOLERANCE: f32 = 1e-5;

    #[derive(Deserialize)]
    struct FixtureFile {
        constants: FixtureConstants,
        cases: Vec<FixtureCase>,
    }

    #[derive(Deserialize)]
    struct FixtureConstants {
        dead_zone: f32,
        ring_fraction: f32,
        puck_fraction: f32,
    }

    #[derive(Deserialize)]
    struct FixtureCase {
        name: String,
        bounds: FixtureRect,
        #[serde(default)]
        aim: bool,
        steps: Vec<FixtureStep>,
    }

    #[derive(Deserialize)]
    struct FixtureRect {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
    }

    #[derive(Deserialize)]
    struct FixturePoint {
        x: f32,
        y: f32,
    }

    #[derive(Deserialize)]
    struct FixtureStep {
        touch: FixturePoint,
        expect: FixtureExpect,
    }

    #[derive(Deserialize)]
    struct FixtureExpect {
        axes: [f32; 2],
        deflected: bool,
        visual_anchor: [f32; 2],
        visual_puck: [f32; 2],
    }

    fn assert_close(actual: f32, expected: f32, context: &str) {
        assert!(
            (actual - expected).abs() <= EXPECTED_TOLERANCE,
            "{context}: got {actual}, expected {expected}"
        );
    }

    #[test]
    fn shared_gesture_fixtures_match_floating_stick_evaluator() {
        let raw = std::fs::read_to_string(format!("{FIXTURE_DIR}/gestures.json"))
            .expect("shared touch-stick fixture exists");
        let fixture: FixtureFile = serde_json::from_str(&raw).expect("valid fixture json");
        assert_close(STICK_DEAD_ZONE, fixture.constants.dead_zone, "dead_zone");
        assert_close(STICK_RING_FRACTION, fixture.constants.ring_fraction, "ring_fraction");
        assert_close(STICK_PUCK_FRACTION, fixture.constants.puck_fraction, "puck_fraction");

        for case in fixture.cases {
            let bounds = Rect::new(case.bounds.x, case.bounds.y, case.bounds.width, case.bounds.height);
            let mut origin = None;
            for (step_index, step) in case.steps.iter().enumerate() {
                let sample = evaluate(bounds, origin, Vec2::new(step.touch.x, step.touch.y), case.aim);
                origin = Some(sample.logical_origin);
                let label = format!("{} step {step_index}", case.name);
                assert_close(sample.axes.x, step.expect.axes[0], &format!("{label} axes.x"));
                assert_close(sample.axes.y, step.expect.axes[1], &format!("{label} axes.y"));
                assert_eq!(sample.deflected, step.expect.deflected, "{label} deflected");
                assert_close(
                    sample.visual_anchor.x,
                    step.expect.visual_anchor[0],
                    &format!("{label} visual_anchor.x"),
                );
                assert_close(
                    sample.visual_anchor.y,
                    step.expect.visual_anchor[1],
                    &format!("{label} visual_anchor.y"),
                );
                assert_close(
                    sample.visual_puck.x,
                    step.expect.visual_puck[0],
                    &format!("{label} visual_puck.x"),
                );
                assert_close(
                    sample.visual_puck.y,
                    step.expect.visual_puck[1],
                    &format!("{label} visual_puck.y"),
                );
            }
        }
    }

    #[test]
    fn shared_gesture_fixture_fnv1a64_digest() {
        let mut entries: Vec<_> = std::fs::read_dir(FIXTURE_DIR)
            .expect("fixture directory")
            .map(|entry| {
                let entry = entry.expect("dir entry");
                let path = entry.path();
                assert!(
                    entry.file_type().expect("file type").is_file()
                        && path.extension().and_then(|ext| ext.to_str()) == Some("json"),
                    "unexpected entry in touch-stick-v1 fixture directory: {path:?}"
                );
                path
            })
            .collect();
        entries.sort_by_key(|path| path.file_name().unwrap().to_owned());
        let mut digest: u64 = 14_695_981_039_346_656_037;
        for path in entries {
            let name = path.file_name().unwrap().to_string_lossy();
            let bytes = std::fs::read(&path).expect("read fixture");
            for byte in name.as_bytes().iter().chain([&0]).chain(&bytes).chain([&0xff]) {
                digest ^= u64::from(*byte);
                digest = digest.wrapping_mul(1_099_511_628_211);
            }
        }
        assert_eq!(format!("{digest:016x}"), "e3f3862085fcd23a");
    }
}
