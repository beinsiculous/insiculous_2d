//! Headless tests for `cmd.set_capsule_collider`: its Rhai input and bounds,
//! the shape it builds, and the collider write it makes.

use std::fs;

use glam::Vec2;
use rhai::Scope;

use common::Transform2D;
use ecs::script::{ScriptRef, Scripts};
use ecs::{EntityId, Name, System};
use physics::{Collider, ColliderShape, CollisionData, PhysicsConfig, PhysicsSystem, RigidBody};

use crate::scripting::collider_commands::ScriptCapsule;
use crate::scripting::commands::{ScriptCommand, ScriptCommands, ScriptCommandsHandle, Target};
use crate::scripting::rhai_bindings::create_rhai_engine;
use crate::scripting::runner::{ScriptErrors, ScriptRunner};
use crate::scripting::triggers::TriggerQueue;

use super::{test_inputs, test_world};

/// Run one `cmd.set_capsule_collider("Body", <capsules>)` call in a fresh
/// engine and report its error, if any, and whatever reached the command
/// queue. Any command on the queue would be one this call let through.
fn try_named_call(capsules: &str) -> (Result<(), String>, Vec<ScriptCommand>) {
    let engine = create_rhai_engine();
    let source =
        format!(r#"fn call_it() {{ cmd.set_capsule_collider("Body", {capsules}); }}"#);
    let ast = engine.compile(&source).expect("the test source compiles");
    let commands = ScriptCommandsHandle::new();
    let mut scope = Scope::new();
    scope.push("cmd", commands.clone());
    let result = engine
        .call_fn::<()>(&mut scope, &ast, "call_it", ())
        .map_err(|error| error.to_string());
    (result, commands.drain())
}

/// Put already-built commands through the deferred pipeline the runner uses.
fn apply_commands(world: &mut ecs::World, commands: Vec<ScriptCommand>) {
    let mut buffer = ScriptCommands::new();
    buffer.commands = commands;
    buffer.apply(
        world,
        None,
        1.0 / 60.0,
        &mut ScriptErrors::new(),
        &mut TriggerQueue::default(),
    );
}

fn apply_capsule(world: &mut ecs::World, entity: EntityId, capsule: ScriptCapsule) {
    apply_commands(
        world,
        vec![ScriptCommand::SetCapsuleCollider {
            target: Target::Entity(entity),
            capsules: vec![capsule],
        }],
    );
}

fn named_entity(world: &mut ecs::World, name: &str) -> EntityId {
    let entity = world.create_entity();
    world.add_component(&entity, Name::new(name)).unwrap();
    world.add_component(&entity, Collider::box_collider(32.0, 32.0)).unwrap();
    entity
}

fn shape_of(world: &ecs::World, entity: EntityId) -> ColliderShape {
    world.get::<Collider>(entity).expect("collider").shape.clone()
}

#[test]
fn test_a_script_writes_one_capsule_as_the_capsule_shape() {
    let mut world = test_world();
    let (input, players) = test_inputs();
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(
        dir.path().join("body.rhai"),
        r#"fn update(me, view, params, cmd, dt) {
               cmd.set_capsule_collider(me, [[vec2(-5.0, -20.0), vec2(5.0, 20.0), 8.0]]);
           }"#,
    )
    .expect("wrote script");

    let mut runner = ScriptRunner::new();
    runner.reset(&mut world, dir.path().to_str().expect("utf-8 path"));

    let entity = world.create_entity();
    let mut script_ref = ScriptRef::new("body");
    script_ref.source_path = "body.rhai".to_string();
    world.add_component(&entity, Scripts(vec![script_ref])).unwrap();
    world.add_component(&entity, Collider::box_collider(32.0, 32.0)).unwrap();

    runner.early_update(&mut world, &input, &players, 0.1, None);
    runner.update(&mut world, &input, &players, 0.1, &[], None);

    assert_eq!(
        shape_of(&world, entity),
        ColliderShape::Capsule {
            a: Vec2::new(-5.0, -20.0),
            b: Vec2::new(5.0, 20.0),
            radius: 8.0,
        }
    );
    assert!(runner.errors().is_empty(), "{:?}", runner.errors());
}

#[test]
fn test_several_capsules_become_a_flattened_compound() {
    let mut world = test_world();
    let body = named_entity(&mut world, "Body");

    let (result, commands) = try_named_call(
        "[[vec2(0.0, 0.0), vec2(-30.0, 40.0), 6.0], [vec2(0.0, 0.0), vec2(30.0, 40.0), 6.0]]",
    );
    result.expect("a valid call queues");
    apply_commands(&mut world, commands);

    assert_eq!(
        shape_of(&world, body),
        ColliderShape::Compound(vec![
            ColliderShape::capsule(Vec2::ZERO, Vec2::new(-30.0, 40.0), 6.0),
            ColliderShape::capsule(Vec2::ZERO, Vec2::new(30.0, 40.0), 6.0),
        ])
    );
}

#[test]
fn test_integer_and_float_radii_are_both_accepted() {
    let mut world = test_world();
    let body = named_entity(&mut world, "Body");

    let (result, commands) =
        try_named_call("[[vec2(0.0, 0.0), vec2(0.0, 10.0), 5], [vec2(0.0, 0.0), vec2(0.0, 12.0), 6.5]]");
    result.expect("an integer and a float radius are both numbers");
    apply_commands(&mut world, commands);

    assert_eq!(
        shape_of(&world, body),
        ColliderShape::Compound(vec![
            ColliderShape::capsule(Vec2::ZERO, Vec2::new(0.0, 10.0), 5.0),
            ColliderShape::capsule(Vec2::ZERO, Vec2::new(0.0, 12.0), 6.5),
        ])
    );
}

#[test]
fn test_malformed_and_out_of_bounds_capsules_are_refused_before_queueing() {
    let entry = "[vec2(0.0, 0.0), vec2(0.0, 10.0), 1.0]";
    let too_many = format!("[{}]", vec![entry; 65].join(", "));

    let cases: [(&str, &str); 12] = [
        ("[]", "at least one capsule"),
        ("[5.0]", "capsule 0: expected [start: Vec2, end: Vec2, radius: number]"),
        ("[[vec2(0.0, 0.0), vec2(0.0, 10.0)]]", "capsule 0: expected"),
        ("[[5.0, vec2(0.0, 10.0), 1.0]]", "capsule 0: start must be a Vec2"),
        ("[[vec2(0.0, 0.0), vec2(0.0, 10.0), \"big\"]]", "capsule 0: radius must be a number"),
        ("[[vec2(1.0e38 * 10.0, 0.0), vec2(0.0, 10.0), 1.0]]", "capsule 0: start.x is not finite"),
        ("[[vec2(20000.0, 0.0), vec2(0.0, 10.0), 1.0]]", "capsule 0: start.x = 20000 is outside"),
        ("[[vec2(0.0, 0.0), vec2(0.0, 10.0), 0.0]]", "capsule 0: radius = 0 is outside"),
        ("[[vec2(0.0, 0.0), vec2(0.0, 10.0), -1.0]]", "capsule 0: radius = -1 is outside"),
        ("[[vec2(0.0, 0.0), vec2(0.0, 10.0), 5000.0]]", "capsule 0: radius = 5000 is outside"),
        ("[[vec2(0.0, 0.0), vec2(0.0, 0.0), 1.0]]", "capsule 0: the cap centres are less than"),
        (
            "[[vec2(0.0, 0.0), vec2(0.0, 10.0), 1.0], [vec2(0.0, 0.0), vec2(0.0, 10.0), 0.0]]",
            "capsule 1: radius = 0 is outside",
        ),
    ];

    for (capsules, expected) in cases {
        let (result, commands) = try_named_call(capsules);
        let error = result.expect_err(capsules);
        assert!(
            error.contains(expected),
            "'{capsules}' should be refused with '{expected}'; got '{error}'"
        );
        assert!(
            commands.is_empty(),
            "'{capsules}' queued a command despite being refused"
        );
    }

    let (result, commands) = try_named_call(&too_many);
    let error = result.expect_err("65 capsules is one past the limit");
    assert!(error.contains("at most 64 capsules; got 65"), "{error}");
    assert!(commands.is_empty());
}

#[test]
fn test_the_capsule_write_preserves_every_other_authored_field() {
    let mut world = test_world();
    let entity = world.create_entity();
    let mut authored = Collider::box_collider(32.0, 64.0)
        .with_offset(Vec2::new(3.0, -4.0))
        .with_friction(0.9)
        .with_restitution(0.25)
        .as_sensor();
    authored.collision_groups = 0b1010;
    authored.collision_filter = 0b0101;
    world.add_component(&entity, authored.clone()).unwrap();

    let capsule = ScriptCapsule {
        start: Vec2::new(-2.0, -12.0),
        end: Vec2::new(2.0, 12.0),
        radius: 3.0,
    };
    apply_capsule(&mut world, entity, capsule);

    let updated = world.get::<Collider>(entity).expect("collider");
    assert_eq!(
        updated.shape,
        ColliderShape::Capsule { a: capsule.start, b: capsule.end, radius: capsule.radius }
    );
    assert_eq!(updated.offset, authored.offset);
    assert_eq!(updated.is_sensor, authored.is_sensor);
    assert_eq!(updated.friction, authored.friction);
    assert_eq!(updated.restitution, authored.restitution);
    assert_eq!(updated.collision_groups, authored.collision_groups);
    assert_eq!(updated.collision_filter, authored.collision_filter);
}

#[test]
fn test_an_unchanged_shape_is_not_written_again() {
    let mut world = test_world();
    let mut physics = PhysicsSystem::with_config(PhysicsConfig {
        gravity: Vec2::ZERO,
        ..Default::default()
    });
    let entity = world.create_entity();
    world.add_component(&entity, Transform2D::new(Vec2::ZERO)).unwrap();
    world.add_component(&entity, RigidBody::new_static()).unwrap();
    world.add_component(&entity, Collider::box_collider(32.0, 32.0)).unwrap();
    physics.update(&mut world, 1.0 / 60.0);

    let capsule = ScriptCapsule {
        start: Vec2::ZERO,
        end: Vec2::new(0.0, 8.0),
        radius: 4.0,
    };
    apply_capsule(&mut world, entity, capsule);
    physics.update(&mut world, 1.0 / 60.0);
    assert_eq!(
        physics.external_edits_pushed_last_update(),
        1,
        "the first write is a changed shape, so rapier rebuilds the collider"
    );

    apply_capsule(&mut world, entity, capsule);
    physics.update(&mut world, 1.0 / 60.0);
    assert_eq!(
        physics.external_edits_pushed_last_update(),
        0,
        "an identical shape is skipped, so the physics value compare sees no edit"
    );
}

#[test]
fn test_a_missing_collider_is_a_warned_no_op() {
    let mut world = test_world();
    let entity = world.create_entity();
    apply_capsule(
        &mut world,
        entity,
        ScriptCapsule { start: Vec2::ZERO, end: Vec2::new(0.0, 8.0), radius: 4.0 },
    );

    assert!(world.get::<Collider>(entity).is_none(), "no collider was invented");
    assert!(world.entities().contains(&entity), "the entity is untouched");
}

#[test]
fn test_a_capsule_write_and_a_despawn_in_one_hook_keep_the_despawn_last() {
    let mut world = test_world();
    let doomed = named_entity(&mut world, "Doomed");
    let survivor = named_entity(&mut world, "Survivor");
    let capsule = ScriptCapsule {
        start: Vec2::ZERO,
        end: Vec2::new(0.0, 8.0),
        radius: 4.0,
    };

    let mut errors = ScriptErrors::new();
    let mut buffer = ScriptCommands::new();
    buffer.commands = vec![
        ScriptCommand::SetCapsuleCollider {
            target: Target::Named("Doomed".to_string()),
            capsules: vec![capsule],
        },
        ScriptCommand::SetCapsuleCollider {
            target: Target::Named("Survivor".to_string()),
            capsules: vec![capsule],
        },
        ScriptCommand::Despawn { target: Target::Named("Doomed".to_string()) },
    ];
    buffer.apply(
        &mut world,
        None,
        1.0 / 60.0,
        &mut errors,
        &mut TriggerQueue::default(),
    );

    assert!(
        errors.as_slice().is_empty(),
        "both names resolved before the despawn applied: {:?}",
        errors.as_slice()
    );
    assert!(!world.entities().contains(&doomed), "the despawn applied");
    assert_eq!(
        shape_of(&world, survivor),
        ColliderShape::Capsule { a: capsule.start, b: capsule.end, radius: capsule.radius },
        "the survivor's write landed before the despawn pass"
    );
}

/// Started and stopped events this frame involving the pair.
fn pair_events(events: &[CollisionData], a: EntityId, b: EntityId) -> (usize, usize) {
    let started = events
        .iter()
        .filter(|data| data.event.started && data.event.involves(a, b))
        .count();
    let stopped = events
        .iter()
        .filter(|data| data.event.stopped && data.event.involves(a, b))
        .count();
    (started, stopped)
}

#[test]
fn test_a_contact_spanning_capsule_replacements_reports_one_started_event() {
    let mut world = test_world();
    let mut physics = PhysicsSystem::with_config(PhysicsConfig {
        gravity: Vec2::ZERO,
        ..Default::default()
    });

    // A sensor wall never pushes the mover out, so the pair stays overlapping
    // while the mover's own shape is replaced under it each frame.
    let wall = world.create_entity();
    world.add_component(&wall, Transform2D::new(Vec2::ZERO)).unwrap();
    world.add_component(&wall, Collider::box_collider(64.0, 64.0).as_sensor()).unwrap();

    let mover = world.create_entity();
    world.add_component(&mover, Transform2D::new(Vec2::new(30.0, 0.0))).unwrap();
    world.add_component(&mover, RigidBody::new_dynamic().with_gravity_scale(0.0)).unwrap();
    world.add_component(&mover, Collider::box_collider(32.0, 32.0)).unwrap();

    let mut started_total = 0;
    let mut stopped_total = 0;

    physics.update(&mut world, 1.0 / 60.0);
    let (started, stopped) = pair_events(&physics.take_collision_events(), wall, mover);
    started_total += started;
    stopped_total += stopped;
    assert_eq!(started_total, 1, "the overlap starts the contact once");

    for step in 0..6 {
        let radius = 4.0 + step as f32;
        apply_capsule(
            &mut world,
            mover,
            ScriptCapsule { start: Vec2::ZERO, end: Vec2::new(0.0, 8.0), radius },
        );
        physics.update(&mut world, 1.0 / 60.0);
        let (started, stopped) = pair_events(&physics.take_collision_events(), wall, mover);
        started_total += started;
        stopped_total += stopped;
    }

    assert_eq!(
        started_total, 1,
        "a rebuilt collider is still the same entity pair, so its contact never restarts"
    );
    assert_eq!(stopped_total, 0, "the contact never ended across the replacements");
}
