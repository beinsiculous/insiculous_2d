//! The medium CPU's jaw and face: the chomp lead, the out-and-back rule, a ball
//! that is going nowhere, and the distance at which the face turns.

use ecs::clip_state_machine::ClipStateMachine;
use ecs::script::ScriptValue;
use engine_core::prelude::*;

use crate::support::Loaded;

const DELTA: f32 = 0.1;

fn state_of(loaded: &Loaded) -> String {
    loaded
        .world
        .get::<ClipStateMachine>(loaded.entity("Right Tong"))
        .expect("a tong machine")
        .state()
        .to_string()
}

/// The CPU tong with the ball placed and moving, and its held intent seeded to
/// the opposite jaw so a policy that merely holds is visible.
fn cpu_with_ball(x: f32, y: f32, vx: f32, held: &str) -> Loaded {
    let mut loaded = Loaded::new();
    loaded.set_ball_state(Vec2::new(x, y), Vec2::new(vx, 0.0));
    loaded.set_blackboard("right_jaw", ScriptValue::Str(held.to_string()));
    loaded
}

#[test]
fn an_arriving_ball_inside_the_chomp_lead_asks_closed() {
    // 339 - 320 = 19 px at 100 px/s is 0.19 s, inside the 0.45 s lead.
    let mut loaded = cpu_with_ball(320.0, 0.0, 100.0, "open");
    loaded.early(DELTA);
    assert_eq!(state_of(&loaded), "closing_down");
    assert_eq!(loaded.string("right_jaw", "open").as_str(), "closed");
}

#[test]
fn an_arriving_ball_outside_the_lead_asks_open() {
    // 89 px at 100 px/s is 0.89 s, past the lead.
    let mut loaded = cpu_with_ball(250.0, 0.0, 100.0, "closed");
    loaded.early(DELTA);
    assert_eq!(state_of(&loaded), "open_down", "the held intent is overridden");
    assert_eq!(loaded.string("right_jaw", "closed").as_str(), "open");
}

#[test]
fn a_departing_ball_opens_only_when_a_whole_cycle_fits_before_its_return() {
    // Out and back is 1317 px: to the far face and the whole court to this one.
    // 1317 / 1300 = 1.013 s, inside the 0.45 + 0.6 s the cycle needs.
    let mut loaded = cpu_with_ball(300.0, 0.0, -1300.0, "open");
    loaded.early(DELTA);
    assert_eq!(state_of(&loaded), "closing_down");
    assert_eq!(loaded.string("right_jaw", "open").as_str(), "closed");

    // 1317 / 1200 = 1.0975 s, enough for the open and the close.
    let mut loaded = cpu_with_ball(300.0, 0.0, -1200.0, "closed");
    loaded.early(DELTA);
    assert_eq!(state_of(&loaded), "open_down");
    assert_eq!(loaded.string("right_jaw", "closed").as_str(), "open");
}

#[test]
fn a_ball_going_nowhere_holds_the_jaw_it_has() {
    let mut loaded = cpu_with_ball(300.0, 0.0, 0.0, "closed");
    loaded.early(DELTA);
    assert_eq!(loaded.string("right_jaw", "open").as_str(), "closed");
    assert_eq!(state_of(&loaded), "closing_down", "the held intent is what it acts on");
}

#[test]
fn a_non_finite_horizontal_velocity_holds_the_jaw_too() {
    let mut loaded = Loaded::new();
    loaded.set_ball_state(Vec2::new(300.0, 0.0), Vec2::new(f32::NAN, 0.0));
    loaded.set_blackboard("right_jaw", ScriptValue::Str("closed".to_string()));
    loaded.early(DELTA);
    assert_eq!(loaded.string("right_jaw", "open").as_str(), "closed");
    assert_eq!(state_of(&loaded), "closing_down");
}

#[test]
fn the_face_turns_only_past_thirty_nine_pixels_and_holds_alongside() {
    let mut loaded = Loaded::new();
    // A ball arriving slowly asks the jaw open, so only the facing moves.
    loaded.set_ball_state(Vec2::new(250.0, 40.0), Vec2::new(100.0, 0.0));
    loaded.early(DELTA);
    assert_eq!(state_of(&loaded), "open_up", "40 px above turns the face up");

    loaded.set_ball_state(Vec2::new(250.0, 39.0), Vec2::new(100.0, 0.0));
    loaded.early(DELTA);
    assert_eq!(state_of(&loaded), "open_up", "alongside holds the face");

    loaded.set_ball_state(Vec2::new(250.0, -40.0), Vec2::new(100.0, 0.0));
    loaded.early(DELTA);
    assert_eq!(state_of(&loaded), "open_down", "past 39 the other way turns it");
}
