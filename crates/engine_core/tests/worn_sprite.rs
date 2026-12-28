use std::collections::HashMap;

use common::SheetGrid;
use ecs::{AnimationClip, Sprite, SpriteAnimation, World, WornSprite, WornSprites};
use engine_core::prelude::{Game, GameContext, RenderContext, Transform2D};
use engine_core::RENDER_UNIT;
use glam::{Vec2, Vec4};
use renderer::sprite_data::SpriteInstance;
use renderer::{SpriteBatcher, TextureHandle};

const BODY: u32 = 7;
const GEAR: u32 = 3;
const CELL: Vec2 = Vec2::new(112.0, 112.0);

struct RenderProbe;
impl Game for RenderProbe {
    fn update(&mut self, _context: &mut GameContext) {}
}

fn camera() -> common::Camera {
    common::Camera::new(Vec2::ZERO, Vec2::new(800.0, 600.0))
}

fn render(world: &World) -> SpriteBatcher {
    let mut sprites = SpriteBatcher::new();
    let glyph_textures = HashMap::new();
    RenderProbe.render(&mut RenderContext {
        world, sprites: &mut sprites, camera: &mut camera(),
        window_size: Vec2::new(800.0, 600.0), ui_commands: &[],
        glyph_textures: &glyph_textures, viewport_scissor: &mut None,
    });
    sprites
}

fn drawn(sprites: &SpriteBatcher, texture: u32) -> Option<SpriteInstance> {
    sprites.batch_for(TextureHandle { id: texture }).and_then(|batch| batch.instances.first().copied())
}

/// A wearer on a four by two sheet, in gear of 28 pixel cells on a two by four one, 10 right of
/// his middle and 40 below it.
fn dressed(world: &mut World) -> ecs::EntityId {
    let wearer = world.create_entity();
    world.add_component(&wearer, Transform2D::from_parts(Vec2::new(30.0, 20.0), 0.0, CELL / RENDER_UNIT)).ok();
    world.add_component(&wearer, Sprite::new(BODY).with_depth(1.0).with_color(Vec4::new(0.5, 0.6, 0.7, 0.8))).ok();
    let mut animation = SpriteAnimation::new(SheetGrid::new(4, 2)).with_clip("snap", AnimationClip::new(vec![5, 6], 10.0));
    assert!(animation.play("snap"));
    world.add_component(&wearer, animation).ok();
    world.add_component(&wearer, WornSprite::new(GEAR, SheetGrid::new(2, 4), Vec2::splat(28.0), SheetGrid::new(4, 2), CELL, Vec2::new(10.0, -40.0))).ok();
    ecs::System::update(&mut ecs::SpriteAnimationSystem, world, 0.0);
    wearer
}

#[test]
fn gear_shows_its_wearers_frame_in_the_same_step() {
    let mut world = World::new();
    dressed(&mut world);
    for cell in [5, 6] {
        ecs::System::update(&mut ecs::SpriteAnimationSystem, &mut world, if cell == 5 { 0.0 } else { 0.1 });
        let sprites = render(&world);
        assert_eq!(drawn(&sprites, BODY).expect("he is drawn").tex_region, SheetGrid::new(4, 2).uv_rect(cell));
        assert_eq!(drawn(&sprites, GEAR).expect("so is his gear").tex_region, SheetGrid::new(2, 4).uv_rect(cell));
    }
}

#[test]
fn gear_is_placed_mirrored_turned_and_hidden_with_its_wearer() {
    let mut world = World::new();
    let wearer = dressed(&mut world);
    let quarter = std::f32::consts::FRAC_PI_2;
    for (mirror, body, own, offset) in [
        (1.0, 0.0, 0.0, Vec2::new(10.0, -40.0)),
        (-1.0, 0.0, 0.0, Vec2::new(-10.0, -40.0)),
        (1.0, quarter, 0.0, Vec2::new(40.0, 10.0)),
        (-1.0, quarter, -quarter, Vec2::new(-10.0, -40.0)),
    ] {
        world.get_mut::<Transform2D>(wearer).expect("placed").rotation = body;
        let sprite = world.get_mut::<Sprite>(wearer).expect("drawn");
        (sprite.scale.x, sprite.rotation) = (mirror, own);
        let sprites = render(&world);
        let (him, gear) = (drawn(&sprites, BODY).expect("he is drawn"), drawn(&sprites, GEAR).expect("so is his gear"));
        assert!((Vec2::from(gear.position) - Vec2::from(him.position) - offset).length() < 1e-3, "{mirror} {body} {own}");
        assert_eq!(gear.scale, [28.0 * mirror, 28.0]);
        assert_eq!((gear.rotation, gear.color), (him.rotation, him.color));
        assert_eq!((gear.depth, gear.dressed, gear.worn_layer, him.worn_layer), (him.depth, him.dressed, 1, 0), "drawn as one");
    }
    world.get_mut::<Sprite>(wearer).expect("drawn").visible = false;
    assert!(drawn(&render(&world), GEAR).is_none());
}

#[test]
fn gear_rounds_to_the_same_pixel_as_its_wearer() {
    let mut world = World::new();
    let wearer = dressed(&mut world);
    for step in 0..40 {
        world.get_mut::<Transform2D>(wearer).expect("placed").position = Vec2::new(step as f32 * 0.13, step as f32 * -0.31);
        let mut sprites = render(&world);
        sprites.snap_origins(&camera());
        let [him, gear] = [BODY, GEAR].map(|texture| Vec2::from(drawn(&sprites, texture).expect("drawn").position));
        assert!((gear - him - Vec2::new(10.0, -40.0)).length() < 1e-3, "step {step}: {him} {gear}");
    }
}

/// Stopping an animation, or taking it off, leaves the wearer in the pose he was in.
#[test]
fn gear_keeps_the_cell_its_wearer_keeps() {
    let mut world = World::new();
    let wearer = dressed(&mut world);
    ecs::System::update(&mut ecs::SpriteAnimationSystem, &mut world, 0.1);
    let shown = |world: &World| drawn(&render(world), GEAR).map(|gear| gear.tex_region);
    let sixth = Some(SheetGrid::new(2, 4).uv_rect(6));
    assert_eq!(shown(&world), sixth);
    world.get_mut::<SpriteAnimation>(wearer).expect("he moves").stop();
    ecs::System::update(&mut ecs::SpriteAnimationSystem, &mut world, 0.1);
    assert_eq!(shown(&world), sixth);
    world.remove_component::<SpriteAnimation>(&wearer).ok();
    assert_eq!(shown(&world), sixth);
    world.get_mut::<WornSprite>(wearer).expect("worn").grid = SheetGrid::new(2, 3);
    assert_eq!(shown(&world), None, "the gear has no such cell");
    assert_eq!(drawn(&render(&world), BODY).expect("he is still drawn").dressed, 0, "as if he wore nothing");
}

#[test]
fn a_wearer_mirrored_by_his_region_mirrors_his_gear() {
    let mut world = World::new();
    let wearer = dressed(&mut world);
    world.remove_component::<SpriteAnimation>(&wearer).ok();
    let [left, top, width, height] = SheetGrid::new(4, 2).uv_rect(5);
    for (region, mirror) in [
        ([left + width, top, -width, height], Vec2::new(-1.0, 1.0)),
        ([left, top + height, width, -height], Vec2::new(1.0, -1.0)),
    ] {
        for own in [1.0, -1.0] {
            let sprite = world.get_mut::<Sprite>(wearer).expect("drawn");
            (sprite.tex_region, sprite.scale.x) = (region, own);
            let sprites = render(&world);
            let (him, gear) = (drawn(&sprites, BODY).expect("he is drawn"), drawn(&sprites, GEAR).expect("so is his gear"));
            let turned = mirror * Vec2::new(own, 1.0);
            assert_eq!(Vec2::from(gear.position) - Vec2::from(him.position), Vec2::new(10.0, -40.0) * turned);
            assert_eq!((Vec2::from(gear.scale), gear.tex_region), (Vec2::splat(28.0) * turned, SheetGrid::new(2, 4).uv_rect(5)));
        }
    }
}

#[test]
fn several_pieces_are_drawn_innermost_first_each_in_its_own_place() {
    let mut world = World::new();
    let wearer = dressed(&mut world);
    let piece = |texture, rows, offset| WornSprite::new(texture, SheetGrid::new(2, rows), Vec2::splat(20.0), SheetGrid::new(4, 2), CELL, offset);
    let (tie, hat) = (Vec2::new(4.0, 6.0), Vec2::new(-2.0, 30.0));
    let pieces = WornSprites::from_iter([piece(12, 4, tie), piece(13, 2, tie), piece(1, 4, hat)]);
    world.add_component(&wearer, pieces).ok();
    let sprites = render(&world);
    let him = drawn(&sprites, BODY).expect("he is drawn");
    for (texture, layer, offset) in [(GEAR, 1, Vec2::new(10.0, -40.0)), (12, 2, tie), (1, 3, hat)] {
        let gear = drawn(&sprites, texture).expect("each piece is drawn");
        assert_eq!((gear.worn_layer, gear.dressed, gear.depth), (layer, him.dressed, him.depth));
        assert!((Vec2::from(gear.position) - Vec2::from(him.position) - offset).length() < 1e-3);
    }
    assert!(drawn(&sprites, 13).is_none(), "it has no fifth cell");

    world.remove_component::<WornSprite>(&wearer).ok();
    let sprites = render(&world);
    assert!(drawn(&sprites, GEAR).is_none());
    assert_eq!(drawn(&sprites, 12).expect("the rest stay on").worn_layer, 1);
    world.add_component(&wearer, WornSprites::default()).ok();
    let undressed = render(&world);
    assert!(drawn(&undressed, 12).is_none());
    assert_eq!(drawn(&undressed, BODY).expect("he is still drawn").dressed, 0);
}
