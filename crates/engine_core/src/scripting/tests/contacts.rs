//! Headless tests for `ScriptContact` and `ScriptView::contact` queries.

use std::fs;

use glam::Vec2;
use tempfile::tempdir;

use common::Transform2D;
use ecs::blackboard::Blackboard;
use ecs::script::{ScriptRef, ScriptValue, Scripts};
use ecs::{EntityId, Name, System};
use physics::{
    Collider, CollisionData, CollisionEvent, ContactPoint, PhysicsConfig, PhysicsSystem, RigidBody,
};

use crate::scripting::runner::ScriptRunner;
use crate::scripting::view::{ScriptCollision, ScriptContact, ScriptView, SelfView};

use super::{test_inputs, test_world};

fn step_scripted_physics(
    runner: &mut ScriptRunner,
    world: &mut ecs::World,
    physics: &mut PhysicsSystem,
    input: &input::InputHandler,
    players: &input::InputSettings,
    delta_time: f32,
) {
    runner.early_update(world, input, players, delta_time, Some(physics));
    physics.update(world, delta_time);
    let collisions = physics.take_collision_events();
    runner.update(world, input, players, delta_time, &collisions, Some(physics));
}

fn board_bool(world: &ecs::World, key: &str) -> Option<bool> {
    let board = world.resource::<Blackboard>()?;
    match board.get(key) {
        Some(ScriptValue::Bool(value)) => Some(*value),
        _ => None,
    }
}

fn board_float(world: &ecs::World, key: &str) -> Option<f32> {
    let board = world.resource::<Blackboard>()?;
    match board.get(key) {
        Some(ScriptValue::F32(value)) => Some(*value),
        _ => None,
    }
}

#[test]
fn test_contact_returns_world_point_and_normal_oriented_from_first_to_second() {
    let brick = EntityId::new();
    let ball = EntityId::new();
    let wall = EntityId::new();
    let sample_contact = ScriptContact {
        point: Vec2::new(12.0, 34.0),
        normal: Vec2::new(0.0, 1.0),
    };
    let stopped_contact = ScriptContact {
        point: Vec2::new(50.0, 60.0),
        normal: Vec2::new(1.0, 0.0),
    };

    let view = ScriptView {
        collisions: vec![
            ScriptCollision {
                entity_a: brick,
                entity_b: ball,
                name_a: Some("Brick".to_string()),
                name_b: Some("Ball".to_string()),
                started: true,
                stopped: false,
                contact: Some(sample_contact),
            },
            ScriptCollision {
                entity_a: ball,
                entity_b: wall,
                name_a: Some("Ball".to_string()),
                name_b: Some("Wall".to_string()),
                started: false,
                stopped: true,
                contact: Some(stopped_contact),
            },
        ],
        ..Default::default()
    };

    let forward = view.contact("Brick", "Ball").expect("started collision has contact");
    assert_eq!(forward.point, Vec2::new(12.0, 34.0));
    assert_eq!(forward.normal, Vec2::new(0.0, 1.0));

    let reversed = view.contact("Ball", "Brick").expect("reversed order flips normal");
    assert_eq!(reversed.point, Vec2::new(12.0, 34.0));
    assert_eq!(reversed.normal, Vec2::new(0.0, -1.0));

    let brick_self = SelfView::new(brick, Some("Brick".to_string()), Transform2D::default(), Vec2::ZERO);
    let ball_self = SelfView::new(ball, Some("Ball".to_string()), Transform2D::default(), Vec2::ZERO);
    assert_eq!(view.contact_with(&brick_self, "Ball"), Some(forward));
    assert_eq!(view.contact_with(&ball_self, "Brick"), Some(reversed));

    assert!(view.contact("Ball", "Wall").is_none(), "stopped events report no contact");
    assert!(view.contact("Brick", "Wall").is_none(), "unrelated pair returns none");
}

#[test]
fn test_select_contact_picks_deepest_finite_contact_and_skips_degenerate_ones() {
    let mut world = test_world();
    let (input, players) = test_inputs();
    let dir = tempdir().expect("tempdir");

    fs::write(
        dir.path().join("probe.rhai"),
        r#"
            fn update(me, view, params, cmd, dt) {
                let hit = view.contact("Brick", "Ball");
                if hit != () {
                    cmd.set_blackboard_float("hit_x", hit.point.x);
                    cmd.set_blackboard_float("hit_y", hit.point.y);
                    cmd.set_blackboard_float("norm_x", hit.normal.x);
                    cmd.set_blackboard_float("norm_y", hit.normal.y);
                }
            }
        "#,
    )
    .expect("wrote script");

    let mut runner = ScriptRunner::new();
    runner.reset(&mut world, dir.path().to_str().unwrap());

    let brick = world.create_entity();
    world.add_component(&brick, Name::new("Brick")).unwrap();
    let mut script_ref = ScriptRef::new("probe");
    script_ref.source_path = "probe.rhai".to_string();
    world.add_component(&brick, Scripts(vec![script_ref])).unwrap();

    let ball = world.create_entity();
    world.add_component(&ball, Name::new("Ball")).unwrap();

    let collision = CollisionData {
        event: CollisionEvent {
            entity_a: brick,
            entity_b: ball,
            started: true,
            stopped: false,
        },
        contacts: vec![
            ContactPoint {
                point: Vec2::new(f32::NAN, 0.0),
                normal: Vec2::new(0.0, 1.0),
                depth: -100.0,
            },
            ContactPoint {
                point: Vec2::new(2.0, 3.0),
                normal: Vec2::ZERO,
                depth: -50.0,
            },
            ContactPoint {
                point: Vec2::new(9.0, 9.0),
                normal: Vec2::splat(f32::MAX),
                depth: -75.0,
            },
            ContactPoint {
                point: Vec2::new(1.0, 1.0),
                normal: Vec2::new(0.0, 3.0),
                depth: -1.0,
            },
            ContactPoint {
                point: Vec2::new(5.0, 8.0),
                normal: Vec2::new(0.0, 4.0),
                depth: -6.0,
            },
        ],
    };

    runner.early_update(&mut world, &input, &players, 1.0 / 60.0, None);
    runner.update(&mut world, &input, &players, 1.0 / 60.0, &[collision], None);

    assert!(runner.errors().is_empty(), "errors: {:?}", runner.errors());
    assert_eq!(board_float(&world, "hit_x"), Some(5.0));
    assert_eq!(board_float(&world, "hit_y"), Some(8.0));
    assert_eq!(board_float(&world, "norm_x"), Some(0.0));
    assert_eq!(board_float(&world, "norm_y"), Some(1.0));
}

fn run_floor_ball_scenario(spawn_floor_first: bool) {
    let mut world = test_world();
    let (input, players) = test_inputs();
    let mut physics = PhysicsSystem::with_config(PhysicsConfig {
        gravity: Vec2::new(0.0, -500.0),
        ..Default::default()
    });
    let dir = tempdir().expect("tempdir");

    fs::write(
        dir.path().join("ball_probe.rhai"),
        r#"
            fn early_update(me, view, params, cmd, dt) {
                if view.frame == 0 {
                    cmd.set_blackboard_bool("early_empty", view.contact("Floor", "Ball") == ());
                }
            }

            fn update(me, view, params, cmd, dt) {
                let from_floor = view.contact("Floor", "Ball");
                let from_ball = view.contact("Ball", "Floor");
                let from_me = view.contact(me, "Floor");
                if view.frame == 0 {
                    cmd.set_blackboard_bool("frame0_present", from_floor != ());
                    cmd.set_blackboard_float("floor_norm_y", from_floor.normal.y);
                    cmd.set_blackboard_float("ball_norm_y", from_ball.normal.y);
                    cmd.set_blackboard_float("me_norm_y", from_me.normal.y);
                    cmd.set_blackboard_float("point_x", from_floor.point.x);
                    cmd.set_blackboard_float("point_y", from_floor.point.y);
                } else if view.frame == 1 {
                    cmd.set_blackboard_bool("frame1_empty", from_floor == ());
                }
            }
        "#,
    )
    .expect("wrote script");

    let mut runner = ScriptRunner::new();
    runner.reset(&mut world, dir.path().to_str().unwrap());

    let spawn_floor = |target_world: &mut ecs::World| {
        let floor = target_world.create_entity();
        target_world.add_component(&floor, Name::new("Floor")).unwrap();
        target_world.add_component(&floor, Transform2D::new(Vec2::ZERO)).unwrap();
        target_world.add_component(&floor, RigidBody::new_static()).unwrap();
        target_world
            .add_component(&floor, Collider::box_collider(100.0, 20.0).with_restitution(0.0))
            .unwrap();
    };

    let spawn_ball = |target_world: &mut ecs::World| {
        let ball = target_world.create_entity();
        target_world.add_component(&ball, Name::new("Ball")).unwrap();
        target_world.add_component(&ball, Transform2D::new(Vec2::new(0.0, 18.0))).unwrap();
        target_world.add_component(&ball, RigidBody::new_dynamic()).unwrap();
        target_world
            .add_component(&ball, Collider::box_collider(20.0, 20.0).with_restitution(0.0))
            .unwrap();
        let mut script_ref = ScriptRef::new("ball_probe");
        script_ref.source_path = "ball_probe.rhai".to_string();
        target_world.add_component(&ball, Scripts(vec![script_ref])).unwrap();
    };

    if spawn_floor_first {
        spawn_floor(&mut world);
        spawn_ball(&mut world);
    } else {
        spawn_ball(&mut world);
        spawn_floor(&mut world);
    }

    step_scripted_physics(&mut runner, &mut world, &mut physics, &input, &players, 1.0 / 60.0);
    step_scripted_physics(&mut runner, &mut world, &mut physics, &input, &players, 1.0 / 60.0);

    assert!(runner.errors().is_empty(), "errors: {:?}", runner.errors());
    assert_eq!(board_bool(&world, "early_empty"), Some(true));
    assert_eq!(board_bool(&world, "frame0_present"), Some(true));
    assert_eq!(board_bool(&world, "frame1_empty"), Some(true));

    let floor_norm_y = board_float(&world, "floor_norm_y").unwrap();
    let ball_norm_y = board_float(&world, "ball_norm_y").unwrap();
    let me_norm_y = board_float(&world, "me_norm_y").unwrap();
    let point_x = board_float(&world, "point_x").unwrap();
    let point_y = board_float(&world, "point_y").unwrap();

    assert!(
        floor_norm_y > 0.9,
        "normal from Floor to Ball must point up (+Y), got {floor_norm_y} (spawn_floor_first={spawn_floor_first})"
    );
    assert!(
        ball_norm_y < -0.9,
        "normal from Ball to Floor must point down (-Y), got {ball_norm_y} (spawn_floor_first={spawn_floor_first})"
    );
    assert!(
        (me_norm_y - ball_norm_y).abs() < 1e-5,
        "view.contact(me, \"Floor\") must agree with view.contact(\"Ball\", \"Floor\")"
    );
    assert!(point_x.abs() <= 10.5, "contact point x near overlap, got {point_x}");
    assert!(
        (point_y - 9.0).abs() <= 2.5,
        "contact point y near top of Floor (y=10), got {point_y}"
    );
}

#[test]
fn test_real_physics_contact_normal_is_deterministic_regardless_of_spawn_order() {
    run_floor_ball_scenario(true);
    run_floor_ball_scenario(false);
}

#[test]
fn test_sensor_collision_has_no_contact_point_while_has_collision_is_true() {
    let mut world = test_world();
    let (input, players) = test_inputs();
    let mut physics = PhysicsSystem::with_config(PhysicsConfig {
        gravity: Vec2::ZERO,
        ..Default::default()
    });
    let dir = tempdir().expect("tempdir");

    fs::write(
        dir.path().join("sensor_probe.rhai"),
        r#"
            fn update(me, view, params, cmd, dt) {
                cmd.set_blackboard_bool("collided", view.has_collision("Sensor", "Ball"));
                cmd.set_blackboard_bool("contact_empty", view.contact("Sensor", "Ball") == ());
            }
        "#,
    )
    .expect("wrote script");

    let mut runner = ScriptRunner::new();
    runner.reset(&mut world, dir.path().to_str().unwrap());

    let sensor = world.create_entity();
    world.add_component(&sensor, Name::new("Sensor")).unwrap();
    world.add_component(&sensor, Transform2D::new(Vec2::ZERO)).unwrap();
    world.add_component(&sensor, RigidBody::new_static()).unwrap();
    world
        .add_component(&sensor, Collider::box_collider(40.0, 40.0).as_sensor())
        .unwrap();

    let ball = world.create_entity();
    world.add_component(&ball, Name::new("Ball")).unwrap();
    world.add_component(&ball, Transform2D::new(Vec2::ZERO)).unwrap();
    world.add_component(&ball, RigidBody::new_dynamic()).unwrap();
    world.add_component(&ball, Collider::box_collider(20.0, 20.0)).unwrap();
    let mut script_ref = ScriptRef::new("sensor_probe");
    script_ref.source_path = "sensor_probe.rhai".to_string();
    world.add_component(&ball, Scripts(vec![script_ref])).unwrap();

    step_scripted_physics(&mut runner, &mut world, &mut physics, &input, &players, 1.0 / 60.0);

    assert!(runner.errors().is_empty(), "errors: {:?}", runner.errors());
    assert_eq!(board_bool(&world, "collided"), Some(true));
    assert_eq!(board_bool(&world, "contact_empty"), Some(true));
}

#[test]
fn test_unnamed_entity_can_query_contact_with_me() {
    let mut world = test_world();
    let (input, players) = test_inputs();
    let mut physics = PhysicsSystem::with_config(PhysicsConfig {
        gravity: Vec2::ZERO,
        ..Default::default()
    });
    let dir = tempdir().expect("tempdir");

    fs::write(
        dir.path().join("unnamed_probe.rhai"),
        r#"
            fn update(me, view, params, cmd, dt) {
                let hit = view.contact(me, "Wall");
                if hit != () {
                    cmd.set_blackboard_bool("saw_hit", true);
                    cmd.set_blackboard_float("norm_x", hit.normal.x);
                }
            }
        "#,
    )
    .expect("wrote script");

    let mut runner = ScriptRunner::new();
    runner.reset(&mut world, dir.path().to_str().unwrap());

    let wall = world.create_entity();
    world.add_component(&wall, Name::new("Wall")).unwrap();
    world.add_component(&wall, Transform2D::new(Vec2::ZERO)).unwrap();
    world.add_component(&wall, RigidBody::new_static()).unwrap();
    world.add_component(&wall, Collider::box_collider(20.0, 40.0)).unwrap();

    let unnamed = world.create_entity();
    world.add_component(&unnamed, Transform2D::new(Vec2::new(18.0, 0.0))).unwrap();
    world.add_component(&unnamed, RigidBody::new_dynamic()).unwrap();
    world.add_component(&unnamed, Collider::box_collider(20.0, 20.0)).unwrap();
    let mut script_ref = ScriptRef::new("unnamed_probe");
    script_ref.source_path = "unnamed_probe.rhai".to_string();
    world.add_component(&unnamed, Scripts(vec![script_ref])).unwrap();

    step_scripted_physics(&mut runner, &mut world, &mut physics, &input, &players, 1.0 / 60.0);

    assert!(runner.errors().is_empty(), "errors: {:?}", runner.errors());
    assert_eq!(board_bool(&world, "saw_hit"), Some(true));
    let norm_x = board_float(&world, "norm_x").unwrap();
    assert!(norm_x < -0.9, "normal from unnamed (+X) to Wall (0) must point -X, got {norm_x}");
}
