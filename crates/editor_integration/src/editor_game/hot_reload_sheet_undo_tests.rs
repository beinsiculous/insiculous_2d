//! Undo, redo, copy/paste, and Stop-Keep/Discard tests across `.sheet.ron` reloads.

use common::SheetGrid;
use ecs::sprite_components::{Sprite, SpriteAnimation};
use ecs::EntityId;
use editor::commands::{
    ComponentKind, DeleteEntityCommand, RemoveComponentCommand, SetComponentValueCommand,
    SetSpriteCommand,
};
use editor::stored_component::StoredComponent;
use glam::Vec4;

use super::hot_reload_sheet_tests::{
    animated, animation, sheet_session, sidecar, texture, PNG, SIDECAR,
};
use super::hot_reload_tests::Session;
use super::play_session::PausedEdits;
use super::test_support::press_play;

fn edit_sprite_color(session: &mut Session, entity: EntityId, color: Vec4) {
    let old_sprite = session.world.get::<Sprite>(entity).expect("sprite").clone();
    let mut new_sprite = old_sprite.clone();
    new_sprite.color = color;
    session.editor.command_history.execute(
        Box::new(SetSpriteCommand::new(entity, old_sprite, new_sprite, "color")),
        &mut session.world,
    );
}

#[test]
fn undo_and_redo_of_a_sprite_color_edit_across_a_filter_and_grid_reload_keep_the_new_sheet() {
    let mut session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
    let entity = animated(&mut session);
    let old_handle = texture(&session.world, entity);
    let red = Vec4::new(1.0, 0.2, 0.2, 1.0);
    let white = Vec4::ONE;
    edit_sprite_color(&mut session, entity, red);
    session.watch_now();

    session.write(SIDECAR, &sidecar(4, "Linear", "0, 1, 2, 3"));
    session.changed(SIDECAR);

    let new_handle = texture(&session.world, entity);
    assert_ne!(new_handle, old_handle, "a new filter allocates a new handle");
    let expected_region = SheetGrid::new(4, 4).uv_rect(0);

    assert!(session.editor.command_history.undo(&mut session.world));
    let sprite_after_undo = session.world.get::<Sprite>(entity).expect("sprite");
    assert_eq!(sprite_after_undo.color, white);
    assert_eq!(sprite_after_undo.texture_handle, new_handle);
    assert_eq!(sprite_after_undo.tex_region, expected_region);
    assert_eq!(animation(&session.world, entity).grid, SheetGrid::new(4, 4));
    assert_eq!(animation(&session.world, entity).clips[0].1.frame_indices, [0, 1, 2, 3]);

    assert!(session.editor.command_history.redo(&mut session.world));
    let sprite_after_redo = session.world.get::<Sprite>(entity).expect("sprite");
    assert_eq!(sprite_after_redo.color, red);
    assert_eq!(sprite_after_redo.texture_handle, new_handle);
    assert_eq!(sprite_after_redo.tex_region, expected_region);
}

#[test]
fn redo_after_an_undo_and_sheet_reload_keeps_the_new_texture_handle() {
    let mut session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
    let entity = animated(&mut session);
    let old_handle = texture(&session.world, entity);
    let blue = Vec4::new(0.2, 0.4, 1.0, 1.0);
    edit_sprite_color(&mut session, entity, blue);
    assert!(session.editor.command_history.undo(&mut session.world));
    session.watch_now();

    session.write(SIDECAR, &sidecar(4, "Linear", "0, 1, 2"));
    session.changed(SIDECAR);
    let new_handle = texture(&session.world, entity);
    assert_ne!(new_handle, old_handle);

    assert!(session.editor.command_history.redo(&mut session.world));
    let sprite = session.world.get::<Sprite>(entity).expect("sprite");
    assert_eq!(sprite.color, blue);
    assert_eq!(sprite.texture_handle, new_handle);
    assert_eq!(sprite.tex_region, SheetGrid::new(4, 4).uv_rect(0));
}

#[test]
fn undo_of_an_api_animation_edit_and_deleted_entity_across_a_sheet_reload_keeps_the_new_sheet() {
    let mut session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
    let entity = animated(&mut session);
    let old_handle = texture(&session.world, entity);
    let old_anim = animation(&session.world, entity).clone();
    let mut paused_anim = old_anim.clone();
    paused_anim.playing = false;
    session.editor.command_history.execute(
        Box::new(SetComponentValueCommand::new(
            entity,
            StoredComponent::SpriteAnimation(old_anim),
            StoredComponent::SpriteAnimation(paused_anim),
        )),
        &mut session.world,
    );
    session.editor.command_history.execute(
        Box::new(DeleteEntityCommand::new(entity)),
        &mut session.world,
    );
    session.watch_now();

    session.write(SIDECAR, &sidecar(4, "Linear", "0, 1, 2, 3"));
    session.changed(SIDECAR);
    let expected_handle = session.assets.load_sprite_sheet(PNG).expect("sheet").texture.id;
    assert_ne!(expected_handle, old_handle);

    assert!(session.editor.command_history.undo(&mut session.world));
    assert_eq!(texture(&session.world, entity), expected_handle);
    assert_eq!(animation(&session.world, entity).grid, SheetGrid::new(4, 4));
    assert_eq!(animation(&session.world, entity).clips[0].1.frame_indices, [0, 1, 2, 3]);

    assert!(session.editor.command_history.undo(&mut session.world));
    assert!(animation(&session.world, entity).playing);
    assert_eq!(animation(&session.world, entity).grid, SheetGrid::new(4, 4));
    assert_eq!(animation(&session.world, entity).clips[0].1.frame_indices, [0, 1, 2, 3]);
}

#[test]
fn undo_after_stop_keep_or_discard_with_a_play_time_filter_reload_keeps_the_new_texture_handle() {
    let mut session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
    let entity = animated(&mut session);
    let old_handle = texture(&session.world, entity);
    let green = Vec4::new(0.2, 0.9, 0.3, 1.0);
    session.watch_now();

    press_play(&mut session.editor, &mut session.world);
    session.write(SIDECAR, &sidecar(4, "Linear", "0, 1, 2"));
    session.changed(SIDECAR);
    let new_handle = texture(&session.world, entity);
    assert_ne!(new_handle, old_handle);

    session.editor.pause_for_dialog();
    edit_sprite_color(&mut session, entity, green);
    let outcome = session.editor.stop_with_paused_edits(&mut session.world, PausedEdits::Keep);
    assert_eq!((outcome.kept, outcome.dropped), (1, 0));
    assert_eq!(texture(&session.world, entity), new_handle);

    assert!(session.editor.command_history.undo(&mut session.world));
    assert_eq!(session.world.get::<Sprite>(entity).expect("sprite").color, Vec4::ONE);
    assert_eq!(texture(&session.world, entity), new_handle);
    assert!(session.editor.command_history.redo(&mut session.world));
    assert_eq!(session.world.get::<Sprite>(entity).expect("sprite").color, green);
    assert_eq!(texture(&session.world, entity), new_handle);

    let mut discard_session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
    let discard_entity = animated(&mut discard_session);
    let discard_old_handle = texture(&discard_session.world, discard_entity);
    edit_sprite_color(&mut discard_session, discard_entity, green);
    discard_session.watch_now();

    press_play(&mut discard_session.editor, &mut discard_session.world);
    discard_session.write(SIDECAR, &sidecar(4, "Linear", "0, 1, 2"));
    discard_session.changed(SIDECAR);
    let discard_new_handle = texture(&discard_session.world, discard_entity);
    assert_ne!(discard_new_handle, discard_old_handle);

    discard_session.editor.stop_play_session(&mut discard_session.world, PausedEdits::Discard);
    assert_eq!(texture(&discard_session.world, discard_entity), discard_new_handle);
    assert!(discard_session.editor.command_history.undo(&mut discard_session.world));
    assert_eq!(texture(&discard_session.world, discard_entity), discard_new_handle);
    assert_eq!(discard_session.world.get::<Sprite>(discard_entity).expect("sprite").color, Vec4::ONE);
}

#[test]
fn undo_of_a_static_sprite_color_edit_after_autoplay_and_reload_restores_its_static_cell() {
    let mut session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
    let entity = animated(&mut session);
    let initial_grid = SheetGrid::new(2, 2);
    session.world.get_mut::<SpriteAnimation>(entity).expect("animation").stop();
    session.world.get_mut::<Sprite>(entity).expect("sprite").tex_region = initial_grid.uv_rect(1);
    edit_sprite_color(&mut session, entity, Vec4::new(1.0, 0.2, 0.2, 1.0));

    session.editor.editor.selection.select(entity);
    crate::panel_renderer::select_next_autoplay(
        &mut session.editor.editor,
        &mut session.world,
        &mut session.editor.command_history,
    );
    assert_eq!(animation(&session.world, entity).autoplay_clip(), Some("walk"));
    session.world.get_mut::<Sprite>(entity).expect("sprite").tex_region = initial_grid.uv_rect(0);
    session.watch_now();

    session.write(SIDECAR, &sidecar(4, "Linear", "0, 1, 2"));
    session.changed(SIDECAR);
    let new_handle = texture(&session.world, entity);

    assert!(session.editor.command_history.undo(&mut session.world));
    assert_eq!(animation(&session.world, entity).current_clip, None);
    assert!(session.editor.command_history.undo(&mut session.world));

    let restored = session.world.get::<Sprite>(entity).expect("sprite");
    assert_eq!(restored.color, Vec4::ONE);
    assert_eq!(restored.texture_handle, new_handle);
    assert_eq!(restored.tex_region, SheetGrid::new(4, 4).uv_rect(1));
}

#[test]
fn pasting_a_copied_entity_after_a_sheet_reload_uses_the_reloaded_sheet() {
    let mut session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
    let entity = animated(&mut session);
    let old_handle = texture(&session.world, entity);
    session.editor.editor.selection.select(entity);
    session.editor.copy_selection(&mut session.world);
    session.watch_now();

    session.write(SIDECAR, &sidecar(4, "Linear", "0, 1, 2, 3"));
    session.changed(SIDECAR);
    let new_handle = texture(&session.world, entity);
    assert_ne!(new_handle, old_handle);

    session.editor.paste_clipboard(&mut session.world);
    let pasted = session.editor.editor.selection.primary().expect("pasted entity");
    assert_ne!(pasted, entity);
    assert_eq!(texture(&session.world, pasted), new_handle);
    assert_eq!(animation(&session.world, pasted).grid, SheetGrid::new(4, 4));
    assert_eq!(animation(&session.world, pasted).clips[0].1.frame_indices, [0, 1, 2, 3]);
    assert_eq!(
        session.world.get::<Sprite>(pasted).expect("sprite").tex_region,
        SheetGrid::new(4, 4).uv_rect(0)
    );
}

#[test]
fn undo_of_removing_an_animation_after_a_reload_drops_its_clip_resets_sprite_to_first_cell() {
    let mut session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
    let entity = animated(&mut session);
    session.world.get_mut::<Sprite>(entity).expect("sprite").tex_region =
        SheetGrid::new(2, 2).uv_rect(1);
    session.editor.command_history.execute(
        Box::new(RemoveComponentCommand::new(entity, ComponentKind::SpriteAnimation)),
        &mut session.world,
    );
    session.watch_now();

    session.write(
        SIDECAR,
        "SheetFile(version: 1, cell: (4, 4), filter: Nearest, clips: [(\"run\", (frames: [2, 3], fps: 6.0))])",
    );
    session.changed(SIDECAR);
    assert_eq!(
        session.world.get::<Sprite>(entity).expect("sprite").tex_region,
        SheetGrid::new(4, 4).uv_rect(1)
    );

    assert!(session.editor.command_history.undo(&mut session.world));
    assert_eq!(animation(&session.world, entity).grid, SheetGrid::new(4, 4));
    assert_eq!(
        session.world.get::<Sprite>(entity).expect("sprite").tex_region,
        SheetGrid::new(4, 4).uv_rect(0)
    );
}

#[test]
fn undo_of_an_aseprite_color_edit_across_a_grid_reload_updates_master_first_cell() {
    let mut session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
    let entity = animated(&mut session);
    let initial_grid = SheetGrid::new(2, 2);
    {
        let sprite = session.world.get_mut::<Sprite>(entity).expect("sprite");
        sprite.master_first_cell = Some(initial_grid.uv_rect(0));
        sprite.tex_region = initial_grid.uv_rect(1);
    }
    session.world.get_mut::<SpriteAnimation>(entity).expect("animation").current_frame = 1;
    edit_sprite_color(&mut session, entity, Vec4::new(0.8, 0.3, 0.3, 1.0));
    session.watch_now();

    session.write(SIDECAR, &sidecar(4, "Nearest", "0, 1, 2"));
    session.changed(SIDECAR);

    assert!(session.editor.command_history.undo(&mut session.world));
    let sprite = session.world.get::<Sprite>(entity).expect("sprite");
    let new_grid = SheetGrid::new(4, 4);
    assert_eq!(sprite.color, Vec4::ONE);
    assert_eq!(sprite.master_first_cell, Some(new_grid.uv_rect(0)));
    assert_eq!(sprite.tex_region, new_grid.uv_rect(1));
}

#[test]
fn stop_keep_after_a_play_time_filter_change_syncs_the_chosen_clips_uv_immediately() {
    let mut session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
    let entity = animated(&mut session);
    let old_handle = texture(&session.world, entity);
    session.watch_now();

    press_play(&mut session.editor, &mut session.world);
    session.write(
        SIDECAR,
        "SheetFile(version: 1, cell: (4, 4), filter: Linear, clips: [(\"walk\", (frames: [0, 1], fps: 6.0)), (\"dash\", (frames: [4, 5], fps: 12.0))])",
    );
    session.changed(SIDECAR);
    let new_handle = texture(&session.world, entity);
    assert_ne!(new_handle, old_handle);

    session.editor.pause_for_dialog();
    session.editor.editor.selection.select(entity);
    crate::panel_renderer::select_next_autoplay(
        &mut session.editor.editor,
        &mut session.world,
        &mut session.editor.command_history,
    );
    assert_eq!(animation(&session.world, entity).autoplay_clip(), Some("dash"));

    let outcome = session.editor.stop_with_paused_edits(&mut session.world, PausedEdits::Keep);
    assert_eq!((outcome.kept, outcome.dropped), (1, 0));
    assert_eq!(texture(&session.world, entity), new_handle);
    assert_eq!(animation(&session.world, entity).autoplay_clip(), Some("dash"));
    assert_eq!(
        session.world.get::<Sprite>(entity).expect("sprite").tex_region,
        SheetGrid::new(4, 4).uv_rect(4)
    );
}

#[test]
fn sprite_tex_region_write_sticks_after_a_reload_removes_the_selected_clip() {
    let mut session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
    let entity = animated(&mut session);
    session.watch_now();

    session.write(
        SIDECAR,
        "SheetFile(version: 1, cell: (4, 4), filter: Nearest, clips: [(\"run\", (frames: [2, 3], fps: 6.0))])",
    );
    session.changed(SIDECAR);

    let new_grid = SheetGrid::new(4, 4);
    assert_eq!(animation(&session.world, entity).current_clip.as_deref(), Some("walk"));
    assert!(!animation(&session.world, entity).playing);
    assert_eq!(
        session.world.get::<Sprite>(entity).expect("sprite").tex_region,
        new_grid.uv_rect(0)
    );

    let old_sprite = session.world.get::<Sprite>(entity).expect("sprite").clone();
    let mut updated_sprite = old_sprite.clone();
    updated_sprite.tex_region = new_grid.uv_rect(1);
    session.editor.command_history.execute(
        Box::new(SetComponentValueCommand::new(
            entity,
            StoredComponent::Sprite(old_sprite),
            StoredComponent::Sprite(updated_sprite),
        )),
        &mut session.world,
    );

    assert_eq!(
        session.world.get::<Sprite>(entity).expect("sprite").tex_region,
        new_grid.uv_rect(1)
    );
    assert!(session.editor.command_history.undo(&mut session.world));
    assert_eq!(
        session.world.get::<Sprite>(entity).expect("sprite").tex_region,
        new_grid.uv_rect(0)
    );
    assert!(session.editor.command_history.redo(&mut session.world));
    assert_eq!(
        session.world.get::<Sprite>(entity).expect("sprite").tex_region,
        new_grid.uv_rect(1)
    );
}

#[test]
fn stop_keep_preserves_a_paused_static_tex_region_edit_after_its_clip_disappears() {
    let mut session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
    let entity = animated(&mut session);
    session.watch_now();

    press_play(&mut session.editor, &mut session.world);
    session.write(
        SIDECAR,
        "SheetFile(version: 1, cell: (4, 4), filter: Nearest, clips: [(\"run\", (frames: [2, 3], fps: 6.0))])",
    );
    session.changed(SIDECAR);

    session.editor.pause_for_dialog();
    let new_grid = SheetGrid::new(4, 4);
    let old_sprite = session.world.get::<Sprite>(entity).expect("sprite").clone();
    let mut updated_sprite = old_sprite.clone();
    updated_sprite.tex_region = new_grid.uv_rect(1);
    session.editor.command_history.execute(
        Box::new(SetComponentValueCommand::new(
            entity,
            StoredComponent::Sprite(old_sprite),
            StoredComponent::Sprite(updated_sprite),
        )),
        &mut session.world,
    );

    let outcome = session.editor.stop_with_paused_edits(&mut session.world, PausedEdits::Keep);
    assert_eq!((outcome.kept, outcome.dropped), (1, 0));
    assert_eq!(
        session.world.get::<Sprite>(entity).expect("sprite").tex_region,
        new_grid.uv_rect(1)
    );
    assert!(session.editor.command_history.undo(&mut session.world));
    assert_eq!(
        session.world.get::<Sprite>(entity).expect("sprite").tex_region,
        new_grid.uv_rect(0)
    );
    assert!(session.editor.command_history.redo(&mut session.world));
    assert_eq!(
        session.world.get::<Sprite>(entity).expect("sprite").tex_region,
        new_grid.uv_rect(1)
    );
}

#[test]
fn undo_and_redo_of_a_pre_reload_color_edit_keep_the_missing_clip_first_cell_fallback() {
    let mut session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
    let entity = animated(&mut session);
    let initial_grid = SheetGrid::new(2, 2);
    session.world.get_mut::<SpriteAnimation>(entity).expect("animation").current_frame = 1;
    session.world.get_mut::<Sprite>(entity).expect("sprite").tex_region = initial_grid.uv_rect(1);
    let red = Vec4::new(0.9, 0.2, 0.2, 1.0);
    edit_sprite_color(&mut session, entity, red);
    session.watch_now();

    session.write(
        SIDECAR,
        "SheetFile(version: 1, cell: (4, 4), filter: Nearest, clips: [(\"run\", (frames: [2, 3], fps: 6.0))])",
    );
    session.changed(SIDECAR);

    let new_grid = SheetGrid::new(4, 4);
    assert_eq!(
        session.world.get::<Sprite>(entity).expect("sprite").tex_region,
        new_grid.uv_rect(0)
    );

    assert!(session.editor.command_history.undo(&mut session.world));
    let after_undo = session.world.get::<Sprite>(entity).expect("sprite");
    assert_eq!(after_undo.color, Vec4::ONE);
    assert_eq!(after_undo.tex_region, new_grid.uv_rect(0));

    assert!(session.editor.command_history.redo(&mut session.world));
    let after_redo = session.world.get::<Sprite>(entity).expect("sprite");
    assert_eq!(after_redo.color, red);
    assert_eq!(after_redo.tex_region, new_grid.uv_rect(0));
}

/// An animated entity whose selected clip a reload has just removed, on a 4 by 4 grid.
fn session_with_a_missing_clip() -> (Session, EntityId) {
    let mut session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
    let entity = animated(&mut session);
    session.watch_now();
    reload_without_the_clip(&mut session);
    (session, entity)
}

fn reload_without_the_clip(session: &mut Session) {
    session.write(
        SIDECAR,
        "SheetFile(version: 1, cell: (4, 4), filter: Nearest, clips: [(\"run\", (frames: [2, 3], fps: 6.0))])",
    );
    session.changed(SIDECAR);
}

fn region(session: &Session, entity: EntityId) -> [f32; 4] {
    session.world.get::<Sprite>(entity).expect("sprite").tex_region
}

#[test]
fn undo_of_removing_an_animation_with_a_missing_clip_keeps_the_cell_chosen_by_hand() {
    let (mut session, entity) = session_with_a_missing_clip();
    let chosen = SheetGrid::new(4, 4).uv_rect(5);
    session.world.get_mut::<Sprite>(entity).expect("sprite").tex_region = chosen;

    session.editor.command_history.execute(
        Box::new(RemoveComponentCommand::new(entity, ComponentKind::SpriteAnimation)),
        &mut session.world,
    );
    assert!(session.editor.command_history.undo(&mut session.world));
    assert_eq!(animation(&session.world, entity).current_clip.as_deref(), Some("walk"));
    assert_eq!(region(&session, entity), chosen);
}

#[test]
fn an_animation_write_over_a_missing_clip_keeps_the_cell_chosen_by_hand() {
    let (mut session, entity) = session_with_a_missing_clip();
    let chosen = SheetGrid::new(4, 4).uv_rect(5);
    session.world.get_mut::<Sprite>(entity).expect("sprite").tex_region = chosen;

    let old = animation(&session.world, entity).clone();
    let mut new = old.clone();
    new.time_accumulator = 0.5;
    session.editor.command_history.execute(
        Box::new(SetComponentValueCommand::new(
            entity,
            StoredComponent::SpriteAnimation(old),
            StoredComponent::SpriteAnimation(new),
        )),
        &mut session.world,
    );
    assert_eq!(region(&session, entity), chosen);
    assert!(session.editor.command_history.undo(&mut session.world));
    assert_eq!(region(&session, entity), chosen);
}

#[test]
fn undo_of_removing_a_sprite_after_a_reload_drops_its_clip_shows_the_first_cell() {
    let mut session = sheet_session(&sidecar(8, "Nearest", "0, 1"));
    let entity = animated(&mut session);
    let old_grid = SheetGrid::new(2, 2);
    session.world.get_mut::<SpriteAnimation>(entity).expect("animation").current_frame = 1;
    {
        let sprite = session.world.get_mut::<Sprite>(entity).expect("sprite");
        sprite.master_first_cell = Some(old_grid.uv_rect(0));
        sprite.tex_region = old_grid.uv_rect(1);
    }
    session.editor.command_history.execute(
        Box::new(RemoveComponentCommand::new(entity, ComponentKind::Sprite)),
        &mut session.world,
    );
    session.watch_now();
    reload_without_the_clip(&mut session);

    assert!(session.editor.command_history.undo(&mut session.world));
    let first_cell = SheetGrid::new(4, 4).uv_rect(0);
    assert_eq!(region(&session, entity), first_cell);
    assert_eq!(
        session.world.get::<Sprite>(entity).expect("sprite").master_first_cell,
        Some(first_cell)
    );
}
