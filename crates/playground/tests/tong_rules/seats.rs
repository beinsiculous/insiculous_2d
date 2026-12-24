//! Editable seats: a two-human configuration reads each tong's own player, while
//! the authored single-player tongue still merges both seats.

use ecs::clip_state_machine::ClipStateMachine;
use ecs::script::ScriptValue;
use engine_core::prelude::*;
use input::InputEvent;

use crate::support::Loaded;

const DELTA: f32 = 0.1;

fn set_param(loaded: &mut Loaded, name: &str, key: &str, value: ScriptValue) {
    let entity = loaded.entity(name);
    let scripts = loaded
        .world
        .get_mut::<ecs::script::Scripts>(entity)
        .expect("a tong script");
    scripts.0[0].params.insert(key.to_string(), value);
}

/// Both tongs human, each on its own seat.
fn two_human_seats() -> Loaded {
    let mut loaded = Loaded::new();
    set_param(&mut loaded, "Left Tong", "merge_seats", ScriptValue::Bool(false));
    set_param(&mut loaded, "Right Tong", "merge_seats", ScriptValue::Bool(false));
    set_param(&mut loaded, "Right Tong", "ai", ScriptValue::Bool(false));
    set_param(&mut loaded, "Ball", "merge_seats", ScriptValue::Bool(false));
    set_param(&mut loaded, "Scoreboard", "merge_seats", ScriptValue::Bool(false));
    loaded
}

fn state_of(loaded: &Loaded, name: &str) -> String {
    loaded
        .world
        .get::<ClipStateMachine>(loaded.entity(name))
        .expect("a tong machine")
        .state()
        .to_string()
}

#[test]
fn player_zero_moves_only_the_left_tong() {
    let mut loaded = two_human_seats();
    loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::KeyW)]);
    loaded.early(DELTA);

    assert_eq!(loaded.position("Left Tong").y, 45.0);
    assert_eq!(loaded.position("Right Tong").y, 0.0, "the right seat heard nothing");
}

#[test]
fn player_one_moves_only_the_right_tong() {
    let mut loaded = two_human_seats();
    loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::ArrowUp)]);
    loaded.early(DELTA);

    assert_eq!(loaded.position("Left Tong").y, 0.0, "the left seat heard nothing");
    assert_eq!(loaded.position("Right Tong").y, 45.0);
}

#[test]
fn player_zeros_jaw_input_never_drives_the_right_tongs_jaw() {
    let mut loaded = two_human_seats();
    // The left tong's court lies to its right: player 0's left key would close
    // the right tong's jaw too if the throw reached the wrong seat.
    loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::KeyA)]);
    loaded.early(DELTA);

    assert_eq!(state_of(&loaded, "Left Tong"), "open_up", "the left jaw stays as it rests");
    assert_eq!(state_of(&loaded, "Right Tong"), "open_down", "its own seat was at rest");
}

#[test]
fn player_ones_jaw_input_never_drives_the_left_tongs_jaw() {
    let mut loaded = two_human_seats();
    // The left tong's court lies to its right: player 1's right key would close
    // it if the throw reached the wrong seat.
    loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::ArrowRight)]);
    loaded.early(DELTA);

    assert_eq!(state_of(&loaded, "Right Tong"), "open_down", "the right jaw stays as it rests");
    assert_eq!(state_of(&loaded, "Left Tong"), "open_up", "its own seat was at rest");
}

#[test]
fn the_authored_single_player_tong_still_hears_both_seats() {
    // The bundled left tong merges; its authored right partner is the CPU.
    let mut loaded = Loaded::new();
    loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::ArrowUp)]);
    loaded.early(DELTA);

    assert_eq!(loaded.position("Left Tong").y, 45.0, "the lone human's player-2 keys move it");
    assert_eq!(loaded.position("Right Tong").y, 0.0, "the CPU tong follows the ball, not the stick");
}

/// Player one takes Enter for Action1, which moves Space onto player two.
fn swap_the_serve_keys(loaded: &mut Loaded) {
    loaded
        .players
        .rebind_with_swap(PlayerId::P1, GameAction::Action1, PlayerSource::Keyboard(KeyCode::Enter))
        .expect("the swap is taken");
}

#[test]
fn a_swapped_key_serves_for_the_second_human_and_not_for_one_player() {
    for (mut loaded, serves) in [(two_human_seats(), true), (Loaded::new(), false)] {
        swap_the_serve_keys(&mut loaded);
        loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::Space)]);
        loaded.early(DELTA);
        assert_eq!(!loaded.boolean("serving", true), serves);
    }
}

#[test]
fn a_swapped_key_restarts_for_the_second_human_and_not_for_one_player() {
    for (mut loaded, restarts) in [(two_human_seats(), true), (Loaded::new(), false)] {
        swap_the_serve_keys(&mut loaded);
        loaded.set_blackboard("game_over", ScriptValue::Bool(true));
        loaded.input_frame(&[InputEvent::KeyPressed(KeyCode::Space)]);
        loaded.update(DELTA, &[]);
        assert_eq!(!loaded.boolean("game_over", false), restarts);
    }
}
