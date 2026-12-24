//! What one script phase costs over 200 named entities, 30 of them carrying a Rhai script that
//! reads three names and writes one command.
//!
//! `view` is a phase with nothing to dispatch, so it is the view being built. `view and dispatch`
//! is the same world with its 30 scripts. Their difference is the dispatch. A frame runs two
//! phases. The baseline is in this crate's CLAUDE.md.

use criterion::{criterion_group, criterion_main, Criterion};
use ecs::script::{ScriptRef, Scripts};
use ecs::sprite_components::Name;
use ecs::World;
use engine_core::prelude::{InputSettings, Transform2D};
use engine_core::scripting::ScriptRunner;
use glam::Vec2;
use input::InputHandler;

const ENTITIES: usize = 200;
const INSTANCES: usize = 30;
const SCRIPT_PATH: &str = "scripts/reader.rhai";
const SCRIPT: &str = r#"
fn early_update(me, view, params, cmd, dt) {
    let first = view.position("entity 1");
    let second = view.position("entity 100");
    let third = view.position("entity 199");
    cmd.set_blackboard_float("sum", first.x + second.x + third.x);
}
"#;

fn world_with(instances: usize) -> World {
    let mut world = World::new();
    for index in 0..ENTITIES {
        let entity = world.create_entity();
        world.add_component(&entity, Name::new(format!("entity {index}"))).expect("a fresh entity");
        world
            .add_component(&entity, Transform2D::new(Vec2::new(index as f32, 0.0)))
            .expect("a fresh entity");
        if index < instances {
            let script = ScriptRef { source_path: SCRIPT_PATH.to_string(), ..Default::default() };
            world.add_component(&entity, Scripts(vec![script])).expect("a fresh entity");
        }
    }
    world
}

fn benchmark_script_phase(criterion: &mut Criterion) {
    let project = tempfile::tempdir().expect("a temporary directory");
    std::fs::create_dir_all(project.path().join("scripts")).expect("a directory");
    std::fs::write(project.path().join(SCRIPT_PATH), SCRIPT).expect("the script is written");
    let input = InputHandler::new();
    let players = InputSettings::default_two_player();

    let mut group = criterion.benchmark_group("script phase, 200 named entities");
    for (name, instances) in [("view", 0), ("view and dispatch, 30 instances", INSTANCES)] {
        let mut world = world_with(instances);
        let mut runner = ScriptRunner::new();
        runner.reset(&mut world, &project.path().to_string_lossy());
        let mut phase = |world: &mut World| {
            runner.early_update(world, &input, &players, 1.0 / 60.0, None);
            assert!(runner.errors().is_empty(), "{:?}", runner.errors());
        };
        phase(&mut world);
        group.bench_function(name, |bencher| bencher.iter(|| phase(&mut world)));
    }
    group.finish();
}

criterion_group!(benches, benchmark_script_phase);
criterion_main!(benches);
