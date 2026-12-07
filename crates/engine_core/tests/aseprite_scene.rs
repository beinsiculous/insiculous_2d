use ecs::{Sprite, SpriteAnimation, World};
use engine_core::assets::{AssetConfig, AssetError, AssetManager};
use engine_core::scene_loader::SceneLoader;
use engine_core::scene_serializer::{serialize_to_ron, world_to_scene_data};

const MASTER: &str = "two_layers.ASE";
const MASTER_BYTES: &[u8] = include_bytes!("../fixtures/aseprite/two_layers.aseprite");
const FIRST_CELL: [f32; 4] = [0.0, 0.0, 1.0 / 3.0, 1.0];

#[test]
fn a_master_round_trips_with_tags_and_shares_one_texture_across_scene_and_game_loads() {
    let directory = tempfile::tempdir().unwrap();
    let master_path = directory.path().join(MASTER);
    std::fs::write(&master_path, MASTER_BYTES).unwrap();
    std::fs::write(directory.path().join("two_layers.sheet.ron"), "invalid sidecar").unwrap();
    let mut assets = AssetManager::headless(AssetConfig {
        base_path: directory.path().to_string_lossy().into_owned(),
        ..Default::default()
    });
    let ron = r#"SceneData(name: "Aseprite", entities: [
        EntityData(name: Some("plain"), components: [Sprite(texture: "two_layers.ASE")]),
        EntityData(name: Some("explicit"), components: [
            Sprite(texture: "two_layers.ASE", tex_region: (0.25, 0.0, 0.5, 1.0)),
        ]),
        EntityData(name: Some("animated"), components: [
            Sprite(texture: "two_layers.ASE"),
            SpriteAnimation(sheet: Some("two_layers.ASE"), autoplay: Some("idle")),
        ]),
        EntityData(name: Some("stopped"), components: [
            SpriteAnimation(sheet: Some("two_layers.ASE")),
            Sprite(texture: "two_layers.ASE"),
        ]),
        EntityData(name: Some("missing_tag"), components: [
            Sprite(texture: "two_layers.ASE"),
            SpriteAnimation(sheet: Some("two_layers.ASE"), autoplay: Some("unknown")),
        ]),
    ])"#;
    let scene = SceneLoader::parse(ron).unwrap();
    let mut world = World::new();
    let loaded = SceneLoader::instantiate(&scene, &mut world, &mut assets).unwrap();
    let plain = world.get::<Sprite>(loaded.get_entity("plain").unwrap()).unwrap();
    let explicit = world.get::<Sprite>(loaded.get_entity("explicit").unwrap()).unwrap();
    let animated = loaded.get_entity("animated").unwrap();
    let animated_sprite = world.get::<Sprite>(animated).unwrap();
    assert_eq!(plain.tex_region, FIRST_CELL);
    assert_eq!(explicit.tex_region, [0.25, 0.0, 0.5, 1.0]);
    assert_eq!(animated_sprite.tex_region, FIRST_CELL);
    for name in ["stopped", "missing_tag"] {
        let entity = loaded.get_entity(name).unwrap();
        assert_eq!(world.get::<Sprite>(entity).unwrap().tex_region, FIRST_CELL);
        assert_eq!(world.get::<SpriteAnimation>(entity).unwrap().current_uv(), None);
    }
    let sheet = assets.load_sprite_sheet(MASTER).unwrap();
    assert_eq!(plain.texture_handle, sheet.texture.id);
    assert_eq!(explicit.texture_handle, sheet.texture.id);
    assert_eq!(animated_sprite.texture_handle, sheet.texture.id);
    assert_eq!(sheet.sprite().tex_region, FIRST_CELL);
    assert!(sheet.animation().has_clip("hit"));

    let saved = world_to_scene_data(&world, "Aseprite", None, &|handle| {
        assets.texture_path(handle).unwrap().to_string()
    });
    let text = serialize_to_ron(&saved).unwrap();
    let mut reloaded_assets = AssetManager::headless(AssetConfig {
        base_path: assets.base_path().to_string(),
        ..Default::default()
    });
    let mut reloaded = World::new();
    let scene = SceneLoader::parse(&text).unwrap();
    let instance = SceneLoader::instantiate(&scene, &mut reloaded, &mut reloaded_assets).unwrap();
    let plain = reloaded.get::<Sprite>(instance.get_entity("plain").unwrap()).unwrap();
    assert_eq!(plain.tex_region, FIRST_CELL);
    assert_eq!(reloaded_assets.texture_path(plain.texture_handle), Some(MASTER));
    let animated = instance.get_entity("animated").unwrap();
    let animation = reloaded.get_mut::<SpriteAnimation>(animated).unwrap();
    assert_eq!(animation.sheet.as_deref(), Some(MASTER));
    assert_eq!(animation.current_uv(), Some(FIRST_CELL));
    animation.update(0.11);
    assert_eq!(animation.current_uv(), Some(sheet.grid.uv_rect(1)));
}

#[test]
fn an_oversized_master_does_not_allocate_a_texture_and_can_be_retried_after_rescan() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(MASTER);
    std::fs::File::create(&path).unwrap()
        .set_len(engine_core::aseprite::MAX_ENCODED_BYTES as u64 + 1).unwrap();
    let mut assets = AssetManager::headless(AssetConfig {
        base_path: directory.path().to_string_lossy().into_owned(),
        ..Default::default()
    });
    let before = assets.texture_count();
    let error = assets.load_sprite_sheet(MASTER).unwrap_err().to_string();
    assert!(error.contains("encoded file") && error.contains(MASTER), "{error}");
    assert_eq!(assets.texture_count(), before);

    std::fs::write(&path, MASTER_BYTES).unwrap();
    assets.clear_sidecar_cache();
    let sheet = assets.load_sprite_sheet(MASTER).unwrap();
    assert_eq!(assets.texture_path(sheet.texture.id), Some(MASTER));
    assert_eq!(assets.texture_count(), before + 1);
    assets.clear_sidecar_cache();
    assert_eq!(assets.load_sprite_sheet(MASTER).unwrap().texture, sheet.texture);
    assert!(assets.unload_texture(sheet.texture));
    let replacement = assets.load_sprite_sheet(MASTER).unwrap();
    assert_ne!(replacement.texture, sheet.texture);
    std::fs::remove_file(&path).unwrap();
    assert!(!assets.unload_texture(sheet.texture));
    assert_eq!(assets.load_sprite_sheet(MASTER).unwrap().texture, replacement.texture);
}

#[test]
fn cached_master_errors_keep_their_original_kind_and_message() {
    let directory = tempfile::tempdir().unwrap();
    let mut assets = AssetManager::headless(AssetConfig {
        base_path: directory.path().to_string_lossy().into_owned(),
        ..Default::default()
    });
    let missing = assets.load_sprite_sheet(MASTER).unwrap_err();
    assert!(matches!(missing, AssetError::NotFound(_)));
    std::fs::write(directory.path().join(MASTER), b"truncated").unwrap();
    let cached = assets.load_sprite_sheet(MASTER).unwrap_err();
    assert!(matches!(cached, AssetError::NotFound(_)));
    assert_eq!(missing.to_string(), cached.to_string());

    assets.clear_sidecar_cache();
    let malformed = assets.load_sprite_sheet(MASTER).unwrap_err();
    assert!(matches!(malformed, AssetError::InvalidData(_)));
    assert_eq!(malformed.to_string().matches("Invalid texture data:").count(), 1);
    assert_eq!(assets.load_sprite_sheet(MASTER).unwrap_err().to_string(), malformed.to_string());
}

#[test]
fn reopening_after_a_grid_change_refreshes_the_saved_default_and_keeps_an_authored_crop() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(MASTER);
    std::fs::write(&path, MASTER_BYTES).unwrap();
    let config = AssetConfig { base_path: directory.path().to_string_lossy().into_owned(), ..Default::default() };
    let mut assets = AssetManager::headless(config.clone());
    let sheet = assets.load_sprite_sheet(MASTER).unwrap();
    let mut world = World::new();
    let first = world.create_entity();
    world.add_component(&first, ecs::sprite_components::Name::new("First")).unwrap();
    world.add_component(&first, sheet.sprite()).unwrap();
    let crop = world.create_entity();
    world.add_component(&crop, ecs::sprite_components::Name::new("Crop")).unwrap();
    world.add_component(&crop, sheet.sprite().with_tex_region(0.2, 0.0, 0.3, 0.9)).unwrap();
    let data = world_to_scene_data(&world, "Master", None, &|handle| assets.texture_path(handle).unwrap().to_string());
    let saved = serialize_to_ron(&data).unwrap();

    std::fs::write(path, include_bytes!("../fixtures/aseprite/ref_rgba_blend.aseprite")).unwrap();
    let mut reopened = AssetManager::headless(config);
    let mut world = World::new();
    let loaded = SceneLoader::instantiate(&SceneLoader::parse(&saved).unwrap(), &mut world, &mut reopened).unwrap();
    let first = world.get::<Sprite>(loaded.get_entity("First").unwrap()).unwrap();
    let crop = world.get::<Sprite>(loaded.get_entity("Crop").unwrap()).unwrap();
    assert_eq!(first.tex_region, [0.0, 0.0, 1.0, 1.0]);
    assert_eq!(crop.tex_region, [0.2, 0.0, 0.3, 0.9]);
}
