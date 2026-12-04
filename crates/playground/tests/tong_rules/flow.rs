//! Serve, score, the win at seven, and the restart — driven through the real
//! scene's scripts, with the goal contacts injected as the physics drain would
//! hand them over.

use ecs::clip_state_machine::ClipStateMachine;
use ecs::ui_components::UiLabel;
use engine_core::prelude::*;
use input::InputEvent;

use crate::support::Loaded;

const DELTA: f32 = 1.0 / 60.0;

fn contact(ball: EntityId, goal: EntityId) -> CollisionData {
    CollisionData {
        event: CollisionEvent { entity_a: ball, entity_b: goal, started: true, stopped: false },
        contacts: Vec::new(),
    }
}

fn machine_state(loaded: &Loaded, name: &str) -> String {
    loaded
        .world
        .get::<ClipStateMachine>(loaded.entity(name))
        .expect("a machine")
        .state()
        .to_string()
}

#[test]
fn no_motion_before_the_first_serve() {
    let mut loaded = Loaded::new();
    for _ in 0..30 {
        loaded.step(DELTA);
    }
    assert_eq!(loaded.position("Ball"), Vec2::ZERO, "the meatball waits at centre");
    assert!(loaded.boolean("serving", true), "still waiting for Action1");
    assert!(loaded.runner.errors().is_empty(), "{:?}", loaded.runner.errors());
}

#[test]
fn a_serve_launches_toward_the_last_scorers_opponent() {
    let mut loaded = Loaded::new();
    assert_eq!(loaded.string("last_scorer", "right").as_str(), "right", "the first serve goes right");

    loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::Space)]);
    loaded.early(DELTA);

    assert!(!loaded.boolean("serving", true), "the press launches");
    assert!(loaded.position("Ball").x > 0.0, "toward the right tong");
    assert!(loaded.runner.errors().is_empty(), "{:?}", loaded.runner.errors());
}

#[test]
fn a_serve_after_a_left_point_launches_the_other_way() {
    let mut loaded = Loaded::new();
    loaded
        .world
        .resource_mut::<Blackboard>()
        .expect("blackboard")
        .set("last_scorer", ScriptValue::Str("left".to_string()));

    loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::Space)]);
    loaded.early(DELTA);

    assert!(loaded.position("Ball").x < 0.0, "toward the left tong");
}

#[test]
fn a_rally_keeps_250_pixels_a_second_horizontally_and_no_more_than_500_vertically() {
    let mut loaded = Loaded::with_physics();
    loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::Space)]);
    loaded.step_with_physics(1.0 / 60.0);
    loaded.step_with_physics(1.0 / 60.0);

    // The serve launched toward the right tong; the maintenance pass pins the
    // horizontal speed it was launched at.
    let velocity = loaded.body_velocity("Ball");
    assert!((velocity.x - 250.0).abs() < 0.001, "got {velocity:?}");
    assert!(velocity.y.abs() <= 500.0);

    // A velocity the physics left out of bounds is clamped by the next pass.
    loaded.set_body_velocity("Ball", Vec2::new(100.0, 900.0));
    loaded.step_with_physics(1.0 / 60.0);
    loaded.step_with_physics(1.0 / 60.0);
    let velocity = loaded.body_velocity("Ball");
    assert!((velocity.x - 250.0).abs() < 0.001, "the sign is kept, the speed pinned");
    assert!((velocity.y - 500.0).abs() < 0.001, "the vertical speed is clamped");
}

#[test]
fn the_left_goal_scores_for_the_right_side_and_resets_the_serve() {
    let mut loaded = Loaded::new();
    let collision = contact(loaded.entity("Ball"), loaded.entity("Left Goal"));
    loaded.update(DELTA, &[collision]);
    loaded.advance_tail(DELTA);

    assert_eq!(loaded.int("right_score", 0), 1);
    assert_eq!(loaded.int("left_score", 0), 0);
    assert_eq!(loaded.string("last_scorer", "right").as_str(), "right");
    assert!(loaded.boolean("serving", true), "the next serve is waited for");
    assert_eq!(loaded.position("Ball"), Vec2::ZERO, "the meatball is put back at centre");
    assert_eq!(loaded.clip("Ball"), "idle", "and idles");
    assert_eq!(machine_state(&loaded, "Ball"), "idle");
    assert_eq!(machine_state(&loaded, "Left Tong"), "scored_on_up", "the conceding tong reacts");
    assert_eq!(machine_state(&loaded, "Left Grill"), "score", "and its grill flares");
    assert!(loaded.runner.errors().is_empty(), "{:?}", loaded.runner.errors());
}

#[test]
fn the_right_goal_scores_for_the_left_side_in_the_tongs_own_facing() {
    let mut loaded = Loaded::new();
    loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::KeyS)]);
    loaded.early(DELTA);
    loaded.input_frame(&[InputEvent::KeyReleased(KeyCode::KeyS)]);
    assert_eq!(loaded.string("right_facing", "down").as_str(), "down", "the stick turned the right tong");

    let collision = contact(loaded.entity("Ball"), loaded.entity("Right Goal"));
    loaded.update(DELTA, &[collision]);

    assert_eq!(loaded.int("left_score", 0), 1);
    assert_eq!(loaded.string("last_scorer", "right").as_str(), "left");
    assert_eq!(
        machine_state(&loaded, "Right Tong"),
        "scored_on_down",
        "the reaction is drawn in the facing the tong stands in"
    );
    assert_eq!(machine_state(&loaded, "Right Grill"), "score");
    assert!(loaded.runner.errors().is_empty(), "{:?}", loaded.runner.errors());
}

#[test]
fn a_goal_releases_both_jaws_without_turning_a_face() {
    let mut loaded = Loaded::new();
    // A human left tong bitten shut, and the right tong's face turned up.
    loaded.set_drawn_frame("Left Tong", "closing_up", 2);
    assert!(loaded.world.get_mut::<ClipStateMachine>(loaded.entity("Left Tong")).unwrap()
        .transition_to("closed_up"));
    loaded
        .world
        .resource_mut::<Blackboard>()
        .expect("blackboard")
        .set("left_jaw", ScriptValue::Str("closed".to_string()));
    let collision = contact(loaded.entity("Ball"), loaded.entity("Right Goal"));
    loaded.update(DELTA, &[collision]);

    assert_eq!(loaded.string("left_jaw", "open").as_str(), "open");
    assert_eq!(loaded.string("right_jaw", "open").as_str(), "open");
    assert_eq!(loaded.string("left_facing", "up").as_str(), "up", "the facing is untouched");
    assert_eq!(loaded.string("right_facing", "down").as_str(), "down");
}

#[test]
fn first_to_seven_shows_the_winner_and_action1_restarts_the_match() {
    let mut loaded = Loaded::new();
    loaded
        .world
        .resource_mut::<Blackboard>()
        .expect("blackboard")
        .set("left_score", ScriptValue::I32(6));

    let collision = contact(loaded.entity("Ball"), loaded.entity("Right Goal"));
    loaded.update(DELTA, &[collision]);
    assert_eq!(loaded.int("left_score", 0), 7);
    assert!(!loaded.boolean("game_over", false), "the scoreboard declares it on the next frame");

    loaded.update(DELTA, &[]);
    let label = loaded
        .world
        .get::<UiLabel>(loaded.entity("Scoreboard"))
        .expect("a label");
    assert!(label.text.starts_with("LEFT WINS"), "got {:?}", label.text);
    assert!(loaded.boolean("game_over", false));

    // Move both tongs off centre so the restart's reset is visible.
    loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::KeyW)]);
    loaded.early(DELTA);
    loaded.advance_tail(DELTA);
    loaded.input_frame(&[InputEvent::KeyReleased(KeyCode::KeyW)]);
    let moved_y = loaded.position("Left Tong").y;
    assert!(moved_y > 0.0);

    loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::Space)]);
    loaded.step(DELTA);

    assert_eq!(loaded.int("left_score", 0), 0);
    assert_eq!(loaded.int("right_score", 0), 0);
    assert!(!loaded.boolean("game_over", false));
    assert!(loaded.boolean("serving", true));
    assert_eq!(loaded.string("last_scorer", "right").as_str(), "right");
    assert_eq!(loaded.position("Ball"), Vec2::ZERO);
    assert_eq!(loaded.clip("Ball"), "idle");
    assert_eq!(machine_state(&loaded, "Left Tong"), "open_up");
    assert_eq!(machine_state(&loaded, "Right Tong"), "open_down");
    assert_eq!(loaded.float("left_target_y", 0.0), loaded.position("Left Tong").y);
    assert_eq!(loaded.float("left_body_y", 0.0), loaded.position("Left Tong").y);
    assert_eq!(loaded.float("right_target_y", 0.0), loaded.position("Right Tong").y);
    assert_eq!(loaded.float("right_body_y", 0.0), loaded.position("Right Tong").y);
    let label = loaded
        .world
        .get::<UiLabel>(loaded.entity("Scoreboard"))
        .expect("a label");
    assert_eq!(label.text, "0 : 0");
    assert!(loaded.runner.errors().is_empty(), "{:?}", loaded.runner.errors());
}
