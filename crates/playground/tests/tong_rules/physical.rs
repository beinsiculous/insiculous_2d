//! The bodies, not the scripts alone: a real meatball deflects from a real
//! tong, and rebuilding the jaw under an existing contact does not restart it.

use engine_core::prelude::*;

use crate::support::Loaded;

const DELTA: f32 = 1.0 / 60.0;

fn pair(ball: EntityId, tong: EntityId) -> impl Fn(&CollisionData) -> bool {
    move |collision| collision.event.involves(ball, tong)
}

#[test]
fn a_real_meatball_deflects_off_a_real_tong() {
    let mut loaded = Loaded::with_physics();
    loaded.place_body("Ball", Vec2::new(-280.0, 0.0));
    loaded.set_body_velocity("Ball", Vec2::new(-300.0, 0.0));

    let ball = loaded.entity("Ball");
    let mut deflected = false;
    for _ in 0..120 {
        loaded.early(DELTA);
        let collisions = loaded.physics_step(DELTA);
        loaded.update(DELTA, &collisions);
        loaded.advance_tail(DELTA);
        let velocity = loaded
            .physics()
            .physics_world()
            .get_body_velocity(ball)
            .map(|(linear, _)| linear)
            .expect("the meatball has a body");
        if velocity.x > 50.0 {
            deflected = true;
            break;
        }
    }
    assert!(deflected, "the meatball rebounds from the tong it met");
    assert!(loaded.runner.errors().is_empty(), "{:?}", loaded.runner.errors());
}

#[test]
fn a_contact_spanning_pose_replacements_reports_one_started_event() {
    let mut loaded = Loaded::with_physics();
    loaded.place_body("Ball", Vec2::new(-330.0, 0.0));
    let ball = loaded.entity("Ball");
    let tong = loaded.entity("Left Tong");
    let is_our_pair = pair(ball, tong);
    // A sensor jaw holds the pair overlapping, so the rebuilt shape is the only
    // change under the meatball — the engine's own guard for this contract does
    // the same with a sensor wall.
    loaded
        .world
        .get_mut::<Collider>(tong)
        .expect("a tong collider")
        .is_sensor = true;

    let poses: [(&str, usize); 5] = [
        ("open_up", 0),
        ("closing_up", 0),
        ("closing_up", 1),
        ("closing_up", 2),
        ("opening_up", 2),
    ];
    let mut started = 0;
    let mut shapes = Vec::new();
    for (clip, frame) in poses {
        loaded.set_drawn_frame("Left Tong", clip, frame);
        loaded.early(DELTA);
        let collisions = loaded.physics_step(DELTA);
        started += collisions
            .iter()
            .filter(|collision| is_our_pair(collision) && collision.event.started)
            .count();
        loaded.update(DELTA, &collisions);
        shapes.push(loaded.capsules("Left Tong"));
    }

    assert!(
        shapes.windows(2).all(|pair| pair[0] != pair[1]),
        "every frame really replaced the jaw's shape"
    );
    assert_eq!(started, 1, "one arrival is one started event, never an echo per rebuild");
}
