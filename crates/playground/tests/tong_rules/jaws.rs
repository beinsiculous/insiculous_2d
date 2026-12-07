//! The sticky human jaw and facing: the dead-zone hold, toward/away, the
//! one-shot barrier, and the facing a goal leaves alone.

use ecs::clip_state_machine::ClipStateMachine;
use ecs::script::ScriptValue;
use engine_core::prelude::*;
use input::InputEvent;

use crate::support::Loaded;

const DELTA: f32 = 0.1;

fn state_of(loaded: &Loaded, name: &str) -> String {
    loaded
        .world
        .get::<ClipStateMachine>(loaded.entity(name))
        .expect("a tong machine")
        .state()
        .to_string()
}

#[test]
fn toward_the_court_closes_and_away_opens_the_human_left_tong() {
    let mut loaded = Loaded::new();
    loaded.early(DELTA);
    assert_eq!(state_of(&loaded, "Left Tong"), "open_up", "the medium match rests open");
    assert_eq!(loaded.string("left_jaw", "open").as_str(), "open");

    loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::KeyD)]);
    loaded.early(DELTA);
    assert_eq!(state_of(&loaded, "Left Tong"), "closing_up", "toward the court bites");
    assert_eq!(loaded.string("left_jaw", "open").as_str(), "closed");

    // Let the chomp finish, then pull the other way.
    for _ in 0..5 {
        loaded.advance_tail(DELTA);
    }
    assert_eq!(state_of(&loaded, "Left Tong"), "closed_up");

    loaded.input_frame(&[InputEvent::KeyReleased(KeyCode::KeyD), InputEvent::KeyPressed(KeyCode::KeyA)]);
    loaded.early(DELTA);
    assert_eq!(state_of(&loaded, "Left Tong"), "opening_up", "away from the court lets go");
    assert_eq!(loaded.string("left_jaw", "open").as_str(), "open");
}

#[test]
fn a_stick_inside_the_dead_zone_holds_the_jaw_where_it_was_put() {
    let mut loaded = Loaded::new();
    loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::KeyD)]);
    loaded.early(DELTA);
    for _ in 0..5 {
        loaded.advance_tail(DELTA);
    }
    assert_eq!(state_of(&loaded, "Left Tong"), "closed_up");
    assert_eq!(loaded.string("left_jaw", "open").as_str(), "closed");

    // Release the key: the stick rests at zero, inside the dead zone.
    loaded.input_frame(&[InputEvent::KeyReleased(KeyCode::KeyD)]);
    for _ in 0..10 {
        loaded.early(DELTA);
    }
    assert_eq!(state_of(&loaded, "Left Tong"), "closed_up", "no chatter on a resting stick");
    assert_eq!(loaded.string("left_jaw", "open").as_str(), "closed", "the intent is held");
}

#[test]
fn a_jaw_change_never_interrupts_a_playing_one_shot() {
    let mut loaded = Loaded::new();
    loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::KeyD)]);
    loaded.early(DELTA);
    assert_eq!(state_of(&loaded, "Left Tong"), "closing_up");

    // Ask the other way while the close is still running: it plays out first.
    loaded.input_frame(&[InputEvent::KeyReleased(KeyCode::KeyD), InputEvent::KeyPressed(KeyCode::KeyA)]);
    loaded.early(DELTA);
    assert_eq!(state_of(&loaded, "Left Tong"), "closing_up");
    assert_eq!(loaded.string("left_jaw", "open").as_str(), "closed", "the intent waits for rest");
}

#[test]
fn the_face_turns_only_from_a_resting_jaw() {
    let mut loaded = Loaded::new();
    // Down and shut in one frame: the close runs in the down facing.
    loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::KeyD)]);
    loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::KeyS)]);
    loaded.early(DELTA);
    assert_eq!(state_of(&loaded, "Left Tong"), "closing_down");
    assert_eq!(loaded.string("left_facing", "up").as_str(), "down");

    // Turning up mid-close is held until the close ends.
    loaded.input_frame(&[InputEvent::KeyReleased(KeyCode::KeyS), InputEvent::KeyPressed(KeyCode::KeyW)]);
    loaded.early(DELTA);
    assert_eq!(state_of(&loaded, "Left Tong"), "closing_down", "no turn under a clip");
    assert_eq!(loaded.string("left_facing", "up").as_str(), "down");

    for _ in 0..5 {
        loaded.advance_tail(DELTA);
    }
    assert_eq!(state_of(&loaded, "Left Tong"), "closed_down");
    loaded.early(DELTA);
    assert_eq!(state_of(&loaded, "Left Tong"), "closed_up", "at rest the face turns");
}

#[test]
fn a_scored_on_playout_returns_the_tongs_own_facing() {
    let mut loaded = Loaded::new();
    loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::KeyS)]);
    loaded.early(DELTA);
    loaded.input_frame(&[InputEvent::KeyReleased(KeyCode::KeyS)]);
    assert_eq!(loaded.string("right_facing", "down").as_str(), "down");

    let ball = loaded.entity("Ball");
    let goal = loaded.entity("Right Goal");
    let collision = CollisionData {
        event: CollisionEvent { entity_a: ball, entity_b: goal, started: true, stopped: false },
        contacts: Vec::new(),
    };
    loaded.update(DELTA, &[collision]);
    assert_eq!(state_of(&loaded, "Right Tong"), "scored_on_down");

    // A press during the reaction waits for it to play out.
    loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::KeyD)]);
    loaded.early(DELTA);
    assert_eq!(state_of(&loaded, "Right Tong"), "scored_on_down");

    for _ in 0..5 {
        loaded.advance_tail(DELTA);
    }
    assert_eq!(state_of(&loaded, "Right Tong"), "open_down", "it comes back open, still down");
    assert_eq!(loaded.string("right_facing", "down").as_str(), "down");
}

#[test]
fn a_contact_leaves_the_jaw_intent_alone() {
    let mut loaded = Loaded::new();
    loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::KeyD)]);
    loaded.early(DELTA);
    for _ in 0..5 {
        loaded.advance_tail(DELTA);
    }
    assert_eq!(loaded.string("left_jaw", "open").as_str(), "closed");

    let ball = loaded.entity("Ball");
    let tong = loaded.entity("Left Tong");
    let collision = CollisionData {
        event: CollisionEvent { entity_a: ball, entity_b: tong, started: true, stopped: false },
        contacts: Vec::new(),
    };
    loaded.update(DELTA, &[collision]);
    loaded.advance_tail(DELTA);
    assert_eq!(loaded.string("left_jaw", "open").as_str(), "closed", "physics never bites for you");
    assert_eq!(state_of(&loaded, "Left Tong"), "closed_up");
}

#[test]
fn the_same_script_works_its_own_side_when_made_human() {
    let mut loaded = Loaded::new();
    let entity = loaded.entity("Right Tong");
    let scripts = loaded.world.get_mut::<ecs::script::Scripts>(entity).expect("a tong script");
    scripts.0[0]
        .params
        .insert("ai".to_string(), ScriptValue::Bool(false));

    // The authored right tong does not merge seats, so a human right tong is
    // player 1's: the right court lies to its left, so player 1's left key bites.
    loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::ArrowLeft)]);
    loaded.early(DELTA);
    assert_eq!(state_of(&loaded, "Right Tong"), "closing_down");
    assert_eq!(loaded.string("right_jaw", "open").as_str(), "closed");
}
