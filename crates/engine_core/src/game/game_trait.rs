//! The `Game` trait: the contract a game implements and the engine drives.

use winit::keyboard::KeyCode;

use crate::achievements::AchievementManager;
use crate::contexts::{GameContext, RenderContext};
use crate::localization::Strings;
use crate::ui_integration::render_ui_commands;
use ecs::sprite_components::{Sprite as EcsSprite, Transform2D};
use renderer::texture::TextureHandle;

use super::render;

/// The main game trait. Implement this to create your game.
///
/// Only `update` is required - all other methods have default implementations.
pub trait Game: Sized + 'static {
    /// While playing, let a swipe layout steer on the picture as well as its control.
    /// Leave this off on screens that need taps, drags or scrolling.
    fn board_swipes(&self) -> bool {
        false
    }

    /// Called only when the developer requests a scene summary.
    #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
    fn editor_inspection(&self) -> Option<crate::EditorInspection> {
        None
    }

    /// Capture the live selection for a developer-enabled scene tool.
    #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
    fn tool_selection(&self, _world: &ecs::World) -> Option<serde_json::Value> {
        None
    }

    /// Capture a saved scene overview independently of the selection.
    #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
    fn tool_scene(&self, _world: &ecs::World) -> Option<serde_json::Value> {
        None
    }

    /// Apply a single reviewed proposal against the inspected snapshot.
    #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
    fn tool_edit(&mut self, world: &mut ecs::World, before: &serde_json::Value, edit: &crate::SceneEdit) -> bool {
        match edit {
            crate::SceneEdit::Move { position } => self.tool_move(world, before, *position),
            _ => false,
        }
    }

    /// Recheck a locally approved snapshot before recording one position edit.
    #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
    fn tool_move(&mut self, _world: &mut ecs::World, _before: &serde_json::Value, _position: [f32; 2]) -> bool {
        false
    }

    /// How much of the window's bottom the developer chat leaves uncovered, in physical
    /// pixels. The editor keeps its status bar readable under an open chat.
    #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
    fn chat_bottom_inset(&self) -> f32 {
        0.0
    }

    /// Keep the native window in display points even when sprites use pixel snapping.
    /// The editor opts in so its chrome keeps the same usable size across displays.
    fn prefers_logical_window_size(&self) -> bool {
        false
    }

    /// Register the game's achievements. Called once by `run_game` before the window opens, so the
    /// registry exists ahead of `init` and can be exported with no GPU (`--achievements-manifest`).
    /// `strings` carries the configured locale; a game whose names are localized re-registers from
    /// its own code on a locale switch, as before.
    fn register_achievements(&self, _achievements: &mut AchievementManager, _strings: &Strings) {}

    /// Every look and piece of gear the game's players can wear, exported with no GPU by
    /// `--wardrobe-manifest` so the site offers the same ones. Build it from the list the game's
    /// own wardrobe loads.
    #[cfg(feature = "player-menu")]
    fn list_wardrobe(&self) -> crate::players_menu::WardrobeListing {
        Default::default()
    }

    /// Called once when the game starts, after the window and renderer are ready
    /// and before the first `update` or a key handler reaches the game (a resize
    /// may arrive earlier: `on_resize` must not assume `init` has run). Use this
    /// to set up your initial game state, create entities, load assets, etc. Set
    /// the default font here: the font in place when `init` returns is the one a
    /// locale switch restores to. `ctx.delta_time` is always zero here — no frame
    /// has elapsed.
    fn init(&mut self, _ctx: &mut GameContext) {}

    /// Called every frame. Update your game logic here.
    /// This is the only required method.
    fn update(&mut self, ctx: &mut GameContext);

    /// Called every frame to render sprites. Add sprites to `ctx.sprites`.
    /// Default implementation extracts sprites from ECS entities with Transform2D and Sprite components,
    /// then renders UI draw commands on top.
    fn render(&mut self, ctx: &mut RenderContext) {
        // Tilemaps first, so equal-depth entity sprites draw over tiles
        crate::tilemap_render::append_tilemap_sprites(ctx.world, ctx.sprites);

        // Default: extract sprites from ECS
        for entity_id in ctx.world.entity_ids() {
            let sprite = ctx.world.get::<EcsSprite>(entity_id);

            if let Some(ecs_sprite) = sprite {
                if !ecs_sprite.visible { continue; }
                // Use GlobalTransform2D if available (for hierarchical entities),
                // otherwise fall back to local Transform2D
                let (position, rotation, scale) = if let Some(global) = ctx.world.get::<ecs::hierarchy::GlobalTransform2D>(entity_id) {
                    (global.position, global.rotation, global.scale)
                } else if let Some(transform) = ctx.world.get::<Transform2D>(entity_id) {
                    (transform.position, transform.rotation, transform.scale)
                } else {
                    continue; // No transform, skip this entity
                };

                // Use the texture handle from the ECS sprite component
                let texture = TextureHandle { id: ecs_sprite.texture_handle };
                // The region carries sheet-cell UVs for animated and
                // sub-image sprites; the default [0, 0, 1, 1] is the full
                // texture, so unanimated content renders exactly as before.
                let region = ecs_sprite.tex_region;
                let renderer_sprite = renderer::Sprite::new(texture)
                    .with_position(render::sprite_draw_position(position, rotation, ecs_sprite.offset))
                    .with_rotation(rotation + ecs_sprite.rotation)
                    .with_scale(scale * ecs_sprite.scale * crate::RENDER_UNIT)
                    .with_tex_region(region[0], region[1], region[2], region[3])
                    .with_color(ecs_sprite.color)
                    .with_depth(ecs_sprite.depth)
                    .with_emissive(ecs_sprite.emissive)
                    .with_alpha_cutoff(ecs_sprite.alpha_cutoff);

                if let Some(tiling) = ctx.world.get::<ecs::SpriteTiling>(entity_id) {
                    super::tiled_sprite::append_tiled_sprite(&renderer_sprite, tiling, ctx.sprites);
                } else {
                    super::worn_sprite::append_sprite(ctx.world, entity_id, &renderer_sprite, ctx.sprites);
                }
            }
        }

        // Render UI draw commands on top
        render_ui_commands(ctx.sprites, ctx.ui_commands, &*ctx.camera, ctx.glyph_textures);
    }

    /// Called by the editor when play mode is stopped and the world has been
    /// restored to its pre-play state. Override this to reset any non-ECS state
    /// (e.g., physics world) that was modified during play.
    fn on_play_stopped(&mut self, _ctx: &mut GameContext) {}

    /// Called for a key press, including a platform repeat. Use
    /// [`GameContext::is_key_repeat`] for actions that should run once per hold.
    /// The window loop runs the handler between frames. The next frame flushes
    /// the world's event bus before `update`, so set state here and emit from
    /// `update`.
    fn on_key_pressed(&mut self, _key: KeyCode, _ctx: &mut GameContext) {}

    /// Called when a key is released, between frames, under the same contract
    /// as [`on_key_pressed`](Self::on_key_pressed): set state, never emit.
    fn on_key_released(&mut self, _key: KeyCode, _ctx: &mut GameContext) {}

    /// Called when the window is resized.
    fn on_resize(&mut self, _width: u32, _height: u32) {}

    /// Return whether the OS window may close now. A game that needs confirmation
    /// can return false, then call [`GameContext::request_exit`] after the user agrees.
    fn on_close_requested(&mut self) -> bool {
        true
    }

    /// Called when the game is about to exit. Clean up resources here.
    fn on_exit(&mut self) {}

    /// Register custom script behaviors with the script runner's registry.
    #[cfg(feature = "physics")]
    fn register_scripts(&mut self, _registry: &mut crate::scripting::ScriptRegistry) {}
}
