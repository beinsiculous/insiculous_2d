//! A save writes a prefab's instances as instances: the prefab's name, and the fields that differ.

use ecs::behavior::{Behavior, EntityTag};
use ecs::{PrefabOrigin, Transform2D, World};
use engine_core::scene_data::{ComponentData, EntityData, SceneData};
use engine_core::scene_loader::SceneLoader;
use engine_core::test_support::{load_ron, save_to_ron};
use glam::Vec2;

const SCENE: &str = r#"SceneData(
    name: "Instances",
    prefabs: {
        "Guard": PrefabData(components: [
            Transform2D(scale: (2.0, 2.0)),
            Sprite(color: (0.5, 0.5, 0.5, 1.0), depth: 1.0),
            RigidBody(body_type: Static, linear_damping: 5.0),
            Collider(shape: Box(half_extents: (4.0, 4.0))),
            Behavior(Collectible(score_value: 5)),
        ]),
        "Unused": PrefabData(components: [Transform2D()]),
    },
    entities: [
        EntityData(
            name: Some("guard"),
            prefab: Some("Guard"),
            overrides: [Transform2D(position: (3.0, 4.0)), Collider(shape: Circle(radius: 9.0))],
            components: [EntityTag(tag: "post")],
        ),
    ],
)"#;

fn saved(world: &World) -> (SceneData, EntityData) {
    let text = save_to_ron(world);
    let scene = SceneLoader::parse(&text).expect("the saved scene parses");
    let guard = scene.entities[0].clone();
    (scene, guard)
}

fn override_fields(entity: &EntityData) -> Vec<Vec<&str>> {
    let fields = entity.overrides.iter().map(|layer| layer.fields.iter().flatten().map(String::as_str).collect());
    fields.collect()
}

/// `scene`'s entity as it loads, sorted, for comparing two files that say it differently.
fn effective(scene: &SceneData, entity: &EntityData) -> Vec<String> {
    let components = SceneLoader::effective_components(scene, entity).expect("the layers merge");
    let mut texts: Vec<String> =
        components.iter().map(|component| serde_json::to_string(component).expect("a component")).collect();
    texts.sort();
    texts
}

#[test]
fn an_untouched_instance_saves_as_it_was_written() {
    let (world, _) = load_ron(SCENE);
    let (scene, guard) = saved(&world);

    assert_eq!(guard.prefab.as_deref(), Some("Guard"));
    assert_eq!(override_fields(&guard), [vec!["position"], vec!["shape"]]);
    assert!(matches!(&guard.components[..], [ComponentData::EntityTag { tag }] if tag == "post"));
    assert!(scene.prefabs.contains_key("Unused"), "a prefab only the game spawns stays in the file");
    let source = SceneLoader::parse(SCENE).expect("the source parses");
    assert_eq!(effective(&scene, &guard), effective(&source, &source.entities[0]));
    let (reloaded, _) = load_ron(&save_to_ron(&world));
    assert_eq!(save_to_ron(&reloaded), save_to_ron(&world), "a second save changes nothing");
}

#[test]
fn an_edit_saves_as_an_override_of_the_field_it_changed() {
    let (mut world, instance) = load_ron(SCENE);
    let guard = instance.get_entity("guard").expect("the guard");
    world.get_mut::<Transform2D>(guard).expect("a transform").position = Vec2::ZERO;
    world.get_mut::<Transform2D>(guard).expect("a transform").rotation = 1.0;
    world.add_component(&guard, Behavior::Collectible {
        score_value: 7,
        despawn_on_collect: true,
        collector_tag: "player".to_string(),
    }).expect("the behavior is replaced");

    let (scene, written) = saved(&world);

    assert_eq!(override_fields(&written), [vec!["rotation"], vec!["shape"], vec![]]);
    let texts = effective(&scene, &written).join(" ");
    assert!(texts.contains("\"rotation\":1.0") && texts.contains("\"score_value\":7"), "{texts}");
}

#[test]
fn an_instance_missing_a_prefab_component_is_written_on_its_own() {
    let (mut world, instance) = load_ron(SCENE);
    let guard = instance.get_entity("guard").expect("the guard");
    world.remove_component::<Behavior>(&guard).expect("the behavior goes");

    let (scene, written) = saved(&world);

    assert_eq!(written.prefab, None, "a scene file cannot take a prefab's component away");
    assert!(written.overrides.is_empty());
    assert!(!effective(&scene, &written).join(" ").contains("Collectible"));
}

#[test]
fn an_entity_whose_prefab_the_scene_does_not_define_is_written_on_its_own() {
    let mut world = World::new();
    let entity = world.create_entity();
    world.add_component(&entity, EntityTag::new("stray")).expect("a fresh entity");
    world.add_component(&entity, PrefabOrigin { prefab: "Elsewhere".to_string() }).expect("a fresh entity");

    let (_, written) = saved(&world);

    assert_eq!(written.prefab, None);
    assert_eq!(written.components.len(), 1, "the origin itself is never written: {written:?}");
}

#[test]
fn a_value_no_number_describes_still_saves_a_scene_that_opens() {
    for position in [Vec2::new(f32::NAN, 0.0), Vec2::new(f32::INFINITY, 1.0)] {
        let (mut world, instance) = load_ron(SCENE);
        let guard = instance.get_entity("guard").expect("the guard");
        world.get_mut::<Transform2D>(guard).expect("a transform").position = position;

        let (reloaded, instance) = load_ron(&save_to_ron(&world));

        let guard = instance.get_entity("guard").expect("the guard");
        let read = reloaded.get::<Transform2D>(guard).expect("a transform").position;
        assert_eq!((read.x.to_string(), read.y), (position.x.to_string(), position.y));
    }
}
