//! Tests for per-component reset, copy/paste, bidirectional compatibility
//! validation, sheet-reload reconciliation, and header button layout.

use common::{SheetGrid, Transform2D};
use ecs::clip_state_machine::ClipStateMachine;
use ecs::script::{ScriptRef, ScriptValue, Scripts};
use ecs::sprite_components::{AnimationClip, Sprite, SpriteAnimation};
use ecs::{Name, SpriteTiling, World};
use glam::Vec2;
use physics::components::RigidBody;

use super::*;
use crate::commands::{AddComponentWithValueCommand, CommandHistory, EditorCommand, SheetReloadPatch};
use crate::component_header::{
    header_actions_zone, header_button_rect, supports_component_ops, MENU_LABEL, REMOVE_LABEL,
    RESET_LABEL,
};
use crate::context::default_layout::INSPECTOR_MIN_WIDTH;
use crate::context_menu::{ComponentMenuAction, ComponentMenuKind};
use crate::fonts::EDITOR_FONT_REGULAR;
use crate::inspector_state::InspectorState;
use crate::layout::{PADDING, ROW_HEIGHT};

ecs::define_component! {
    /// Dynamic test component with a default constructor.
    pub struct ComponentOpsDynStat {
        pub level: u32 = 1,
        pub label: String = String::from("default"),
    }
}

const DYN_NAME: &str = "ComponentOpsDynStat";

fn register_dyn_type() {
    ecs::register_components(|registry| registry.register::<ComponentOpsDynStat>());
}

fn no_textures(_handle: u32) -> Option<String> {
    None
}

fn test_textures(handle: u32) -> Option<String> {
    match handle {
        1 => Some("sheets/hero_8x8.png".to_string()),
        2 => Some("sheets/crate_4x4.png".to_string()),
        _ => None,
    }
}

fn make_sheet_animation(sheet: &str, grid: SheetGrid, clip_name: &str, frames: Vec<u32>) -> SpriteAnimation {
    let mut animation = SpriteAnimation::new(grid).with_clip(clip_name, AnimationClip::new(frames, 8.0));
    animation.sheet = Some(sheet.to_string());
    animation.current_clip = Some(clip_name.to_string());
    animation.current_frame = 0;
    animation
}

fn copy_action(entity: EntityId, component: &str) -> ComponentMenuAction {
    ComponentMenuAction {
        entity,
        component: component.to_string(),
        kind: ComponentMenuKind::Copy,
    }
}

fn reset_action(entity: EntityId, component: &str) -> ComponentMenuAction {
    ComponentMenuAction {
        entity,
        component: component.to_string(),
        kind: ComponentMenuKind::Reset,
    }
}

fn paste_action(entity: EntityId, component: &str) -> ComponentMenuAction {
    ComponentMenuAction {
        entity,
        component: component.to_string(),
        kind: ComponentMenuKind::Paste,
    }
}

#[test]
fn reset_and_undo_redo_cover_builtin_removable_and_dynamic_while_excluding_name() {
    register_dyn_type();
    assert!(!supports_component_ops("Name"));
    assert!(supports_component_ops("Transform2D"));
    assert!(default_stored_component("Name").is_err());

    let mut world = World::new();
    let entity = world.create_entity();
    world.add_component(&entity, Name::new("Hero")).ok();
    world.add_component(&entity, Transform2D::new(Vec2::new(120.0, -45.0))).ok();
    let mut dynamic_body = RigidBody::new_dynamic();
    dynamic_body.velocity = Vec2::new(12.0, -3.0);
    world.add_component(&entity, dynamic_body).ok();
    world.add_component(&entity, ComponentOpsDynStat { level: 9, label: "boss".to_string() }).ok();

    let mut history = CommandHistory::new();
    let mut state = InspectorState::default();

    let outcome = apply_component_menu_action(&reset_action(entity, "Transform2D"), &mut world, &mut history, &mut state, &no_textures);
    assert!(matches!(outcome, ComponentActionOutcome::Notice(_)));
    assert_eq!(world.get::<Transform2D>(entity).map(|t| t.position), Some(Vec2::ZERO));
    assert!(history.undo(&mut world));
    assert_eq!(world.get::<Transform2D>(entity).map(|t| t.position), Some(Vec2::new(120.0, -45.0)));
    assert!(history.redo(&mut world));
    assert_eq!(world.get::<Transform2D>(entity).map(|t| t.position), Some(Vec2::ZERO));

    let outcome = apply_component_menu_action(&reset_action(entity, "RigidBody"), &mut world, &mut history, &mut state, &no_textures);
    assert!(matches!(outcome, ComponentActionOutcome::Notice(_)));
    let default_body = RigidBody::default();
    assert_eq!(
        world.get::<RigidBody>(entity).map(|b| (b.body_type, b.velocity)),
        Some((default_body.body_type, default_body.velocity))
    );
    assert!(history.undo(&mut world));
    assert_eq!(
        world.get::<RigidBody>(entity).map(|b| b.velocity),
        Some(Vec2::new(12.0, -3.0))
    );

    let outcome = apply_component_menu_action(&reset_action(entity, DYN_NAME), &mut world, &mut history, &mut state, &no_textures);
    assert!(matches!(outcome, ComponentActionOutcome::Notice(_)));
    assert_eq!(world.get::<ComponentOpsDynStat>(entity).map(|stat| stat.level), Some(1));
    assert!(history.undo(&mut world));
    assert_eq!(world.get::<ComponentOpsDynStat>(entity).map(|stat| stat.level), Some(9));
    assert!(history.redo(&mut world));
    assert_eq!(world.get::<ComponentOpsDynStat>(entity).map(|stat| stat.level), Some(1));
}

#[test]
fn copy_and_paste_replace_existing_and_add_missing_components_with_undo_redo() {
    register_dyn_type();
    let mut world = World::new();
    let source = world.create_entity();
    world.add_component(&source, Transform2D::new(Vec2::new(30.0, 40.0))).ok();
    let mut source_body = RigidBody::new_dynamic();
    source_body.velocity = Vec2::new(5.0, 6.0);
    world.add_component(&source, source_body).ok();
    world.add_component(&source, ComponentOpsDynStat { level: 7, label: "mage".to_string() }).ok();

    let target = world.create_entity();
    world.add_component(&target, Transform2D::new(Vec2::ZERO)).ok();

    let mut history = CommandHistory::new();
    let mut state = InspectorState::default();

    // Replace mode on builtin Transform2D.
    assert!(matches!(
        apply_component_menu_action(&copy_action(source, "Transform2D"), &mut world, &mut history, &mut state, &no_textures),
        ComponentActionOutcome::Notice(_)
    ));
    assert!(matches!(
        apply_component_menu_action(&paste_action(target, "Transform2D"), &mut world, &mut history, &mut state, &no_textures),
        ComponentActionOutcome::Notice(_)
    ));
    assert_eq!(world.get::<Transform2D>(target).map(|t| t.position), Some(Vec2::new(30.0, 40.0)));
    assert!(history.undo(&mut world));
    assert_eq!(world.get::<Transform2D>(target).map(|t| t.position), Some(Vec2::ZERO));

    // Add mode on missing removable RigidBody.
    assert!(matches!(
        apply_component_menu_action(&copy_action(source, "RigidBody"), &mut world, &mut history, &mut state, &no_textures),
        ComponentActionOutcome::Notice(_)
    ));
    assert!(matches!(
        apply_component_menu_action(&paste_action(target, "RigidBody"), &mut world, &mut history, &mut state, &no_textures),
        ComponentActionOutcome::Notice(_)
    ));
    assert_eq!(world.get::<RigidBody>(target).map(|b| b.velocity), Some(Vec2::new(5.0, 6.0)));
    assert!(history.undo(&mut world));
    assert!(world.get::<RigidBody>(target).is_none());
    assert!(history.redo(&mut world));
    assert_eq!(world.get::<RigidBody>(target).map(|b| b.velocity), Some(Vec2::new(5.0, 6.0)));

    // Add mode on missing Dynamic component.
    assert!(matches!(
        apply_component_menu_action(&copy_action(source, DYN_NAME), &mut world, &mut history, &mut state, &no_textures),
        ComponentActionOutcome::Notice(_)
    ));
    assert!(matches!(
        apply_component_menu_action(&paste_action(target, DYN_NAME), &mut world, &mut history, &mut state, &no_textures),
        ComponentActionOutcome::Notice(_)
    ));
    assert_eq!(world.get::<ComponentOpsDynStat>(target).map(|s| s.level), Some(7));
    assert!(history.undo(&mut world));
    assert!(world.get::<ComponentOpsDynStat>(target).is_none());
}

#[test]
fn undo_added_sprite_animation_restores_manual_sprite_uv_and_redo_reapplies_both() {
    let grid = SheetGrid::new(4, 2);
    let manual_uv = [0.25, 0.25, 0.5, 0.5];
    let mut world = World::new();
    let source = world.create_entity();
    world.add_component(&source, Sprite::new(1)).ok();
    let animation = make_sheet_animation("sheets/hero_8x8.png", grid, "walk", vec![3, 4]);
    let expected_anim_uv = animation.current_uv().expect("clip frame UV");
    world.add_component(&source, animation).ok();

    let target = world.create_entity();
    let mut target_sprite = Sprite::new(1);
    target_sprite.tex_region = manual_uv;
    target_sprite.master_first_cell = None;
    world.add_component(&target, target_sprite).ok();

    let mut history = CommandHistory::new();
    let mut state = InspectorState::default();
    assert!(matches!(
        apply_component_menu_action(&copy_action(source, "SpriteAnimation"), &mut world, &mut history, &mut state, &test_textures),
        ComponentActionOutcome::Notice(_)
    ));
    assert!(matches!(
        apply_component_menu_action(&paste_action(target, "SpriteAnimation"), &mut world, &mut history, &mut state, &test_textures),
        ComponentActionOutcome::Notice(_)
    ));
    assert!(world.get::<SpriteAnimation>(target).is_some());
    assert_eq!(world.get::<Sprite>(target).map(|s| s.tex_region), Some(expected_anim_uv));

    assert!(history.undo(&mut world));
    assert!(world.get::<SpriteAnimation>(target).is_none());
    assert_eq!(world.get::<Sprite>(target).map(|s| s.tex_region), Some(manual_uv));
    assert_eq!(world.get::<Sprite>(target).and_then(|s| s.master_first_cell), None);

    assert!(history.redo(&mut world));
    assert!(world.get::<SpriteAnimation>(target).is_some());
    assert_eq!(world.get::<Sprite>(target).map(|s| s.tex_region), Some(expected_anim_uv));

    // Inline (sheet: None) animation paste also previews its active frame and restores on undo.
    let mut inline_anim = SpriteAnimation::new(grid).with_clip("wave", AnimationClip::new(vec![5], 8.0));
    inline_anim.current_clip = Some("wave".to_string());
    let inline_uv = inline_anim.current_uv().expect("inline frame UV");
    let inline_target = world.create_entity();
    let mut inline_sprite = Sprite::new(1);
    inline_sprite.tex_region = manual_uv;
    world.add_component(&inline_target, inline_sprite).ok();
    state.copy_component(StoredComponent::SpriteAnimation(inline_anim));
    assert!(matches!(
        apply_component_menu_action(&paste_action(inline_target, "SpriteAnimation"), &mut world, &mut history, &mut state, &test_textures),
        ComponentActionOutcome::Notice(_)
    ));
    assert_eq!(world.get::<Sprite>(inline_target).map(|s| s.tex_region), Some(inline_uv));
    assert!(history.undo(&mut world));
    assert_eq!(world.get::<Sprite>(inline_target).map(|s| s.tex_region), Some(manual_uv));
}

#[test]
fn undo_replaced_inactive_sprite_animation_restores_manual_sprite_uv() {
    let grid = SheetGrid::new(4, 2);
    let manual_uv = [0.25, 0.25, 0.5, 0.5];
    let mut world = World::new();

    let source = world.create_entity();
    world.add_component(&source, Sprite::new(1)).ok();
    let active_animation = make_sheet_animation("sheets/hero_8x8.png", grid, "walk", vec![3, 4]);
    let expected_anim_uv = active_animation.current_uv().expect("clip frame UV");
    world.add_component(&source, active_animation).ok();

    let target = world.create_entity();
    let mut target_sprite = Sprite::new(1);
    target_sprite.tex_region = manual_uv;
    target_sprite.master_first_cell = None;
    world.add_component(&target, target_sprite).ok();
    let mut inactive_animation = SpriteAnimation::new(grid);
    inactive_animation.sheet = Some("sheets/hero_8x8.png".to_string());
    inactive_animation.current_clip = None;
    world.add_component(&target, inactive_animation).ok();

    let mut history = CommandHistory::new();
    let mut state = InspectorState::default();
    assert!(matches!(
        apply_component_menu_action(&copy_action(source, "SpriteAnimation"), &mut world, &mut history, &mut state, &test_textures),
        ComponentActionOutcome::Notice(_)
    ));
    assert!(matches!(
        apply_component_menu_action(&paste_action(target, "SpriteAnimation"), &mut world, &mut history, &mut state, &test_textures),
        ComponentActionOutcome::Notice(_)
    ));
    assert_eq!(
        world.get::<SpriteAnimation>(target).and_then(|animation| animation.current_clip.as_deref()),
        Some("walk")
    );
    assert_eq!(world.get::<Sprite>(target).map(|sprite| sprite.tex_region), Some(expected_anim_uv));

    assert!(history.undo(&mut world));
    assert_eq!(
        world.get::<SpriteAnimation>(target).and_then(|animation| animation.current_clip.as_deref()),
        None
    );
    assert_eq!(world.get::<Sprite>(target).map(|sprite| sprite.tex_region), Some(manual_uv));
    assert_eq!(world.get::<Sprite>(target).and_then(|sprite| sprite.master_first_cell), None);

    assert!(history.redo(&mut world));
    assert_eq!(
        world.get::<SpriteAnimation>(target).and_then(|animation| animation.current_clip.as_deref()),
        Some("walk")
    );
    assert_eq!(world.get::<Sprite>(target).map(|sprite| sprite.tex_region), Some(expected_anim_uv));
}

#[test]
fn undo_replaced_unresolved_clip_animation_restores_manual_sprite_uv() {
    let grid = SheetGrid::new(4, 2);
    let manual_uv = [0.25, 0.25, 0.5, 0.5];
    assert_ne!(manual_uv, grid.uv_rect(0));
    let mut world = World::new();

    let source = world.create_entity();
    world.add_component(&source, Sprite::new(1)).ok();
    let active_animation = make_sheet_animation("sheets/hero_8x8.png", grid, "walk", vec![3, 4]);
    let expected_anim_uv = active_animation.current_uv().expect("clip frame UV");
    world.add_component(&source, active_animation).ok();

    let target = world.create_entity();
    let mut target_sprite = Sprite::new(1);
    target_sprite.tex_region = manual_uv;
    target_sprite.master_first_cell = None;
    world.add_component(&target, target_sprite).ok();
    let mut unresolved_animation = SpriteAnimation::new(grid);
    unresolved_animation.sheet = Some("sheets/hero_8x8.png".to_string());
    unresolved_animation.current_clip = Some("missing".to_string());
    world.add_component(&target, unresolved_animation).ok();

    let mut history = CommandHistory::new();
    let mut state = InspectorState::default();
    assert!(matches!(
        apply_component_menu_action(&copy_action(source, "SpriteAnimation"), &mut world, &mut history, &mut state, &test_textures),
        ComponentActionOutcome::Notice(_)
    ));
    assert!(matches!(
        apply_component_menu_action(&paste_action(target, "SpriteAnimation"), &mut world, &mut history, &mut state, &test_textures),
        ComponentActionOutcome::Notice(_)
    ));
    assert_eq!(
        world.get::<SpriteAnimation>(target).and_then(|animation| animation.current_clip.as_deref()),
        Some("walk")
    );
    assert_eq!(world.get::<Sprite>(target).map(|sprite| sprite.tex_region), Some(expected_anim_uv));

    assert!(history.undo(&mut world));
    assert_eq!(
        world.get::<SpriteAnimation>(target).and_then(|animation| animation.current_clip.as_deref()),
        Some("missing")
    );
    assert_eq!(world.get::<Sprite>(target).map(|sprite| sprite.tex_region), Some(manual_uv));
    assert_eq!(world.get::<Sprite>(target).and_then(|sprite| sprite.master_first_cell), None);

    assert!(history.redo(&mut world));
    assert_eq!(
        world.get::<SpriteAnimation>(target).and_then(|animation| animation.current_clip.as_deref()),
        Some("walk")
    );
    assert_eq!(world.get::<Sprite>(target).map(|sprite| sprite.tex_region), Some(expected_anim_uv));
}

#[test]
fn sheet_reload_patches_clipboard_and_add_command_redo_state() {
    let old_grid = SheetGrid::new(4, 2);
    let new_grid = SheetGrid::new(8, 2);
    let new_clips = vec![("walk".to_string(), AnimationClip::new(vec![2, 3], 12.0))];

    let mut world = World::new();
    let source = world.create_entity();
    world.add_component(&source, Sprite::new(1)).ok();
    world.add_component(&source, make_sheet_animation("sheets/hero_8x8.png", old_grid, "walk", vec![0, 1])).ok();

    let pasted = world.create_entity();
    let mut pasted_sprite = Sprite::new(1);
    pasted_sprite.master_first_cell = Some(old_grid.uv_rect(0));
    pasted_sprite.tex_region = old_grid.uv_rect(0);
    world.add_component(&pasted, pasted_sprite).ok();

    let late_target = world.create_entity();
    world.add_component(&late_target, Sprite::new(1)).ok();

    let mut history = CommandHistory::new();
    let mut state = InspectorState::default();
    assert!(matches!(
        apply_component_menu_action(&copy_action(source, "SpriteAnimation"), &mut world, &mut history, &mut state, &test_textures),
        ComponentActionOutcome::Notice(_)
    ));
    assert!(matches!(
        apply_component_menu_action(&paste_action(pasted, "SpriteAnimation"), &mut world, &mut history, &mut state, &test_textures),
        ComponentActionOutcome::Notice(_)
    ));
    assert!(history.undo(&mut world));

    let patch = SheetReloadPatch {
        path: "sheets/hero_8x8.png",
        handles: &[1],
        filter_change: None,
        grid: new_grid,
        previous_grid: Some(old_grid),
        cell_count: 16,
        clips: &new_clips,
    };
    state.patch_sheet_reload(&patch);
    history.patch_sheet_reload(&patch);

    // Pasting from the clipboard after reload yields the new grid and clip frames.
    assert!(matches!(
        apply_component_menu_action(&paste_action(late_target, "SpriteAnimation"), &mut world, &mut history, &mut state, &test_textures),
        ComponentActionOutcome::Notice(_)
    ));
    let late_anim = world.get::<SpriteAnimation>(late_target).expect("pasted animation");
    assert_eq!(late_anim.grid, new_grid);
    assert_eq!(late_anim.clips, new_clips);

    // Re-doing an earlier undone AddComponentWithValueCommand also uses the patched data.
    let mut standalone = AddComponentWithValueCommand::new(
        pasted,
        ComponentRef::Typed(ComponentKind::SpriteAnimation),
        StoredComponent::SpriteAnimation(make_sheet_animation("sheets/hero_8x8.png", old_grid, "walk", vec![0, 1])),
        "Paste SpriteAnimation",
    );
    standalone.execute(&mut world);
    standalone.undo(&mut world);
    if let Some(sprite) = world.get_mut::<Sprite>(pasted) {
        patch.patch_sprite(sprite, false, None);
    }
    standalone.patch_sheet_reload(&patch);
    standalone.execute(&mut world);
    let redone_anim = world.get::<SpriteAnimation>(pasted).expect("redone animation");
    assert_eq!(redone_anim.grid, new_grid);
    assert_eq!(redone_anim.clips, new_clips);
    standalone.undo(&mut world);
    assert_eq!(world.get::<Sprite>(pasted).map(|s| s.tex_region), Some(new_grid.uv_rect(0)));
}

#[test]
fn bidirectional_validation_refuses_incompatible_writes_without_mutating_world_or_history() {
    let mut world = World::new();
    let bare = world.create_entity();
    let sprite_other = world.create_entity();
    world.add_component(&sprite_other, Sprite::new(2)).ok();

    let animated = world.create_entity();
    world.add_component(&animated, Sprite::new(1)).ok();
    world.add_component(&animated, make_sheet_animation("sheets/hero_8x8.png", SheetGrid::new(4, 2), "idle", vec![0])).ok();
    world.add_component(&animated, ClipStateMachine::single("idle")).ok();

    let mut history = CommandHistory::new();
    let mut state = InspectorState::default();

    // Missing Sprite / SpriteAnimation dependencies.
    let cases = [
        (bare, StoredComponent::SpriteTiling(SpriteTiling::default())),
        (bare, StoredComponent::SpriteAnimation(SpriteAnimation::default())),
        (bare, StoredComponent::ClipStateMachine(ClipStateMachine::single("idle"))),
        // ClipStateMachine requires SpriteAnimation even when Sprite is present.
        (sprite_other, StoredComponent::ClipStateMachine(ClipStateMachine::single("idle"))),
        // Sheet mismatch: SpriteAnimation -> Sprite.
        (sprite_other, StoredComponent::SpriteAnimation(make_sheet_animation("sheets/hero_8x8.png", SheetGrid::new(8, 2), "idle", vec![0]))),
        // Reverse sheet mismatch: Sprite -> SpriteAnimation.
        (animated, StoredComponent::Sprite(Sprite::new(2))),
        // Clip mismatch: SpriteAnimation -> ClipStateMachine.
        (animated, StoredComponent::SpriteAnimation(make_sheet_animation("sheets/hero_8x8.png", SheetGrid::new(4, 2), "run", vec![0]))),
        // Reverse clip mismatch: ClipStateMachine -> SpriteAnimation.
        (animated, StoredComponent::ClipStateMachine(ClipStateMachine::single("jump"))),
        // Unresolved Scripts entity parameter reference.
        (bare, StoredComponent::Scripts(Scripts(vec![{
            let mut script = ScriptRef::new("follow");
            script.params.insert("target".to_string(), ScriptValue::Entity(EntityId::with_generation(9999, 1)));
            script
        }]))),
    ];

    for (entity, stored) in cases {
        state.copy_component(stored.clone());
        let outcome = apply_component_menu_action(&paste_action(entity, stored.type_name()), &mut world, &mut history, &mut state, &test_textures);
        assert!(matches!(outcome, ComponentActionOutcome::Error(_)), "expected refusal for {} on {entity:?}", stored.type_name());
        assert!(!history.can_undo(), "refusal for {} must not push undo history", stored.type_name());
    }

    // Resetting Sprite on an entity with a sheet-backed SpriteAnimation must refuse too.
    let reset_sprite = apply_component_menu_action(&reset_action(animated, "Sprite"), &mut world, &mut history, &mut state, &test_textures);
    assert!(matches!(reset_sprite, ComponentActionOutcome::Error(_)));
    assert_eq!(world.get::<Sprite>(animated).map(|s| s.texture_handle), Some(1));
    assert!(!history.can_undo());

    // Resetting SpriteAnimation while ClipStateMachine references "idle" must refuse.
    let reset_anim = apply_component_menu_action(&reset_action(animated, "SpriteAnimation"), &mut world, &mut history, &mut state, &test_textures);
    assert!(matches!(reset_anim, ComponentActionOutcome::Error(_)));
    assert_eq!(world.get::<SpriteAnimation>(animated).and_then(|a| a.current_clip.as_deref()), Some("idle"));
    assert!(!history.can_undo());

    // Rebasing an added ClipStateMachine onto a Sprite-only entity must drop.
    let mut rebase_cmd = AddComponentWithValueCommand::new(
        sprite_other,
        ComponentRef::Typed(ComponentKind::ClipStateMachine),
        StoredComponent::ClipStateMachine(ClipStateMachine::single("idle")),
        "Paste ClipStateMachine",
    );
    assert_eq!(rebase_cmd.rebase_onto(&mut world), crate::commands::Rebase::DROP);
}

#[test]
fn header_button_glyphs_rasterize_in_shipped_font_and_never_trigger_collapse_at_min_width() {
    let mut ui = ui::UIContext::new();
    let regular = ui.load_font(EDITOR_FONT_REGULAR).expect("regular font loads");
    ui.set_default_font(regular);
    let mut input = input::InputHandler::new();

    let glyph_bitmap = |ui: &mut ui::UIContext, text: &str| {
        crate::test_support::frame(ui, &input, |ui| {
            ui.label_in_bounds_styled(
                text,
                ui::Rect::new(0.0, 0.0, 40.0, 24.0),
                ui::TextAlign::Left,
                ui::Color::WHITE,
                14.0,
                0.0,
            );
            ui.draw_list().commands().iter().find_map(|command| match command {
                ui::DrawCommand::Text { data, .. } => data.glyphs.first().map(|glyph| (glyph.width, glyph.height, glyph.bitmap.to_vec())),
                _ => None,
            })
        })
    };

    let notdef = glyph_bitmap(&mut ui, "\u{0378}");
    for label in [RESET_LABEL, MENU_LABEL, REMOVE_LABEL] {
        let rendered = glyph_bitmap(&mut ui, label).expect("button glyph rasterizes");
        assert!(rendered.0 > 0 && rendered.1 > 0, "glyph for {label:?} has positive size");
        assert_ne!(Some(rendered), notdef, "glyph for {label:?} must not fall back to tofu");
    }

    let style = crate::EditableFieldStyle::default();
    let width = INSPECTOR_MIN_WIDTH - 2.0 * PADDING;
    let zone = header_actions_zone(false, true, true, ROW_HEIGHT);
    assert!(zone > 0.0 && zone < width);

    let right_rects = [
        header_button_rect(10.0, 10.0, width, ROW_HEIGHT, 0),
        header_button_rect(10.0, 10.0, width, ROW_HEIGHT, 1),
        header_button_rect(10.0, 10.0, width, ROW_HEIGHT, 2),
    ];
    for rect in right_rects {
        assert!(rect.x >= 10.0 + width - zone, "button {rect:?} sits inside reserved actions zone");
        assert!(rect.right() <= 10.0 + width, "button {rect:?} stays inside header bounds");
    }

    for (component_name, slot, expected) in [
        ("ClipStateMachine", 0usize, "remove"),
        ("SpriteAnimation", 1usize, "menu"),
        ("ClipStateMachine", 2usize, "reset"),
    ] {
        let target = header_button_rect(10.0, 10.0, width, ROW_HEIGHT, slot).center();
        input.update();
        input.mouse_mut().update_position(target.x, target.y);
        input.mouse_mut().handle_button_press(input::prelude::MouseButton::Left);
        crate::test_support::frame(&mut ui, &input, |ui| {
            let mut inspector = crate::EditableInspector::new(ui, &style, 10.0, 10.0)
                .with_width(width)
                .with_header_actions(true, true);
            inspector.header(component_name);
            let _ = inspector.take_toggles();
        });
        input.update();
        input.mouse_mut().handle_button_release(input::prelude::MouseButton::Left);
        let toggles = crate::test_support::frame(&mut ui, &input, |ui| {
            let mut inspector = crate::EditableInspector::new(ui, &style, 10.0, 10.0)
                .with_width(width)
                .with_header_actions(true, true);
            inspector.header(component_name);
            inspector.take_toggles()
        });
        assert!(!toggles.header, "clicking {expected} must never toggle collapse");
        match expected {
            "remove" => assert!(toggles.remove_clicked),
            "menu" => assert!(toggles.menu_request.is_some()),
            "reset" => assert!(toggles.reset_clicked),
            _ => unreachable!(),
        }
    }
}
