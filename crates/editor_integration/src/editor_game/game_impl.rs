//! `Game for EditorGame<G>` — the delegating half of the wrapper.
//!
//! Every trait method forwards to the inner game, or hands the frame to the
//! editor's named phases. No state lives here: the wrapper's own methods and
//! fields stay in [`super`], which this module reaches as a child of it.

use winit::keyboard::KeyCode;

use engine_core::contexts::{GameContext, RenderContext};
use engine_core::{AchievementManager, Game, Strings};

use super::{build_pickable_entities, EditorGame};
use crate::panel_renderer;

impl<G: Game> Game for EditorGame<G> {
    #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
    fn editor_inspection(&self) -> Option<engine_core::EditorInspection> {
        Some(engine_core::EditorInspection {
            playing: self.editor.is_playing(),
            paused: self.editor.is_paused(),
            dirty: self.is_scene_dirty(),
            selected: self.editor.selection.len(),
            primary: self.editor.selection.primary(),
        })
    }

    #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
    fn tool_selection(&self, world: &ecs::World) -> Option<serde_json::Value> {
        self.inspect_selected(world)
    }

    #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
    fn tool_scene(&self, world: &ecs::World) -> Option<serde_json::Value> {
        self.inspect_scene(world)
    }

    #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
    fn tool_move(&mut self, world: &mut ecs::World, before: &serde_json::Value, position: [f32; 2]) -> bool {
        self.tool_edit(world, before, &engine_core::SceneEdit::Move { position })
    }

    #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
    fn tool_edit(&mut self, world: &mut ecs::World, before: &serde_json::Value, edit: &engine_core::SceneEdit) -> bool {
        self.edit_snapshot(world, before, edit)
    }

    #[cfg(all(feature = "harness", debug_assertions, not(target_arch = "wasm32")))]
    fn chat_bottom_inset(&self) -> f32 {
        editor::STATUS_BAR_HEIGHT * self.resolved_ui_scale
    }

    fn board_swipes(&self) -> bool {
        self.inner.board_swipes()
    }

    fn prefers_logical_window_size(&self) -> bool {
        true
    }

    fn register_achievements(&self, achievements: &mut AchievementManager, strings: &Strings) {
        self.inner.register_achievements(achievements, strings);
    }

    fn init(&mut self, ctx: &mut GameContext) {
        // Editor look for generic ui widgets (buttons, sliders, inputs):
        // derive the ui theme from the editor palette once at startup.
        ctx.ui.set_theme(self.editor.theme.ui_theme());

        // Restore camera/grid/panel layout from the previous session
        self.load_preferences();

        // Scene-authored UI elements stay hidden while Editing/Paused —
        // removed on Play, re-inserted on Stop. Standalone games never
        // insert this, so their UI always draws.
        ctx.world.insert_resource(engine_core::UiElementsHidden);

        ctx.assets.observe_sheet_refreshes();
        // Delegate to inner game
        self.inner.init(ctx);
        self.asset_base = std::path::PathBuf::from(ctx.assets.base_path());
        panel_renderer::asset_browser::ensure_scanned(&mut self.editor, ctx.assets, ctx.scripts.registry());
        // The editor starts silent: while editing, music is the Conductor panel's to start and
        // stop. Whatever the game's init asked for — a song or a recorded track, playing or
        // waiting for the web's first gesture — is remembered and stopped here; a Play
        // session with no song in the Conductor panel asks for it again.
        self.init_music = super::init_music::InitMusic::capture(ctx.audio);
        ctx.audio.stop_song();
        ctx.audio.stop_music();

        // Whatever font the game set up is the game view's baseline; locale
        // fonts layer on top of it during play (see update_inner_game).
        // Captured BEFORE the editor faces load: the game's font is the
        // first loaded and therefore the auto-claimed default — loading
        // DejaVu first would poison this capture and reskin the game view.
        self.game_base_font = ctx.ui.default_font();

        // The editor's chrome faces ship with the editor crate
        // — the old search started at the GAME's assets/fonts/font.ttf, so
        // an opened project's serif skinned the whole editor.
        let load = |ui: &mut ui::UIContext, name: &str, bytes: &[u8]| match ui.load_font(bytes) {
            Ok(handle) => Some(handle),
            Err(e) => {
                log::error!("editor {name} font failed to load: {e}");
                None
            }
        };
        self.editor.fonts = editor::fonts::EditorFonts {
            regular: load(ctx.ui, "regular", editor::fonts::EDITOR_FONT_REGULAR),
            bold: load(ctx.ui, "bold", editor::fonts::EDITOR_FONT_BOLD),
            mono: load(ctx.ui, "mono", editor::fonts::EDITOR_FONT_MONO),
        };
        self.editor_font = self.editor.fonts.regular;
        self.font_loaded = self.editor_font.is_some();
        if let Some(regular) = self.editor_font {
            // Explicit claim: load_font only auto-claims the FIRST font
            // ever loaded, which is the game's when it loaded one.
            ctx.ui.set_default_font(regular);
        } else {
            log::warn!("No editor font loaded. Text will render as placeholders.");
        }

        // Open the initial scene through the REAL editor load path:
        // dry-run guard, scene_path, physics settings + resource, history
        // reset — an old bypass load recorded none of those, so
        // the title stayed "Untitled" and a save silently dropped physics.
        if let Some(path) = self.initial_scene.take() {
            self.load_scene_with_feedback(ctx.world, ctx.assets, &path);
        }
    }

    fn update(&mut self, ctx: &mut GameContext) {
        let exit_confirmation_was_up = self.exit_confirmation_up();
        let suspend_editor_for_inner_modal = self.inner_modal_active && !self.dialog_up();
        if suspend_editor_for_inner_modal {
            self.dismiss_editor_popups();
        }
        let suppress_editor_pointer =
            self.settle_display_scale(ctx) || suspend_editor_for_inner_modal;
        if suppress_editor_pointer {
            let masked = ctx.input.without_mouse_buttons();
            let saved_ui_mouse = ctx.ui.mask_mouse_input();
            let saved_ui_keyboard = suspend_editor_for_inner_modal
                .then(|| ctx.ui.mask_keyboard_input());
            ctx.with_input(&masked, |context| self.update_editor_chrome(context));
            if let Some(saved_keyboard) = saved_ui_keyboard {
                ctx.ui.restore_keyboard_input(saved_keyboard);
            }
            ctx.ui.restore_mouse_input(saved_ui_mouse);
        } else {
            let focus_before_chrome = ctx.ui.focused_widget();
            self.update_editor_chrome(ctx);
            let focus_after_chrome = ctx.ui.focused_widget();
            if focus_after_chrome.is_none() || focus_after_chrome != focus_before_chrome {
                self.inner_owns_text_focus = false;
            }
        }
        // The inner game's HUD and the engine's later UI draws share the scene panel.
        ctx.clip_engine_ui(self.editor.scene_view_bounds().unwrap_or_default());
        if exit_confirmation_was_up || self.exit_confirmation_up() {
            ctx.time_scale = self.hold_editor_time(ctx.time_scale);
        } else {
            if self.editor.is_playing() {
                ctx.set_game_ui_camera(self.scene_viewport()
                    .to_window_render_camera(ctx.window_size, self.resolved_ui_scale));
            }
            self.update_inner_game(ctx);
        }
        self.finish_frame(ctx, suppress_editor_pointer);
    }

    fn render(&mut self, ctx: &mut RenderContext) {
        self.inner.render(ctx);
        // The editor viewport is the single source of truth for the view:
        // derive the GPU camera from it so sprites land inside the scene
        // panel exactly where the overlay (gizmo, picking, grid) expects
        // them. Games that hand-write `ctx.camera` in a custom `render()`
        // are overridden here — the supported path inside the editor is a
        // main-camera entity (mirrored onto the viewport while Playing).
        let viewport = self.scene_viewport();
        *ctx.camera = viewport.to_window_render_camera(ctx.window_size, self.resolved_ui_scale);
        // Bound the game-world passes to the scene panel: the
        // game stops painting over editor chrome and the GPU stops shading
        // the whole window. A hidden/collapsed panel yields a zero-size
        // rect — no game world at all — never None (full window).
        *ctx.viewport_scissor = Some(
            viewport.physical_viewport_bounds(self.resolved_ui_scale),
        );
    }

    fn on_key_pressed(&mut self, key: KeyCode, ctx: &mut GameContext) {
        self.handle_editor_key(key, ctx);
    }

    fn on_key_released(&mut self, key: KeyCode, ctx: &mut GameContext) {
        if self.exit_confirmation_up() {
            return;
        }
        // Seal the arrow-nudge merge window: consecutive repeats of a held
        // arrow merged into one NudgeCommand (or, in the Conductor panel's sidebar, one
        // number field's arrow nudges into one song entry); releasing the key closes that
        // entry so the next hold starts a fresh undo step.
        if !self.editor.is_playing()
            && matches!(
                key,
                KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::ArrowUp | KeyCode::ArrowDown
            )
        {
            self.command_history.break_merge();
            if let Some(song) = self.song.as_mut() {
                song.break_merge();
            }
        }
        self.call_inner(ctx, |inner, context| inner.on_key_released(key, context));
    }

    fn on_resize(&mut self, width: u32, height: u32) {
        self.inner.on_resize(width, height);
    }

    fn on_close_requested(&mut self) -> bool {
        self.request_editor_exit() && self.inner.on_close_requested()
    }

    fn on_exit(&mut self) {
        self.save_preferences_now();
        self.inner.on_exit();
    }

    fn register_scripts(&mut self, registry: &mut engine_core::scripting::ScriptRegistry) {
        self.inner.register_scripts(registry);
    }
}

impl<G: Game> EditorGame<G> {
    fn scene_viewport(&self) -> editor::SceneViewport {
        let mut viewport = self.editor.viewport.clone();
        viewport.set_viewport_bounds(self.editor.scene_view_bounds().unwrap_or_default());
        viewport
    }

    /// Dismiss transient editor popups and narrow dock overlays so an active
    /// inner-game modal never sits beneath a stale Floating blocking rectangle.
    pub(super) fn dismiss_editor_popups(&mut self) {
        self.editor.menu_bar.close();
        self.editor.toolbar.close_overflow();
        self.editor.dock_area.close_tab_overflow();
        self.editor.dock_area.close_narrow_overlay();
        self.editor.context_menu.close();
        self.editor.inspector_state.close_color_editor();
    }

    fn update_editor_chrome(&mut self, ctx: &mut GameContext) {
        self.prepare_frame(ctx);
        let window_size = self.points_window_size(ctx.window_size);
        self.render_early_overlays(ctx);
        // Before the menu bar handles this frame's press: an open dropdown is chrome and
        // keeps the Conductor panel's keyboard, which the dropdown closing would hide.
        self.settle_dock_focus(ctx.ui);
        self.settle_conductor(ctx.ui);
        self.settle_asset_browser(ctx.ui);
        self.settle_console(ctx.ui);
        self.settle_settings(ctx.ui);
        self.settle_hierarchy(ctx.ui);
        // After the confirm dialogs, which own the frame while they are up,
        // and before every other widget: a blocking rect is consulted at
        // each widget's own interact call, so the popup's rect has to exist
        // before the menu bar, the strip or any panel draws one under it.
        let dialog_up = self.dialog_up();
        if dialog_up {
            self.editor.menu_bar.close();
            self.editor.toolbar.close_overflow();
            self.editor.dock_area.close_tab_overflow();
        }
        panel_renderer::color_editor::render_color_editor_pass(&mut self.editor, ctx.ui, dialog_up);
        self.render_context_menu(ctx.ui, dialog_up);
        self.handle_menu_bar(ctx, window_size);
        self.drop_a_dragged_tab(ctx.ui);
        self.render_toolbar_and_play_controls(ctx);
        // Before the API drain, which skips mid-drag: this path only reads
        // the world, and the bridge's caller gives up after five seconds.
        self.answer_scene_snapshot(ctx);
        self.drain_api_requests(ctx);
        // Built once per frame: after the last handler that can delete an
        // entity (menu bar, command API) and before the first consumer
        // (panels, picking). A click must not receive a deleted entity, so
        // panel rendering must never delete one. Moves are harmless: a
        // pickable's position is its GlobalTransform2D, which only the
        // engine's frame tail writes, after this update returns. A scene
        // loaded this frame has no globals yet, so its entities are
        // unpickable until the tail has run once.
        let pickables = if self.editor.is_playing() {
            Vec::new()
        } else {
            build_pickable_entities(ctx.world, ctx.ui.pixels_per_point())
        };
        // Before the inspector draws the emitter's Song row from it.
        self.offer_song_choices(ctx.world);
        if self.scrub_song_generation != self.song_generation {
            self.scrub_song_generation = self.song_generation;
            ctx.ui.cancel_active_scrubs();
        }
        self.render_panels(ctx, &pickables);
        self.handle_viewport_picking(ctx.ui, ctx.input, ctx.world, ctx.assets, &pickables);
        self.handle_gizmo(ctx);
    }
}
