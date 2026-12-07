use ecs::{Sprite, SpriteAnimation};
use editor::AssetKind;
use engine_core::{test_support::GameHarness, GameConfig};

use super::hot_reload_tests::Session;
use super::test_support::editor_game;

const MASTER: &str = "hero.aseprite";
const THREE_FRAMES: &[u8] = include_bytes!("../../../engine_core/fixtures/aseprite/two_layers.aseprite");
const ONE_FRAME: &[u8] = include_bytes!("../../../engine_core/fixtures/aseprite/ref_rgba_blend.aseprite");

#[test]
fn changing_a_master_updates_existing_sprites_tiles_and_clips_behind_one_handle() {
    let mut session = Session::new();
    std::fs::write(session.path(MASTER), THREE_FRAMES).unwrap();
    let sheet = session.assets.load_sprite_sheet(MASTER).unwrap();
    let plain = session.world.create_entity();
    session.world.add_component(&plain, sheet.sprite()).unwrap();
    let animated = session.world.create_entity();
    session.world.add_component(&animated, sheet.sprite()).unwrap();
    let mut animation = sheet.animation();
    assert!(animation.play("hit"));
    animation.pause();
    session.world.add_component(&animated, animation).unwrap();
    let last_cell = session.world.create_entity();
    let [left, top, width, height] = sheet.grid.uv_rect(2);
    session.world.add_component(&last_cell, sheet.sprite().with_tex_region(left, top, width, height)).unwrap();
    let crop = session.world.create_entity();
    session.world.add_component(&crop, sheet.sprite().with_tex_region(0.2, 0.0, 0.2, 0.8)).unwrap();
    session.world.add_component(&crop, sheet.animation()).unwrap();
    session.editor.editor.asset_browser.entries.push(editor::AssetEntry {
        name: MASTER.to_string(),
        relative_path: MASTER.to_string(),
        kind: AssetKind::Aseprite,
        texture_handle: Some(sheet.texture.id),
        load_failed: false,
        has_sidecar: false,
        image_size: Some((16, 16)),
        first_cell: Some(sheet.grid.uv_rect(0)),
    });
    session.watch_now();
    std::fs::write(session.path(MASTER), b"partial save").unwrap();
    session.changed(MASTER);
    assert!(session.console_mentions("did not reload"));
    assert_eq!(session.assets.load_sprite_sheet(MASTER).unwrap().grid, sheet.grid);

    std::fs::write(session.path(MASTER), ONE_FRAME).unwrap();
    session.changed(MASTER);
    let updated = session.assets.load_sprite_sheet(MASTER).unwrap();
    assert_eq!(sheet.grid.cols, 3, "the game's existing sheet value is a snapshot");
    assert_eq!(updated.texture, sheet.texture);
    assert_eq!(updated.grid.cols, 1);
    for entity in [plain, animated, last_cell] {
        let sprite = session.world.get::<Sprite>(entity).unwrap();
        assert_eq!(sprite.texture_handle, sheet.texture.id);
        assert_eq!(sprite.tex_region, updated.grid.uv_rect(0));
    }
    assert_eq!(session.world.get::<Sprite>(crop).unwrap().tex_region, [0.2, 0.0, 0.2, 0.8]);
    let animation = session.world.get::<SpriteAnimation>(animated).unwrap();
    assert_eq!(animation.current_clip.as_deref(), Some("hit"));
    assert!(!animation.playing);
    assert_eq!(session.editor.editor.asset_browser.entries[0].first_cell, Some(updated.grid.uv_rect(0)));
    assert!(session.console_mentions("disappeared"));
    let saved = engine_core::scene_serializer::world_to_scene_data(&session.world, "Master", None, &|handle| {
        session.assets.texture_path(handle).unwrap().to_string()
    });
    let saved = engine_core::scene_serializer::serialize_to_ron(&saved).unwrap();
    let saved = engine_core::scene_loader::SceneLoader::parse(&saved).unwrap();
    assert!(saved.entities.iter().flat_map(|entity| &entity.components).any(|component| {
        matches!(component, engine_core::ComponentData::SpriteAnimation { autoplay: Some(name), .. } if name == "hit")
    }));

    std::fs::write(session.path(MASTER), THREE_FRAMES).unwrap();
    session.changed(MASTER);
    let animation = session.world.get::<SpriteAnimation>(animated).unwrap();
    assert_eq!(animation.current_clip.as_deref(), Some("hit"));
    assert!(!animation.playing);
    assert_eq!(session.world.get::<Sprite>(animated).unwrap().tex_region, sheet.grid.uv_rect(2));
}

#[test]
fn a_repaired_failed_master_is_still_watched() {
    let mut session = Session::new();
    assert!(session.assets.load_sprite_sheet(MASTER).is_err());
    session.watch_now();
    assert!(session.editor.expected_absent_paths(&session.assets).contains(&session.path(MASTER)));
    std::fs::write(session.path(MASTER), THREE_FRAMES).unwrap();
    session.changed(MASTER);
    assert!(session.console_mentions("reloaded"));
    assert!(session.assets.load_sprite_sheet(MASTER).is_ok());
}

#[test]
fn native_asset_browser_rescan_refreshes_a_loaded_master() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join(MASTER);
    std::fs::write(&source, THREE_FRAMES).unwrap();
    let config = GameConfig::default().with_asset_base_path(root.path().to_string_lossy());
    let mut harness = GameHarness::new(editor_game(), config);
    let (entity, handle) = harness.context(|_, ctx| {
        let sheet = ctx.assets.load_sprite_sheet(MASTER).unwrap();
        let entity = ctx.world.create_entity();
        ctx.world.add_component(&entity, sheet.sprite()).unwrap();
        (entity, sheet.texture.id)
    });
    std::fs::write(&source, ONE_FRAME).unwrap();
    harness.context(|game, ctx| {
        game.editor.asset_browser.rescan_requested = true;
        game.drain_file_changes(ctx);
        assert!(!game.editor.asset_browser.rescan_requested);
        assert!(ctx.assets.changed_texture_paths().is_empty());
    });
    let sprite = harness.world().get::<Sprite>(entity).unwrap();
    assert_eq!(sprite.texture_handle, handle);
    assert_eq!(sprite.tex_region, [0.0, 0.0, 1.0, 1.0]);
}

#[test]
fn native_watcher_catches_a_save_before_its_first_poll() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join(MASTER);
    std::fs::write(&source, THREE_FRAMES).unwrap();
    let config = GameConfig::default().with_asset_base_path(root.path().to_string_lossy());
    let mut harness = GameHarness::new(editor_game(), config);
    let entity = harness.context(|_, ctx| {
        let sheet = ctx.assets.load_sprite_sheet(MASTER).unwrap();
        let entity = ctx.world.create_entity();
        ctx.world.add_component(&entity, sheet.sprite()).unwrap();
        entity
    });
    std::fs::write(&source, ONE_FRAME).unwrap();
    for _ in 0..250 {
        harness.context(|game, ctx| game.drain_file_changes(ctx));
        if harness.world().get::<Sprite>(entity).unwrap().tex_region == [0.0, 0.0, 1.0, 1.0] {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the watcher did not report the already-changed file");
}

#[test]
fn a_png_sheet_keeps_its_old_grid_when_the_replacement_sidecar_is_invalid() {
    let mut session = Session::new();
    let path = "hero.png";
    let sidecar = "hero.sheet.ron";
    const SMALL_PNG: &[u8] = include_bytes!("../../../engine_core/fixtures/aseprite/ref_rgba_blend.png");
    const LARGE_PNG: &[u8] = include_bytes!("../../../engine_core/fixtures/aseprite/two_layers.png");
    session.write(sidecar, "SheetFile(version: 1, cell: (16, 16))");
    std::fs::write(session.path(path), SMALL_PNG).unwrap();
    let sheet = session.assets.load_sprite_sheet(path).unwrap();
    let entity = session.world.create_entity();
    session.world.add_component(&entity, sheet.sprite()).unwrap();
    session.world.add_component(&entity, sheet.animation()).unwrap();
    session.watch_now();
    session.write(sidecar, "partial save");
    std::fs::write(session.path(path), LARGE_PNG).unwrap();
    session.changed(path);
    assert_eq!(session.world.get::<SpriteAnimation>(entity).unwrap().grid, sheet.grid);
    assert!(session.assets.load_sprite_sheet(path).is_err());
    session.assets.clear_sidecar_cache();
    assert_eq!(session.world.get::<SpriteAnimation>(entity).unwrap().grid, sheet.grid);

    session.write(sidecar, "SheetFile(version: 1, cell: (16, 16))");
    assert_eq!(session.assets.changed_texture_paths(), [path]);
    session.changed(sidecar);
    assert_eq!(session.world.get::<SpriteAnimation>(entity).unwrap().grid.cols, 3);
    assert_eq!(session.world.get::<Sprite>(entity).unwrap().texture_handle, sheet.texture.id);
}
