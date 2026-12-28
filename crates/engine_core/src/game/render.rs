//! Frame rendering tail of the game loop, split out of `game.rs`.
//!
//! Owns sprite-batch assembly and submission: game sprites, particles,
//! UI sprites, batch ordering, and the final render call.

use glam::Vec2;

use renderer::{
    sprite::{SpriteBatch, SpriteBatcher},
    texture::TextureHandle,
};
use ui::DrawCommand;

use crate::contexts::RenderContext;

use super::{Game, GameRunner};

/// Where an entity's sprite is drawn: its position plus `Sprite.offset`, the offset turned
/// with the entity so art anchored off the body (a meatball whose flame headroom puts the
/// cell's centre above the collider) stays attached when the entity rotates.
pub fn sprite_draw_position(position: Vec2, rotation: f32, offset: Vec2) -> Vec2 {
    if offset == Vec2::ZERO {
        return position;
    }
    position + Vec2::from_angle(rotation).rotate(offset)
}

/// Append the manager's alive particles to a [`SpriteBatcher`].
///
/// Called from the engine after `Game::render` so particles always render,
/// regardless of whether the game overrides the default render impl.
fn append_particle_sprites(
    batcher: &mut SpriteBatcher,
    particles: &crate::particles::ParticleManager,
) {
    for p in particles.iter_alive() {
        let color = crate::particles::ParticleManager::current_color(p);
        let scale = crate::particles::ParticleManager::current_scale(p);
        let sprite = renderer::Sprite::new(TextureHandle { id: p.texture })
            .with_position(p.position)
            .with_rotation(p.rotation)
            .with_scale(Vec2::splat(scale))
            .with_color(color)
            .with_emissive(p.emissive)
            // Just behind UI (positive depth) so particles glow on top of gameplay.
            .with_depth(0.5);
        batcher.add_sprite(&sprite);
    }
}

impl<G: Game> GameRunner<G> {
    pub(super) fn update_ui_end(&mut self) -> Vec<DrawCommand> {
        #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
        self.draw_harness();
        // The startup cards swallow a tap anywhere, before the game loads its font.
        if !self.startup.holds_game() {
            self.touch.draw(&mut self.ui, &self.localization.strings);
        }
        self.ui.end_frame();
        #[cfg(all(feature = "player-menu", not(target_arch = "wasm32")))]
        self.player_access.sync_frame(
            self.ui.menu_selection(),
            self.ui.focused_control(),
            self.ui.status_announcements(),
        );
        #[cfg(all(feature = "player-menu", target_arch = "wasm32"))]
        super::web::announce_menu(self.player_access.menu_choice(self.ui.menu_selection()));
        #[cfg(target_arch = "wasm32")]
        if let Some(payload) = self.editor_focus_sync.next_web_payload(
            !self.ui.menu_selection().is_empty(),
            self.ui.focused_control(),
            self.ui.status_announcements(),
        ) {
            super::web::sync_editor_focus(&payload);
        }
        self.ui.draw_list().commands().to_vec()
    }

    /// Render complete frame with sprites and UI
    pub(super) fn render_frame(&mut self, window_size: Vec2, ui_commands: &[DrawCommand]) {
        if let Some(asset_manager) = &mut self.asset_manager {
            self.glyph_textures.prepare(ui_commands, asset_manager);
        }

        self.collect_game_sprites(window_size);
        self.collect_ui_sprites(ui_commands);
        // Placed only now: the game and the UI were collected against the camera the game
        // set, and it must find that camera again next frame.
        let game_camera = self.touch.presentation().map(|presentation| {
            let shown = presentation.camera(self.render_manager.camera());
            std::mem::replace(self.render_manager.camera_mut(), shown)
        });
        self.submit_frame();
        if let Some(camera) = game_camera {
            *self.render_manager.camera_mut() = camera;
        }
    }

    fn collect_game_sprites(&mut self, window_size: Vec2) {
        // Game sprites — render into their own batcher so they never
        // share a batch with UI elements (which would cause UI panel backgrounds
        // to paint over game sprites due to painter's algorithm). The batchers
        // are persistent fields: clear() retains capacity, so a steady-state
        // frame allocates nothing here.
        self.game_batcher.clear();
        // A main-camera entity (Camera { is_main_camera } + Transform2D)
        // drives the render camera; games can still override ctx.camera below.
        self.render_manager.sync_main_camera(&self.scene.world);
        let mut viewport_scissor: Option<common::Rect> = None;
        {
            let empty_commands: &[DrawCommand] = &[];
            let mut ctx = RenderContext {
                world: &self.scene.world,
                sprites: &mut self.game_batcher,
                camera: self.render_manager.camera_mut(),
                window_size,
                ui_commands: empty_commands,
                glyph_textures: self.glyph_textures.textures(),
                viewport_scissor: &mut viewport_scissor,
            };
            // A game that has not run `init` has nothing to draw: the startup
            // cards hold it until the frame after they end.
            if self.initialized {
                self.game.render(&mut ctx);
            }
        }
        // Editor-style hosts bound the game-world passes to a sub-rect of
        // the window; plain games leave it None (full window). Forwarded
        // every frame — per-frame state, like set_lines.
        // A placed picture is bounded too: what a game parks past its window's edge would
        // otherwise show beside it.
        let viewport_scissor = match self.touch.presentation() {
            Some(presentation) => Some(viewport_scissor.map_or(presentation.picture(), |rect| presentation.to_surface(rect))),
            None => viewport_scissor,
        };
        self.render_manager.set_viewport_scissor(viewport_scissor.map(|rect| {
            renderer::scissor::quantize_rect(rect.x, rect.y, rect.width, rect.height)
        }));

        // Append particle sprites into the game batcher. Particles render
        // after gameplay sprites so they appear on top of static objects
        // but below UI.
        append_particle_sprites(&mut self.game_batcher, &self.particles);
    }

    fn collect_ui_sprites(&mut self, ui_commands: &[DrawCommand]) {
        // UI sprites — separate batcher. Conversion is camera-relative so UI
        // stays at fixed screen pixels even when the game (or editor) moves/zooms
        // the camera.
        self.ui_batcher.clear();
        let presentation = self.touch.presentation().copied();
        crate::ui_integration::render_ui_commands_clipped(
            &mut self.ui_batcher,
            ui_commands,
            self.render_manager.camera(),
            self.glyph_textures.textures(),
            |clip| presentation.map_or(clip, |presentation| presentation.to_surface(clip)),
        );
    }

    fn submit_frame(&mut self) {
        // Pixel snapping runs here, on the way out: the camera is final only
        // after `Game::render` — the editor overrides `ctx.camera` with its
        // viewport and a game may move it — and every game sprite (entities,
        // tilemaps, particles) is already in the batcher by now. The UI
        // batcher is deliberately left alone: its geometry is authored in
        // screen space, where a half-pixel shift would move every SDF edge.
        if self.config.pixel_snap {
            self.game_batcher.snap_origins(self.render_manager.camera());
        }

        // Sort within each game batch, then order the batch refs by min depth
        // then texture handle, which decides between sprites at one depth. The
        // runs built from them draw back to front across textures, so a
        // translucent sprite shows what is behind it. A persistent batcher can
        // hold now-empty batches for textures with no sprites this frame; skip them.
        self.game_batcher.sort_all_batches();
        let mut game_batches: Vec<&SpriteBatch> =
            self.game_batcher.batches().values().filter(|batch| !batch.instances.is_empty()).collect();
        sort_batch_refs(&mut game_batches);
        let batch_refs: Vec<&SpriteBatch> = self.game_runs.build(&game_batches).iter().collect();
        // UI batches stay separate: they draw in their own post-tonemap
        // pass so authored UI colors display exactly. The UI draws strictly
        // back to front: every glyph is its own texture, and one the HUD and a
        // panel's text share would otherwise draw at the HUD's depth, before
        // the panel — punching the panel's fill with its transparent texels.
        // Each pass's instances are copied into runs its builder keeps from frame
        // to frame (`RunBuilder`), so a steady frame allocates nothing there.
        let ui_batches: Vec<&SpriteBatch> =
            self.ui_batcher.batches().values().filter(|batch| !batch.instances.is_empty()).collect();
        let ui_batch_refs: Vec<&SpriteBatch> = self.ui_runs.build(&ui_batches).iter().collect();

        if let Some(asset_manager) = &mut self.asset_manager {
            for handle in asset_manager.take_retired_texture_views() {
                self.render_manager.evict_texture(handle);
            }
            let textures = asset_manager.textures();
            match self.render_manager.render(&batch_refs, &ui_batch_refs, textures) {
                Ok(()) => {
                    #[cfg(target_arch = "wasm32")]
                    if let Some(pixels) = self.touch.presentation().and_then(|presentation| {
                        self.render_manager
                            .presented_picture(presentation.picture())
                    }) {
                        crate::web::announce_picture(pixels);
                    }
                }
                Err(error) => {
                    if matches!(error, renderer::RendererError::DeviceLost) {
                        // Fail-stop: the frame driver halts the loop instead of
                        // submitting to a dead queue every rAF (which is what
                        // crashed Firefox's in-process WebGPU).
                        self.render_fatal = true;
                        log::error!("Fatal: graphics device lost — stopping the frame loop");
                    } else {
                        log::error!("Render error: {error}");
                    }
                }
            }
        }
    }
}

/// Sort sprite batch refs by depth (min, then max, then texture handle for determinism). Gear has no
/// say in it, for it is drawn with its wearer: what one character puts on would otherwise change which
/// of two others at one depth is in front, by sharing a texture with one of them.
fn sort_batch_refs(batches: &mut [&SpriteBatch]) {
    let mut keyed: Vec<_> = batches
        .iter()
        .map(|&batch| {
            let depths = || batch.instances.iter().filter(|sprite| sprite.worn_layer == 0).map(|sprite| sprite.depth);
            let min = depths().min_by(f32::total_cmp).unwrap_or(0.0);
            let max = depths().max_by(f32::total_cmp).unwrap_or(0.0);
            ((min, max, batch.texture_handle.id, batch.clip), batch)
        })
        .collect();
    keyed.sort_by(|(a, _), (b, _)| {
        a.0.total_cmp(&b.0)
            .then_with(|| a.1.total_cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
            .then_with(|| a.3.cmp(&b.3))
    });
    for (slot, (_, batch)) in batches.iter_mut().zip(keyed) {
        *slot = batch;
    }
}

#[cfg(test)]
mod tests {
    use super::{sort_batch_refs, sprite_draw_position};
    use glam::Vec2;
    use renderer::{Sprite, SpriteBatcher, TextureHandle};

    #[test]
    fn what_one_character_wears_does_not_reorder_the_others() {
        let sprite = |texture, depth| Sprite::new(TextureHandle { id: texture }).with_depth(depth);
        let order = |worn: &[u32]| -> Vec<u32> {
            let mut batcher = SpriteBatcher::new();
            batcher.add_sprite(&sprite(6, 0.0));
            batcher.add_sprite(&sprite(7, 0.0));
            batcher.add_dressed(&sprite(9, -1.0), worn.iter().map(|&texture| sprite(texture, -1.0)));
            let mut batches: Vec<_> = batcher.batches().values().collect();
            sort_batch_refs(&mut batches);
            batches.iter().map(|batch| batch.texture_handle.id).filter(|&texture| texture < 9).collect()
        };
        assert_eq!(order(&[]), [6, 7]);
        assert_eq!(order(&[7]), [6, 7]);
    }

    #[test]
    fn test_sprite_offset_moves_the_drawn_cell_and_turns_with_the_entity() {
        let body = Vec2::new(100.0, 50.0);
        assert_eq!(sprite_draw_position(body, 0.0, Vec2::ZERO), body, "no offset: the cell sits on the body");
        assert_eq!(
            sprite_draw_position(body, 0.0, Vec2::new(0.0, 10.5)),
            Vec2::new(100.0, 60.5),
            "the cell centre is drawn above the body, so the art's body lands on the collider"
        );
        let turned = sprite_draw_position(body, std::f32::consts::FRAC_PI_2, Vec2::new(0.0, 10.0));
        assert!((turned - Vec2::new(90.0, 50.0)).length() < 1e-4, "a quarter turn carries the offset with it: {turned:?}");
    }
}
