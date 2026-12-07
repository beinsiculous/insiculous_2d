//! Movement: the human stick's merge and clamp, the court's travel limits, the
//! medium CPU's chase, and the pending target a fixed step has not consumed.

use ecs::blackboard::Blackboard;
use ecs::script::ScriptValue;
use engine_core::prelude::*;
use input::InputEvent;

use crate::support::Loaded;

const DELTA: f32 = 0.1;

fn near(actual: f32, expected: f32) -> bool {
    (actual - expected).abs() < 0.001
}

#[test]
fn the_left_tong_moves_at_the_measured_speed_for_the_merged_stick() {
    let mut loaded = Loaded::new();
    loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::KeyW)]);
    loaded.early(DELTA);

    let position = loaded.position("Left Tong");
    assert!(near(position.y, 45.0), "450 px/s for a tenth of a second, got {position:?}");
    assert_eq!(position.x, -350.0, "a tong never leaves its side's x");

    // Both seats' up keys at once merge past 1.0 and clamp to it.
    loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::ArrowUp)]);
    loaded.early(DELTA);
    assert!(near(loaded.position("Left Tong").y, 90.0), "one frame's worth, not two");
}

#[test]
fn the_left_tong_stops_at_both_court_walls() {
    let mut loaded = Loaded::new();
    loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::KeyW)]);
    for _ in 0..10 {
        loaded.early(DELTA);
    }
    assert_eq!(loaded.position("Left Tong").y, 241.0, "the native centre limit");

    loaded.input_frame(&[InputEvent::KeyReleased(KeyCode::KeyW)]);
    loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::KeyS)]);
    for _ in 0..20 {
        loaded.early(DELTA);
    }
    assert_eq!(loaded.position("Left Tong").y, -241.0);
    assert_eq!(loaded.position("Left Tong").x, -350.0);
}

#[test]
fn the_medium_cpu_tracks_the_ball_at_255_pixels_a_second() {
    let mut loaded = Loaded::new();
    loaded.set_ball_state(Vec2::new(0.0, 100.0), Vec2::ZERO);

    loaded.early(DELTA);
    assert!(near(loaded.position("Right Tong").y, 25.5), "got {:?}", loaded.position("Right Tong"));
    loaded.early(DELTA);
    assert!(near(loaded.position("Right Tong").y, 51.0));
    assert_eq!(loaded.position("Right Tong").x, 350.0);
}

#[test]
fn the_cpu_holds_inside_its_two_pixel_dead_zone() {
    let mut loaded = Loaded::new();
    let body_y = loaded.position("Right Tong").y;
    loaded.set_ball_state(Vec2::new(0.0, body_y + 1.5), Vec2::ZERO);
    loaded.early(DELTA);
    assert_eq!(loaded.position("Right Tong").y, body_y, "inside the dead zone, no chase");

    loaded.set_ball_state(Vec2::new(0.0, body_y + 3.0), Vec2::ZERO);
    loaded.early(DELTA);
    assert!(near(loaded.position("Right Tong").y, body_y + 25.5));
}

#[test]
fn a_pending_target_is_carried_across_a_frame_with_no_fixed_physics_step() {
    let mut loaded = Loaded::with_physics();
    loaded
        .world
        .resource_mut::<Blackboard>()
        .expect("blackboard")
        .set("left_target_y", ScriptValue::F32(100.0));
    loaded
        .world
        .resource_mut::<Blackboard>()
        .expect("blackboard")
        .set("left_body_y", ScriptValue::F32(0.0));
    loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::KeyW)]);

    // The body does not move between the phases: the script advances the
    // stored target rather than restarting the step from the body's position.
    loaded.early(DELTA);
    loaded.early(DELTA);

    assert!(near(loaded.float("left_target_y", 0.0), 190.0), "100 + two 45 px steps");
    assert!(near(loaded.float("left_body_y", 0.0), 0.0), "the body is still where it was");
    assert!(near(loaded.position("Left Tong").y, 0.0), "and the step never ran");
}

#[test]
fn an_external_body_move_is_adopted_as_the_new_target_base() {
    let mut loaded = Loaded::with_physics();
    loaded
        .world
        .resource_mut::<Blackboard>()
        .expect("blackboard")
        .set("left_target_y", ScriptValue::F32(145.0));
    loaded
        .world
        .resource_mut::<Blackboard>()
        .expect("blackboard")
        .set("left_body_y", ScriptValue::F32(0.0));
    // Something else put the body at 50 behind the script's back.
    let entity = loaded.entity("Left Tong");
    loaded.world.get_mut::<Transform2D>(entity).expect("a tong transform").position.y = 50.0;
    loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::KeyW)]);

    loaded.early(DELTA);

    assert!(near(loaded.float("left_target_y", 0.0), 95.0), "50 adopted, then one step up");
    assert!(near(loaded.float("left_body_y", 0.0), 50.0));
}
