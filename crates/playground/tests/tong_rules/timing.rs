//! Host timing through the real `GameHarness<ProjectHost>`: the pose follows
//! the frame the previous tick drew, a transition's clip starts in that same
//! tick's tail, and one long delta advances a whole clip in that tail.

use std::collections::HashMap;

use editor_integration::ProjectHost;
use ecs::blackboard::Blackboard;
use ecs::clip_state_machine::ClipStateMachine;
use ecs::script::ScriptValue;
use ecs::sprite_components::SpriteAnimation;
use ecs::World;
use engine_core::prelude::*;
use engine_core::test_support::{GameHarness, InputEvent};

use crate::support::project_root;

const DELTA: f32 = 0.1;

struct Host {
    harness: GameHarness<ProjectHost>,
    named: HashMap<String, EntityId>,
    left_tong: EntityId,
}

impl Host {
    fn new() -> Self {
        let mut harness = GameHarness::new(ProjectHost::new(project_root()), GameConfig::new("Tong"));
        let named = harness.context(|_, ctx| {
            let instance =
                SceneLoader::load_and_instantiate(crate::support::scene_path(), ctx.world, ctx.assets)
                    .expect("the Tong scene loads through the harness's asset manager");
            if let Some(settings) = instance.physics.clone() {
                ctx.world.insert_resource(settings);
            }
            instance.named_entities
        });
        let left_tong = named["Left Tong"];
        Self { harness, named, left_tong }
    }

    fn step(&mut self, delta_time: f32, events: &[InputEvent]) {
        self.harness.step(delta_time, events);
    }

    fn ball_position(&self) -> Vec2 {
        self.harness
            .world()
            .get::<Transform2D>(self.named["Ball"])
            .expect("a ball transform")
            .position
    }

    /// The Ball's velocity as the frame's writeback left it. The winner
    /// declaration puts the body back at rest in the same frame, so this is
    /// what tells a refused serve from one that launched and was reset.
    fn ball_velocity(&self) -> Vec2 {
        self.harness
            .world()
            .get::<RigidBody>(self.named["Ball"])
            .expect("a ball body")
            .velocity
    }

    fn set_ball_position(&mut self, position: Vec2) {
        self.harness
            .world_mut()
            .get_mut::<Transform2D>(self.named["Ball"])
            .expect("a ball transform")
            .position = position;
    }

    fn set_blackboard_int(&mut self, key: &str, value: i32) {
        self.harness
            .world_mut()
            .resource_mut::<Blackboard>()
            .expect("the scripts created a blackboard")
            .set(key, ScriptValue::I32(value));
    }

    /// Set a scene script's parameter through its `Scripts` component, as the
    /// editor would, before the host's first frame composes the scripts' params.
    fn set_script_param(&mut self, name: &str, key: &str, value: ScriptValue) {
        let scripts = self
            .harness
            .world_mut()
            .get_mut::<ecs::script::Scripts>(self.named[name])
            .expect("a scripted entity");
        scripts.0[0].params.insert(key.to_string(), value);
    }

    fn int(&self, key: &str, default: i32) -> i32 {
        match self.harness.world().resource::<Blackboard>().and_then(|board| board.get(key)) {
            Some(ScriptValue::I32(value)) => *value,
            None => default,
            other => panic!("'{key}' is not an integer: {other:?}"),
        }
    }

    fn boolean(&self, key: &str, default: bool) -> bool {
        match self.harness.world().resource::<Blackboard>().and_then(|board| board.get(key)) {
            Some(ScriptValue::Bool(value)) => *value,
            None => default,
            other => panic!("'{key}' is not a boolean: {other:?}"),
        }
    }

    fn clip_and_frame(&self) -> (String, usize) {
        let animation = self
            .harness
            .world()
            .get::<SpriteAnimation>(self.left_tong)
            .expect("a tong animation");
        (animation.current_clip.clone().unwrap_or_default(), animation.current_frame)
    }

    fn clip(&self) -> String {
        format!(
            "{}:{}",
            self.harness
                .world()
                .get::<ClipStateMachine>(self.left_tong)
                .expect("a tong machine")
                .state(),
            self.clip_and_frame().0
        )
    }

    fn pose(&self) -> String {
        pose_of(self.harness.world(), self.left_tong)
    }
}

fn pose_of(world: &World, entity: EntityId) -> String {
    let collider = world.get::<Collider>(entity).expect("a tong collider");
    match &collider.shape {
        ColliderShape::Capsule { a, b, radius } => {
            assert_eq!((*a, *b, *radius), (Vec2::new(0.0, -28.0), Vec2::new(0.0, 28.0), 11.0));
            "Closed".to_string()
        }
        ColliderShape::Compound(parts) => {
            let ColliderShape::Capsule { b, .. } = parts[0] else {
                panic!("the first jaw part is an arm capsule");
            };
            match b.x {
                17.5 => "Open",
                14.5 => "Wide",
                10.5 => "Narrow",
                7.5 => "Twitch",
                other => panic!("no pose has its tip at {other}"),
            }
            .to_string()
        }
        other => panic!("a jaw is capsules, not {other:?}"),
    }
}

#[test]
fn the_collider_follows_the_previously_drawn_frame_and_transitions_start_that_tick() {
    let mut host = Host::new();
    host.step(DELTA, &[]);
    assert_eq!(host.clip_and_frame(), ("open_up".to_string(), 0), "the tail started the rest clip");
    assert_eq!(host.pose(), "Open");

    // The close is asked for in this tick's early phase. Its clip is selected in
    // the tail of the same tick (frame 0), while the collider the tick wore is
    // the pose of the frame that was drawn when the phase began.
    host.step(DELTA, &[InputEvent::KeyPressed(KeyCode::KeyD)]);
    assert_eq!(host.clip(), "closing_up:closing_up");
    assert_eq!(host.clip_and_frame().1, 0, "same-tick transition starts at frame 0");
    assert_eq!(host.pose(), "Open", "the step collides with the previously drawn frame");

    host.step(DELTA, &[]);
    assert_eq!(host.pose(), "Wide", "the next tick reads frame 0 of the close");
    assert_eq!(host.clip_and_frame(), ("closing_up".to_string(), 1));

    host.step(DELTA, &[]);
    assert_eq!(host.pose(), "Narrow");

    host.step(DELTA, &[]);
    assert_eq!(host.pose(), "Closed");

    host.step(DELTA, &[]);
    assert_eq!(host.clip(), "closed_up:closed_up", "the close ended shut in the tail");
    assert_eq!(host.pose(), "Closed");
}

#[test]
fn one_long_delta_advances_a_whole_clip_in_the_tail() {
    let mut host = Host::new();
    host.step(DELTA, &[]);
    host.step(DELTA, &[InputEvent::KeyPressed(KeyCode::KeyD)]);
    assert_eq!(host.clip_and_frame(), ("closing_up".to_string(), 0));

    // Half a second against a 0.3 s clip: the tail runs it to its end and moves
    // the machine on, while the phase still read the frame that was drawn.
    host.step(0.5, &[]);
    assert_eq!(host.pose(), "Wide", "the long tick still collides with the drawn frame 0");
    assert_eq!(host.clip(), "closed_up:closed_up", "and the tail finished the whole close");

    host.step(DELTA, &[]);
    assert_eq!(host.pose(), "Closed");
}

#[test]
fn a_serve_is_refused_in_the_frame_between_the_winning_goal_and_game_over() {
    let mut host = Host::new();
    host.step(DELTA, &[]);
    host.set_blackboard_int("left_score", 6);
    // Put the meatball inside the right goal sensor; the next step drains the
    // started contact and the goal awards the left side its seventh point.
    host.set_ball_position(Vec2::new(400.0, 0.0));
    host.step(DELTA, &[]);
    assert_eq!(host.int("left_score", 0), 7, "the winning goal scored");
    assert!(!host.boolean("game_over", false), "the scoreboard has not seen seven yet");

    // The immediate next frame: the goal's score is on the blackboard, game_over
    // is not. Without the score guard this press launches another rally.
    host.step(DELTA, &[InputEvent::KeyPressed(KeyCode::Space)]);
    assert!(host.boolean("game_over", false), "the scoreboard declares the win");
    assert!(host.boolean("serving", true), "the serve is still pending");
    assert_eq!(host.ball_position(), Vec2::ZERO, "no rally launched");
    assert_eq!(host.ball_velocity(), Vec2::ZERO, "the refused serve never launched");

    for _ in 0..3 {
        host.step(DELTA, &[]);
    }
    assert_eq!(host.ball_position(), Vec2::ZERO, "the meatball never left the centre");
    assert_eq!(host.int("left_score", 0), 7);
    assert_eq!(host.int("right_score", 0), 0);
    let errors_are_empty = host.harness.context(|_, ctx| ctx.scripts.errors().is_empty());
    assert!(errors_are_empty);
}

#[test]
fn the_scoreboards_edited_threshold_controls_the_winner_and_the_serve_refusal() {
    let mut host = Host::new();
    // The editable threshold lives on the scoreboard, configured before the
    // host's first frame starts its scripts.
    host.set_script_param("Scoreboard", "winning_score", ScriptValue::I32(11));
    host.step(DELTA, &[]);

    host.set_blackboard_int("left_score", 6);
    host.set_ball_position(Vec2::new(400.0, 0.0));
    host.step(DELTA, &[]);
    assert_eq!(host.int("left_score", 0), 7, "the seventh point scored");
    assert!(!host.boolean("game_over", false), "seven is below the edited threshold");

    // The serve at seven is allowed: the match is still live.
    host.step(DELTA, &[InputEvent::KeyPressed(KeyCode::Space)]);
    assert!(!host.boolean("game_over", false), "the scoreboard has not reached eleven");
    assert!(!host.boolean("serving", true), "the serve went");
    assert_ne!(host.ball_position(), Vec2::ZERO, "the meatball launched");

    // Release the serve key so the refusal press below is a new Action1.
    host.step(DELTA, &[InputEvent::KeyReleased(KeyCode::Space)]);

    // The served ball still travels left; placing it past the goal sensor lets
    // the step carry it inside, for a real right-goal contact at eleven.
    host.set_blackboard_int("left_score", 10);
    host.set_ball_position(Vec2::new(425.0, 0.0));
    host.step(DELTA, &[]);
    assert_eq!(host.int("left_score", 0), 11, "the eleventh point scored");
    assert!(!host.boolean("game_over", false), "the scoreboard has not seen eleven yet");

    // The immediate next frame: the goal's score is on the blackboard, game_over
    // is not. The shared threshold refuses the serve and declares the win.
    host.step(DELTA, &[InputEvent::KeyPressed(KeyCode::Space)]);
    assert!(host.boolean("game_over", false), "the scoreboard declares the win at eleven");
    assert!(host.boolean("serving", true), "the serve is still pending");
    assert_eq!(host.ball_position(), Vec2::ZERO, "no rally launched");
    assert_eq!(host.ball_velocity(), Vec2::ZERO, "the refused serve never launched");

    for _ in 0..3 {
        host.step(DELTA, &[]);
    }
    assert_eq!(host.ball_position(), Vec2::ZERO, "the meatball never left the centre");
    assert_eq!(host.int("left_score", 0), 11);
    assert_eq!(host.int("right_score", 0), 0);
    let errors_are_empty = host.harness.context(|_, ctx| ctx.scripts.errors().is_empty());
    assert!(errors_are_empty);
}

#[test]
fn a_nonpositive_threshold_plays_as_a_one_point_match() {
    let mut host = Host::new();
    host.set_script_param("Scoreboard", "winning_score", ScriptValue::I32(0));
    host.step(DELTA, &[]);

    // 0:0 is below the clamped minimum of one: no winner, no restart loop.
    assert!(!host.boolean("game_over", false), "a zero threshold clamps to one");

    // The ordinary serve goes.
    host.step(DELTA, &[InputEvent::KeyPressed(KeyCode::Space)]);
    assert!(!host.boolean("game_over", false));
    assert!(!host.boolean("serving", true), "the ordinary serve went");
    assert_ne!(host.ball_position(), Vec2::ZERO, "the meatball launched");
    host.step(DELTA, &[InputEvent::KeyReleased(KeyCode::Space)]);

    // One real right-goal contact is the whole match at the clamped threshold.
    host.set_ball_position(Vec2::new(425.0, 0.0));
    host.step(DELTA, &[]);
    assert_eq!(host.int("left_score", 0), 1, "the point scored");
    assert!(!host.boolean("game_over", false), "the scoreboard has not seen it yet");

    // The normal path: the immediate press is refused and declares the win.
    host.step(DELTA, &[InputEvent::KeyPressed(KeyCode::Space)]);
    assert!(host.boolean("game_over", false), "one wins at the clamped threshold");
    assert!(host.boolean("serving", true), "the serve is still pending");
    assert_eq!(host.ball_position(), Vec2::ZERO, "no rally launched");
    assert_eq!(host.ball_velocity(), Vec2::ZERO, "the refused serve never launched");

    // Action1 restarts the match, and the fresh 0:0 does not win again.
    host.step(DELTA, &[InputEvent::KeyReleased(KeyCode::Space)]);
    host.step(DELTA, &[InputEvent::KeyPressed(KeyCode::Space)]);
    assert!(!host.boolean("game_over", false), "Action1 restarts the match");
    assert_eq!(host.int("left_score", 0), 0);
    assert_eq!(host.int("right_score", 0), 0);
    host.step(DELTA, &[]);
    assert!(!host.boolean("game_over", false), "the restarted 0:0 is not a win");
    let errors_are_empty = host.harness.context(|_, ctx| ctx.scripts.errors().is_empty());
    assert!(errors_are_empty);
}

#[test]
fn a_lowered_threshold_between_frames_declares_the_win_and_resets_the_ball() {
    let mut host = Host::new();
    host.set_script_param("Scoreboard", "winning_score", ScriptValue::I32(11));
    host.step(DELTA, &[]);

    host.set_blackboard_int("left_score", 6);
    host.set_ball_position(Vec2::new(400.0, 0.0));
    host.step(DELTA, &[]);
    assert_eq!(host.int("left_score", 0), 7, "the seventh point scored");
    assert!(!host.boolean("game_over", false), "seven is below the old threshold");

    // The live edit lands between frames: the Ball's early phase still reads the
    // published eleven and launches, while the scoreboard's update sees seven.
    host.set_script_param("Scoreboard", "winning_score", ScriptValue::I32(7));
    host.step(DELTA, &[InputEvent::KeyPressed(KeyCode::Space)]);
    assert!(host.boolean("game_over", false), "the lowered threshold declares the win");
    assert!(host.boolean("serving", true), "the declaration restores the serve");
    assert_ne!(host.ball_velocity(), Vec2::ZERO, "the serve launched before the winner reset");

    // The declaration reset the body; the next step's writeback mirrors it into
    // the transform this fixture reads.
    host.step(DELTA, &[]);
    assert_eq!(host.ball_position(), Vec2::ZERO, "the launched rally was cancelled");

    for _ in 0..3 {
        host.step(DELTA, &[]);
    }
    assert_eq!(host.ball_position(), Vec2::ZERO, "the meatball stays at the centre");
    assert_eq!(host.int("left_score", 0), 7);
    let errors_are_empty = host.harness.context(|_, ctx| ctx.scripts.errors().is_empty());
    assert!(errors_are_empty);
}

#[test]
fn the_full_scenarios_leave_no_script_errors() {
    let mut host = Host::new();
    host.step(DELTA, &[]);
    host.step(DELTA, &[InputEvent::KeyPressed(KeyCode::Space)]);
    for _ in 0..30 {
        host.step(DELTA, &[]);
    }
    host.step(DELTA, &[InputEvent::KeyReleased(KeyCode::Space)]);
    host.step(DELTA, &[InputEvent::KeyPressed(KeyCode::KeyD)]);
    for _ in 0..10 {
        host.step(DELTA, &[]);
    }
    let errors_are_empty = host.harness.context(|_, ctx| ctx.scripts.errors().is_empty());
    assert!(errors_are_empty, "the whole scenario ran without a script error");
}
