//! A full-host timing check for the clip-frame view.
//!
//! The script phases run inside the game's own update, with the tail's
//! animation pass after them, so a script reads the frame the previous tick
//! drew — except in the tick its own early hook starts the clip, which the
//! update hook of that same tick already sees. The host below is the loop
//! `docs/SCRIPTING.md` documents: the game owns the physics step and steps the
//! runner around it.

use std::fs;

use glam::Vec2;

use ecs::blackboard::Blackboard;
use ecs::script::{ScriptRef, ScriptValue, Scripts};
use ecs::sprite_components::{AnimationClip, SheetGrid, SpriteAnimation};
use ecs::{EntityId, Name, System};
use physics::{PhysicsConfig, PhysicsSystem};

use crate::contexts::GameContext;
use crate::game::Game;
use crate::game_config::GameConfig;
use crate::test_support::GameHarness;

/// An eight-frame clip at 10 fps, so a 0.3 s frame advances three of them
/// without wrapping.
fn animation() -> SpriteAnimation {
    SpriteAnimation::new(SheetGrid::new(8, 1))
        .with_clip("walk", AnimationClip::new(vec![0, 1, 2, 3, 4, 5, 6, 7], 10.0))
}

const SCRIPT: &str = r#"fn early_update(me, view, params, cmd, dt) {
    let frame = view.current_clip_frame(me);
    cmd.set_blackboard_int("early_frame", if frame == () { -1 } else { frame });
    cmd.ensure_clip(me, "walk");
}

fn update(me, view, params, cmd, dt) {
    let frame = view.current_clip_frame(me);
    cmd.set_blackboard_int("update_frame", if frame == () { -1 } else { frame });
}
"#;

struct Host {
    physics: PhysicsSystem,
    walker: Option<EntityId>,
}

impl Host {
    fn new() -> Self {
        Self {
            physics: PhysicsSystem::with_config(PhysicsConfig {
                gravity: Vec2::ZERO,
                ..Default::default()
            }),
            walker: None,
        }
    }
}

impl Game for Host {
    fn init(&mut self, ctx: &mut GameContext) {
        ctx.scripts.reset(ctx.world, ctx.assets.base_path());
        let walker = ctx.world.create_entity();
        ctx.world.add_component(&walker, Name::new("Walker")).unwrap();
        ctx.world.add_component(&walker, animation()).unwrap();
        let mut script_ref = ScriptRef::new("timing");
        script_ref.source_path = "timing.rhai".to_string();
        ctx.world.add_component(&walker, Scripts(vec![script_ref])).unwrap();
        self.walker = Some(walker);
    }

    fn update(&mut self, ctx: &mut GameContext) {
        ctx.scripts.early_update(
            ctx.world,
            ctx.input,
            ctx.players,
            ctx.delta_time,
            Some(&mut self.physics),
        );
        self.physics.update(ctx.world, ctx.delta_time);
        let collisions = self.physics.take_collision_events();
        ctx.scripts.update(
            ctx.world,
            ctx.input,
            ctx.players,
            ctx.delta_time,
            &collisions,
            Some(&mut self.physics),
        );
    }
}

fn harness(dir: &tempfile::TempDir) -> GameHarness<Host> {
    fs::write(dir.path().join("timing.rhai"), SCRIPT).expect("wrote script");
    let config = GameConfig::new("Timing")
        .with_asset_base_path(dir.path().to_str().expect("utf-8 path"));
    GameHarness::new(Host::new(), config)
}

fn blackboard_int(harness: &GameHarness<Host>, key: &str) -> i32 {
    match harness
        .world()
        .resource::<Blackboard>()
        .and_then(|board| board.get(key))
    {
        Some(ScriptValue::I32(value)) => *value,
        other => panic!("no integer '{key}' on the blackboard: {other:?}"),
    }
}

fn drawn_frame(harness: &GameHarness<Host>) -> usize {
    let walker = harness.game().walker.expect("the walker was spawned in init");
    harness
        .world()
        .get::<SpriteAnimation>(walker)
        .expect("the walker has an animation")
        .current_frame
}

#[test]
fn test_a_full_host_frame_reads_the_previously_drawn_frame_and_a_transition_shows_at_once() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut harness = harness(&dir);

    // The early hook's view predates the clip it starts, so it reads no frame;
    // the update hook of the same tick already reads frame 0. The tail then
    // advances one frame, and that is the frame this tick drew.
    harness.step(0.1, &[]);
    assert_eq!(blackboard_int(&harness, "early_frame"), -1);
    assert_eq!(blackboard_int(&harness, "update_frame"), 0);
    assert_eq!(drawn_frame(&harness), 1);

    // From here on the script reads the frame the previous tick drew.
    harness.step(0.1, &[]);
    assert_eq!(blackboard_int(&harness, "early_frame"), 1);
    assert_eq!(blackboard_int(&harness, "update_frame"), 1);
    assert_eq!(drawn_frame(&harness), 2);

    // A delta that advances several frames still leaves the next tick reading
    // the single frame this tick drew: 2 + 3 = 5.
    harness.step(0.3, &[]);
    assert_eq!(blackboard_int(&harness, "early_frame"), 2);
    assert_eq!(blackboard_int(&harness, "update_frame"), 2);
    assert_eq!(drawn_frame(&harness), 5);

    harness.step(0.1, &[]);
    assert_eq!(blackboard_int(&harness, "early_frame"), 5);
    assert_eq!(blackboard_int(&harness, "update_frame"), 5);
    assert_eq!(drawn_frame(&harness), 6);
}
