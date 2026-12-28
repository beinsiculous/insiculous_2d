//! A `.sheet.ron` edited on disk, through the real `EditorGame`: the grid, the clips and the
//! texture reach every animation cut from its PNG together, a sprite showing another texture
//! is left alone, a sidecar that does not parse keeps the old sheet, a playing frame past the
//! new clip clamps, a playing clip the new sheet lacks is named, and Stop puts what a session
//! reloaded back on the world it restores.

use common::SheetGrid;
use ecs::sprite_components::{Sprite, SpriteAnimation};
use ecs::{EntityId, World};
use editor::console::Severity;
use engine_core::AssetManager;

use super::hot_reload_tests::Session;
use super::play_session::PausedEdits;
use super::test_support::press_play;

pub(super) const PNG: &str = "sprites/paddle.png";
pub(super) const SIDECAR: &str = "sprites/paddle.sheet.ron";

/// A sidecar over the 16 × 16 test PNG: square cells of `cell` pixels, sampled with
/// `filter`, and one clip, `walk`.
pub(super) fn sidecar(cell: u32, filter: &str, walk_frames: &str) -> String {
    format!("SheetFile(version: 1, cell: ({cell}, {cell}), filter: {filter}, clips: [(\"walk\", (frames: [{walk_frames}], fps: 6.0))])")
}

/// A project holding the playground's 16 × 16 paddle as a sheet cut by `sidecar_text`.
pub(super) fn sheet_session(sidecar_text: &str) -> Session {
    let session = Session::new();
    let source = concat!(env!("CARGO_MANIFEST_DIR"), "/../playground/assets/projects/pong/assets/sprites/paddle_16px.png");
    std::fs::create_dir_all(session.path("sprites")).expect("the sprites folder");
    std::fs::copy(source, session.path(PNG)).expect("a copy of the test PNG");
    session.write(SIDECAR, sidecar_text);
    session
}

/// An entity built from the sheet as a game builds one, playing `walk`.
pub(super) fn animated(session: &mut Session) -> EntityId {
    let sheet = session.assets.load_sprite_sheet(PNG).expect("the sheet loads");
    let entity = session.world.create_entity();
    let mut animation = sheet.animation();
    assert!(animation.play("walk"), "the sheet has a walk clip");
    session.world.add_component(&entity, sheet.sprite()).ok();
    session.world.add_component(&entity, animation).ok();
    entity
}

pub(super) fn animation(world: &World, entity: EntityId) -> &SpriteAnimation {
    world.get::<SpriteAnimation>(entity).expect("the animation")
}

pub(super) fn texture(world: &World, entity: EntityId) -> u32 {
    world.get::<Sprite>(entity).expect("the sprite").texture_handle
}

#[test]
fn a_cell_size_change_while_editing_recuts_every_animation_and_dirties_nothing() {
    let mut session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
    let first = animated(&mut session);
    let second = animated(&mut session);
    assert_eq!(animation(&session.world, first).grid, SheetGrid::new(2, 2));
    session.watch_now();

    session.write(SIDECAR, &sidecar(4, "Nearest", "0, 1, 2, 3, 4"));
    session.changed(SIDECAR);

    for entity in [first, second] {
        let animation = animation(&session.world, entity);
        assert_eq!(animation.grid, SheetGrid::new(4, 4), "a new cell size is a new grid");
        assert_eq!(animation.clips[0].1.frame_indices, vec![0, 1, 2, 3, 4], "with the new clips");
    }
    assert!(!session.editor.command_history.is_dirty(), "the sidecar's own truth, not an edit");
    assert!(session.console_mentions("sprites/paddle.sheet.ron changed on disk (reload sheet)"), "{:?}", session.console());
}

#[test]
fn a_cell_size_change_in_play_survives_stop() {
    let mut session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
    let entity = animated(&mut session);
    session.watch_now();
    press_play(&mut session.editor, &mut session.world);

    session.write(SIDECAR, &sidecar(4, "Nearest", "0, 1, 2"));
    session.changed(SIDECAR);
    assert_eq!(animation(&session.world, entity).grid, SheetGrid::new(4, 4));

    session.editor.stop_play_session(&mut session.world, PausedEdits::Discard);
    assert_eq!(animation(&session.world, entity).grid, SheetGrid::new(4, 4), "the snapshot never brings the old cut back");
    assert_eq!(animation(&session.world, entity).clips[0].1.frame_indices, vec![0, 1, 2]);
    assert!(!session.editor.command_history.is_dirty());
}

#[test]
fn reopening_a_scene_revalidates_a_loaded_png_sheet_and_reports_the_update() {
    let mut session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
    let entity = animated(&mut session);
    session.assets.observe_sheet_refreshes();
    let scene = engine_core::scene_serializer::world_to_scene_data(&session.world, "Sheet", None, &|handle| {
        session.assets.texture_path(handle).unwrap().to_string()
    });

    session.write(SIDECAR, &sidecar(4, "Nearest", "0, 1, 2"));
    let mut reopened = World::new();
    engine_core::scene_loader::SceneLoader::instantiate(&scene, &mut reopened, &mut session.assets).unwrap();
    let sheet = session.assets.load_sprite_sheet(PNG).unwrap();
    assert_eq!(sheet.grid, SheetGrid::new(4, 4));
    let reopened_entity = reopened.entities().into_iter().next().unwrap();
    assert_eq!(animation(&reopened, reopened_entity).grid, sheet.grid);
    let updates = session.assets.take_sheet_refreshes();
    assert_eq!(updates.len(), 1);
    for (path, update) in updates {
        session.editor.apply_texture_reload(&mut session.world, &path, update);
    }
    assert_eq!(animation(&session.world, entity).grid, sheet.grid);
    assert_eq!(animation(&session.world, entity).clips[0].1.frame_indices, [0, 1, 2]);
}

#[test]
fn a_scene_that_fails_preflight_keeps_the_live_sheet_at_its_loaded_revision() {
    let mut session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
    let entity = animated(&mut session);
    session.assets.observe_sheet_refreshes();
    session.write(SIDECAR, &sidecar(4, "Nearest", "0, 1, 2"));
    session.write("broken.scene.ron", r#"SceneData(name: "Broken", entities: [
        (components: [Sprite(texture: "sprites/paddle.png")]),
        (components: [Sprite(texture: "missing.png")]),
    ])"#);
    let broken = session.path("broken.scene.ron");

    let error = session.editor.load_scene(&mut session.world, &mut session.assets, &broken).unwrap_err();

    assert!(error.to_string().contains("missing.png"), "{error}");
    assert_eq!(animation(&session.world, entity).grid, SheetGrid::new(2, 2));
    assert!(session.assets.take_sheet_refreshes().is_empty());
    assert!(session.assets.changed_texture_paths().contains(&PNG.to_string()));
}

#[test]
fn reopening_with_a_first_sidecar_replaces_the_pixels_behind_the_existing_handle() {
    let mut session = sheet_session("");
    std::fs::remove_file(session.path(SIDECAR)).unwrap();
    let original = session.assets.load_texture_filtered(PNG, renderer::TextureFilter::Nearest).unwrap();
    session.assets.observe_sheet_refreshes();
    let replacement = include_bytes!("../../../engine_core/fixtures/aseprite/two_layers.png");
    std::fs::write(session.path(PNG), replacement).unwrap();
    session.write(SIDECAR, &sidecar(16, "Nearest", "0, 1"));
    session.write("new.scene.ron", r#"SceneData(name: "New sheet", entities: [
        (components: [
            Sprite(texture: "sprites/paddle.png"),
            SpriteAnimation(sheet: Some("sprites/paddle.png")),
        ]),
    ])"#);
    let scene = session.path("new.scene.ron");
    session.editor.load_scene(&mut session.world, &mut session.assets, &scene).unwrap();

    let entity = session.world.entities().into_iter().next().unwrap();
    assert_eq!(texture(&session.world, entity), original.id);
    assert_eq!(animation(&session.world, entity).grid, SheetGrid::new(3, 1));
    assert!(session.assets.changed_texture_paths().is_empty());
    let updates = session.assets.take_sheet_refreshes();
    assert_eq!(updates.len(), 1);
    let (path, update) = &updates[0];
    assert_eq!(path, PNG);
    assert_eq!(update.handles, [original]);
    assert_eq!((update.width, update.height), (48, 16));
}

#[test]
fn opening_a_png_sheet_adopts_the_texture_warmed_by_preflight() {
    let mut session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
    session.assets.observe_sheet_refreshes();
    session.write("new.scene.ron", r#"SceneData(name: "New sheet", entities: [
        (components: [
            Sprite(texture: "sprites/paddle.png"),
            SpriteAnimation(sheet: Some("sprites/paddle.png")),
        ]),
    ])"#);
    let scene = session.path("new.scene.ron");

    session.editor.load_scene(&mut session.world, &mut session.assets, &scene).unwrap();

    let entity = session.world.entities().into_iter().next().unwrap();
    assert_eq!(animation(&session.world, entity).grid, SheetGrid::new(2, 2));
    assert!(session.assets.texture_is_sheet(PNG));
    assert!(session.assets.take_sheet_refreshes().is_empty());
}

#[test]
fn first_sidecar_is_read_again_if_it_changes_after_preflight() {
    use engine_core::TextureResolver;

    let mut session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
    session.assets.set_scene_preflight(true);
    let handle = session.assets.resolve_texture(PNG).unwrap();
    assert_eq!(session.assets.sheet_for(PNG).unwrap().grid, SheetGrid::new(2, 2));
    session.assets.set_scene_preflight(false);
    session.write(SIDECAR, &sidecar(4, "Nearest", "0, 1, 2"));

    session.assets.clear_sidecar_cache();
    assert_eq!(session.assets.resolve_texture(PNG).unwrap(), handle);
    assert_eq!(session.assets.sheet_for(PNG).unwrap().grid, SheetGrid::new(4, 4));
}

#[test]
fn stop_keep_replays_autoplay_against_the_latest_sheet() {
    for remove_dash in [false, true] {
        let mut session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
        let entity = animated(&mut session);
        session.watch_now();
        press_play(&mut session.editor, &mut session.world);

        session.write(SIDECAR, &sidecar(4, "Nearest", "0, 1, 2"));
        session.changed(SIDECAR);
        session.write(
            SIDECAR,
            r#"SheetFile(version: 1, cell: (4, 4), filter: Nearest, clips: [("walk", (frames: [0, 1], fps: 6.0)), ("dash", (frames: [4, 5], fps: 12.0))])"#,
        );
        session.changed(SIDECAR);
        session.editor.pause_for_dialog();
        session.editor.editor.selection.select(entity);
        crate::panel_renderer::select_next_autoplay(
            &mut session.editor.editor,
            &mut session.world,
            &mut session.editor.command_history,
        );
        assert_eq!(animation(&session.world, entity).autoplay_clip(), Some("dash"));

        if remove_dash {
            session.write(SIDECAR, &sidecar(4, "Nearest", "0, 1"));
            session.changed(SIDECAR);
        }
        let outcome = session.editor.stop_with_paused_edits(&mut session.world, PausedEdits::Keep);
        assert_eq!(animation(&session.world, entity).grid, SheetGrid::new(4, 4));
        if remove_dash {
            assert_eq!((outcome.kept, outcome.dropped), (0, 1));
            assert_eq!(animation(&session.world, entity).autoplay_clip(), Some("walk"));
        } else {
            assert_eq!((outcome.kept, outcome.dropped), (1, 0));
            assert_eq!(animation(&session.world, entity).autoplay_clip(), Some("dash"));
            assert!(session.editor.command_history.undo(&mut session.world));
            assert_eq!(animation(&session.world, entity).autoplay_clip(), Some("walk"));
            assert!(session.editor.command_history.redo(&mut session.world));
            assert_eq!(animation(&session.world, entity).autoplay_clip(), Some("dash"));
        }
    }
}

#[test]
fn a_new_filter_moves_the_sheets_sprites_to_the_new_texture_and_leaves_another_texture_alone_at_reload_and_at_stop() {
    let mut session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
    let on_the_sheet = animated(&mut session);
    let on_another = animated(&mut session);
    let static_sprite = session.world.create_entity();
    let sheet = session.assets.load_sprite_sheet(PNG).unwrap();
    session.world.add_component(&static_sprite, sheet.sprite()).unwrap();
    session.world.get_mut::<Sprite>(on_another).expect("the sprite").texture_handle = 0;
    let old_handle = texture(&session.world, on_the_sheet);
    session.watch_now();
    press_play(&mut session.editor, &mut session.world);

    session.write(SIDECAR, &sidecar(8, "Linear", "0, 1"));
    session.changed(SIDECAR);
    let new_handle = texture(&session.world, on_the_sheet);
    assert_ne!(new_handle, old_handle, "a new filter is a new handle");
    assert_eq!(texture(&session.world, static_sprite), new_handle);
    assert_eq!(texture(&session.world, on_another), 0, "a sprite showing another texture keeps it");

    session.editor.stop_play_session(&mut session.world, PausedEdits::Discard);
    assert_eq!(texture(&session.world, on_the_sheet), new_handle, "Stop puts the new texture back");
    assert_eq!(texture(&session.world, static_sprite), new_handle);
    assert_eq!(texture(&session.world, on_another), 0, "and leaves the other alone");
}

#[test]
fn a_sidecar_that_does_not_parse_keeps_the_old_sheet_and_says_why() {
    let mut session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
    let entity = animated(&mut session);
    let handle = texture(&session.world, entity);
    session.watch_now();

    session.write(SIDECAR, "SheetFile(version: 1, cell: (");
    session.changed(SIDECAR);

    assert_eq!(animation(&session.world, entity).grid, SheetGrid::new(2, 2));
    assert_eq!(texture(&session.world, entity), handle);
    let (severity, line) = session.console().last().cloned().expect("the report");
    assert_eq!(severity, Severity::Error);
    assert!(line.contains("the sheet did not reload, the old one is kept"), "{line}");
}

#[test]
fn the_first_sidecar_applies_its_filter_to_an_animation_using_a_loaded_png() {
    let mut session = sheet_session("");
    std::fs::remove_file(session.path(SIDECAR)).unwrap();
    let original = session.assets.load_texture_filtered(PNG, renderer::TextureFilter::Linear).unwrap();
    let entity = session.world.create_entity();
    session.world.add_component(&entity, Sprite::new(original.id)).unwrap();
    let mut animation = SpriteAnimation::new(SheetGrid::new(1, 1));
    animation.sheet = Some(PNG.into());
    session.world.add_component(&entity, animation).unwrap();
    session.watch_now();

    session.write(SIDECAR, &sidecar(8, "Nearest", "0, 1"));
    session.changed(SIDECAR);

    let sheet = session.assets.load_sprite_sheet(PNG).unwrap();
    assert_ne!(sheet.texture, original);
    assert_eq!(texture(&session.world, entity), sheet.texture.id);
    assert_eq!(session.world.get::<SpriteAnimation>(entity).unwrap().grid, SheetGrid::new(2, 2));
}

#[test]
fn a_playing_frame_past_the_new_clips_end_clamps_to_its_last_frame_and_warns() {
    let mut session = sheet_session(&sidecar(4, "Nearest", "0, 1, 2, 3, 4, 5"));
    let entity = animated(&mut session);
    session.world.get_mut::<SpriteAnimation>(entity).expect("the animation").current_frame = 5;
    session.watch_now();

    session.write(SIDECAR, &sidecar(8, "Nearest", "0, 1"));
    session.changed(SIDECAR);

    assert_eq!(animation(&session.world, entity).current_frame, 1);
    assert!(session.console_mentions("its frame 5 clamped to 1"), "{:?}", session.console());
}

#[test]
fn a_playing_clip_the_reloaded_sheet_no_longer_has_is_named_and_stays_selected() {
    let mut session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
    let entity = animated(&mut session);
    session.watch_now();

    session.write(SIDECAR, "SheetFile(version: 1, cell: (8, 8), filter: Nearest, clips: [(\"run\", (frames: [2, 3], fps: 6.0))])");
    session.changed(SIDECAR);

    assert_eq!(animation(&session.world, entity).current_clip.as_deref(), Some("walk"));
    assert!(session.console_mentions("clip 'walk' is no longer in the sheet"), "{:?}", session.console());

    let saved = engine_core::test_support::save_to_ron(&session.world);
    let parsed = engine_core::scene_loader::SceneLoader::parse(&saved).expect("saved scene parses");
    let autoplay = parsed.entities.iter().flat_map(|entity| &entity.components)
        .find_map(|component| match component {
            engine_core::scene_data::ComponentData::SpriteAnimation { autoplay, .. } => Some(autoplay),
            _ => None,
        })
        .expect("scene animation");
    assert_eq!(*autoplay, None);
    let (reloaded, _) = engine_core::test_support::load_ron(&saved);
    let saved_animation = reloaded.entities().into_iter()
        .find_map(|entity| reloaded.get::<SpriteAnimation>(entity))
        .expect("saved animation");
    assert_eq!(saved_animation.current_clip, None);
}

/// The browser's entry for the sheet, its picture loaded as a frame loads it.
fn browsed(session: &mut Session) -> editor::AssetEntry {
    let browser = &mut session.editor.editor.asset_browser;
    browser.apply_scan(editor::scan_assets(session.project.path(), &[]));
    crate::panel_renderer::asset_browser::load_pending_thumbnails(&mut browser.entries, &mut session.assets);
    browser.entries.iter().find(|entry| entry.relative_path == PNG).expect("the sheet is listed").clone()
}

/// The sheet dropped from the browser onto empty scene space.
fn dropped(session: &mut Session) -> EntityId {
    let texture = browsed(session).sprite_texture().expect("the picture loaded");
    crate::entity_ops::create_sprite_entity_with_texture(
        &mut session.world, &mut session.editor.editor.selection, glam::Vec2::ZERO, texture, "paddle", &mut 0,
        &mut session.editor.command_history,
    )
}

fn region(world: &World, entity: EntityId) -> [f32; 4] {
    world.get::<Sprite>(entity).expect("the sprite").tex_region
}

const WHOLE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

#[test]
fn a_dropped_png_sheet_shows_its_first_cell_through_undo_a_recut_and_a_reopened_scene() {
    let mut session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
    let entity = dropped(&mut session);
    assert_eq!(region(&session.world, entity), SheetGrid::new(2, 2).uv_rect(0), "one frame, not all of them");
    assert_eq!(browsed(&mut session).image_size, Some((8, 8)), "the tile is one frame's shape");
    assert!(session.editor.command_history.undo(&mut session.world));
    assert!(session.editor.command_history.redo(&mut session.world));
    let entity = session.world.entities()[0];
    session.watch_now();

    session.write(SIDECAR, &sidecar(4, "Linear", "0, 1"));
    session.changed(SIDECAR);
    let first_cell = SheetGrid::new(4, 4).uv_rect(0);
    assert_eq!(region(&session.world, entity), first_cell, "a recut reaches it");
    let entry = browsed(&mut session);
    assert_eq!((entry.first_cell, entry.image_size), (Some(first_cell), Some((4, 4))));
    assert_eq!(entry.texture_handle, Some(texture(&session.world, entity)), "the tile follows a new filter too");

    let scene = engine_core::scene_serializer::world_to_scene_data(&session.world, "Sheet", None, &|handle| {
        session.assets.texture_path(handle).unwrap().to_string()
    });
    session.write(SIDECAR, &sidecar(2, "Linear", "0, 1"));
    let first_cell = SheetGrid::new(8, 8).uv_rect(0);
    let text = engine_core::scene_serializer::serialize_to_ron(&scene).unwrap();
    let scene = engine_core::scene_loader::SceneLoader::parse(&text).unwrap();
    let mut reopened = World::new();
    engine_core::scene_loader::SceneLoader::instantiate(&scene, &mut reopened, &mut session.assets).unwrap();
    let sprite = reopened.get::<Sprite>(reopened.entities()[0]).unwrap();
    assert_eq!((sprite.tex_region, sprite.master_first_cell), (first_cell, Some(first_cell)), "cut as the sheet is now, not as it was saved");
}

#[test]
fn a_plain_picture_in_a_sheets_place_shows_whole_and_a_crop_of_a_png_is_kept() {
    let mut session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
    let entity = dropped(&mut session);
    let plain = editor::SpriteTexture { handle: 99, first_cell: None, is_master: false };
    let mut sprite = session.world.get::<Sprite>(entity).unwrap().clone();
    let sheet = browsed(&mut session).sprite_texture().unwrap();
    let uncut = editor::SpriteTexture { handle: sheet.handle, first_cell: None, is_master: false };
    for assigned in [plain, sheet, uncut, editor::SpriteTexture { handle: 98, ..sheet }] {
        let mut cropped = sprite.clone().with_tex_region(0.5, 0.5, 0.5, 0.5);
        assigned.assign_to(&mut cropped, Some(PNG));
        assert_eq!((cropped.texture_handle, cropped.tex_region), (assigned.handle, [0.5, 0.5, 0.5, 0.5]));
    }

    let mut without_sidecar = sprite.clone();
    uncut.assign_to(&mut without_sidecar, Some(PNG));
    assert_eq!(without_sidecar.tex_region, WHOLE, "the same picture, once its sheet file is gone");
    plain.assign_to(&mut sprite, Some(PNG));
    assert_eq!((sprite.tex_region, sprite.master_first_cell), (WHOLE, None));
}

#[test]
fn a_sheet_that_does_not_parse_shows_whole_until_it_is_repaired_and_one_that_arrives_late_is_cut() {
    let mut session = sheet_session("not a sheet");
    let broken = browsed(&mut session);
    assert_eq!((broken.first_cell, broken.image_size, broken.load_failed), (None, Some((16, 16)), false));
    session.watch_now();
    session.changed(PNG);
    assert!(session.console_mentions("sprites/paddle.png reloaded"), "a broken sheet never holds the picture back: {:?}", session.console());
    session.write(SIDECAR, &sidecar(8, "Nearest", "0, 1"));
    assert_eq!(browsed(&mut session).first_cell, Some(SheetGrid::new(2, 2).uv_rect(0)), "a rescan sees it repaired");

    let mut session = sheet_session("");
    std::fs::remove_file(session.path(SIDECAR)).unwrap();
    assert_eq!(browsed(&mut session).first_cell, None, "a plain picture drops whole");
    session.write(SIDECAR, &sidecar(8, "Nearest", "0, 1"));
    assert_eq!(browsed(&mut session).first_cell, Some(SheetGrid::new(2, 2).uv_rect(0)), "a new sheet file is read");
}

#[test]
fn a_scene_opened_while_its_sheet_is_broken_follows_the_sheet_again_once_it_is_repaired() {
    let mut session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
    dropped(&mut session);
    let reopened = |session: &Session, scene: &engine_core::scene_data::SceneData| {
        let config = engine_core::AssetConfig { base_path: session.project.path().to_string_lossy().into_owned(), ..Default::default() };
        let mut world = World::new();
        engine_core::scene_loader::SceneLoader::instantiate(scene, &mut world, &mut AssetManager::headless(config)).unwrap();
        world
    };
    let scene = engine_core::scene_serializer::world_to_scene_data(&session.world, "Sheet", None, &|handle| {
        session.assets.texture_path(handle).unwrap().to_string()
    });

    session.write(SIDECAR, "not a sheet");
    let world = reopened(&session, &scene);
    assert_eq!(region(&world, world.entities()[0]), SheetGrid::new(2, 2).uv_rect(0), "the cut it was saved with");
    let sprite = world.get::<Sprite>(world.entities()[0]).unwrap();
    assert_eq!(sprite.master_first_cell, Some(sprite.tex_region), "and a save now still says it is the default");

    session.write(SIDECAR, &sidecar(4, "Nearest", "0, 1"));
    let world = reopened(&session, &scene);
    assert_eq!(region(&world, world.entities()[0]), SheetGrid::new(4, 4).uv_rect(0));
}

#[test]
fn a_tile_has_the_shape_of_one_cell_even_when_the_picture_has_pixels_to_spare() {
    let mut session = sheet_session(&sidecar(6, "Nearest", "0, 1"));
    assert_eq!(browsed(&mut session).image_size, Some((6, 6)), "two cells of six across sixteen pixels");
}
