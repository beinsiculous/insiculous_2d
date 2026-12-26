//! Keyboard shortcuts and play state transitions.

use glam::Vec2;
use winit::keyboard::KeyCode;

use editor::{EditorAction, EditorTool, PlayControlAction};
use engine_core::contexts::GameContext;
use engine_core::Game;

use crate::entity_ops;

use super::EditorGame;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum KeyRoute {
    Consumed,
    Menu,
    PlayControl(PlayControlAction),
    ForwardToGame,
    Editor { action: EditorAction, shift: bool },
    /// A row of the Conductor panel's key table, while the Conductor panel holds the keyboard.
    Conductor(editor::conductor::ConductorKeyAction),
    /// The open context menu's key, or the asset browser's while it holds the keyboard.
    AssetBrowser(super::asset_browser_keys::BrowserKey),
    /// The console's key, while it holds the keyboard.
    Console(super::console::ConsoleKey),
    /// The External Tools panel's key, while it holds the keyboard.
    Settings(super::settings_keys::SettingsKey),
    Hierarchy(super::hierarchy_keys::HierarchyKey),
    DockTabs(super::dock_keys::DockKey),
    InspectorTab(ecs::EntityId),
}

impl<G: Game> EditorGame<G> {
    /// Apply the selection undo/redo wants restored: platform
    /// convention is that undoing a Delete/Cut brings the selection back.
    pub(super) fn apply_selection_restore(&mut self) {
        if let Some(ids) = self.command_history.take_selection_restore() {
            self.editor.selection.clear();
            self.editor.selection.select_multiple(ids);
        }
    }

    /// Resolve how a keypress should be handled: dialog, text focus,
    /// play control, forward to game, or editor action.
    pub(super) fn route_editor_key(
        &mut self,
        key: KeyCode,
        keyboard_owned: bool,
        modifiers: editor::Modifiers,
    ) -> KeyRoute {
        // A pending confirm dialog owns the keyboard — checked BEFORE the
        // text-focus gate (a focused field must not swallow
        // the modal's keys): Escape cancels, Enter saves, everything else
        // is swallowed.
        if self.editor.asset_prompt.consumes_key(key) || self.confirm_dialog_consumes_key(key) {
            return KeyRoute::Consumed;
        }

        if self.editor.menu_bar.is_open() && !self.editor.context_menu.is_open() {
            return KeyRoute::Menu;
        }

        // A focused text input (inspector value box) owns the keyboard:
        // Delete/Backspace edit the buffer, they must not delete the entity.
        // Enter/Tab/Escape are handled by the widget itself, which clears focus.
        if keyboard_owned {
            return KeyRoute::Consumed;
        }

        let action = self.editor.input_mapping.resolve(key, modifiers.ctrl, modifiers.shift);

        if let Some(action @ (EditorAction::UiScaleUp | EditorAction::UiScaleDown | EditorAction::UiScaleReset)) = action {
            return KeyRoute::Editor { action, shift: false };
        }
        if action == Some(EditorAction::CopyStatus) {
            return if self.system_clipboard.is_some() {
                KeyRoute::Editor { action: EditorAction::CopyStatus, shift: false }
            } else {
                KeyRoute::Consumed
            };
        }

        // Play-control actions (yield while the Playing game holds an active modal/capture)
        if self.inner_modal_active && self.editor.is_playing() { return KeyRoute::Consumed; }
        match action {
            Some(EditorAction::StopPlay) => return KeyRoute::PlayControl(PlayControlAction::Stop),
            Some(EditorAction::TogglePlayPause) => {
                let play_action = if self.editor.is_playing() {
                    PlayControlAction::Pause
                } else {
                    PlayControlAction::Play
                };
                return KeyRoute::PlayControl(play_action);
            }
            Some(EditorAction::ToggleCameraFollow) => {
                return if self.editor.in_play_session() {
                    KeyRoute::PlayControl(PlayControlAction::ToggleCameraFollow)
                } else {
                    KeyRoute::Consumed
                };
            }
            _ => {}
        }

        // The toolbar's open overflow menu is the strip's own in every play
        // state: Escape closes it and goes no further, or a game bound to
        // Escape would pause under a menu that stays open.
        if action == Some(EditorAction::Cancel) && self.editor.toolbar.is_overflow_open() {
            self.editor.toolbar.close_overflow();
            return KeyRoute::Consumed;
        }

        // An open context menu, then the asset browser holding the keyboard, decide before
        // the Conductor panel and the editor: an arrow steps the tiles and never nudges an entity.
        self.release_inactive_panel_focus();
        if let Some(route) = self.dock_key_route(key, modifiers) { return route; }
        if let Some(route) = self.asset_browser_key_route(key, modifiers) { return route; }
        if let Some(route) = self.console_key_route(key) { return route; }
        if let Some(route) = self.settings_key_route(key) { return route; }
        if let Some(route) = self.hierarchy_key_route(key) { return route; }
        // The Conductor panel holding the keyboard decides first, Escape included; a play
        // session clears its focus, so the controls above and the game below keep theirs.
        if let Some(route) = self.conductor_key_route(key, modifiers) {
            return route;
        }
        // Save follows the focused document as undo does; a menu item keeps the rule it names.
        let action = match action {
            Some(EditorAction::Save) if self.conductor_holds_focus() => Some(EditorAction::SaveSong),
            Some(EditorAction::SaveAs) if self.conductor_holds_focus() => Some(EditorAction::SaveSongAs),
            other => other,
        };

        // While Playing the raw key belongs to the game — editor actions
        // are deliberately NOT dispatched here.
        if self.editor.is_playing() {
            return KeyRoute::ForwardToGame;
        }

        match action {
            // A strip key with no strip focused was declined by the dock route and every
            // holder above; bound or not, Enter and the menu key are the game's then.
            Some(EditorAction::ActivateDockTab | EditorAction::DockTabMenu) | None => self.inspector_tab_route(key).unwrap_or(KeyRoute::ForwardToGame),
            Some(action) => KeyRoute::Editor {
                action,
                shift: modifiers.shift,
            },
        }
    }

    /// Top-level key handler: every editor shortcut resolves through the
    /// ONE rebindable table (`EditorInputMapping::resolve`).
    /// Play controls always work; while Playing the raw key forwards to the
    /// game WITHOUT resolving editor actions (Q must reach the playtested
    /// game); unresolved keys forward to the game while Editing too.
    pub(super) fn handle_editor_key(&mut self, key: KeyCode, ctx: &mut GameContext) {
        let wants_keyboard = ctx.ui.wants_keyboard();
        let modifiers = editor::Modifiers::read(ctx.input);
        match self.route_editor_key(key, wants_keyboard, modifiers) {
            KeyRoute::Consumed => {}
            KeyRoute::Menu => {
                if let Some(label) = self.editor.menu_bar.handle_key(key) {
                    self.dispatch_menu_label(&label, ctx);
                }
            }
            KeyRoute::PlayControl(play_action) => {
                let stopped = play_action == PlayControlAction::Stop;
                if self.handle_play_action(play_action, ctx.world) && stopped {
                    self.notify_play_stopped(ctx);
                }
            }
            KeyRoute::ForwardToGame => {
                let focus_before = ctx.ui.focused_widget();
                self.call_inner(ctx, |inner, context| inner.on_key_pressed(key, context));
                if ctx.ui.focused_widget() != focus_before { self.inner_owns_text_focus = ctx.ui.focused_widget().is_some(); }
            }
            KeyRoute::Editor { action, shift } => self.dispatch_editor_action(action, shift, ctx),
            KeyRoute::Conductor(action) => self.run_conductor_key(action),
            KeyRoute::AssetBrowser(browser_key) => self.run_asset_browser_key(browser_key),
            KeyRoute::Console(console_key) => self.run_console_key(console_key),
            KeyRoute::Settings(settings_key) => self.run_settings_key(settings_key),
            KeyRoute::Hierarchy(hierarchy_key) => self.run_hierarchy_key(hierarchy_key, ctx.world),
            KeyRoute::DockTabs(key) => self.run_dock_key(key),
            KeyRoute::InspectorTab(entity) => self.enter_inspector(entity, ctx),
        }
    }

    /// Whether a gizmo drag is live, telling the user to finish or Escape it first: a
    /// transform- or existence-mutating action — or any history operation — landing
    /// mid-drag would be swallowed by the drag's one commit.
    /// Whether any pointer gesture is live — a gizmo drag, a pan, a marquee, or a widget's
    /// own (a numeric scrub): each holds its anchors in the points of its press, which a
    /// scale change would rebase, so the gesture would land displaced on release.
    pub(super) fn refuse_during_gesture(&mut self, ui: &ui::UIContext) -> bool {
        let gesture_live = self.gizmo_drag.is_some()
            || self.editor.viewport_input.is_panning()
            || self.editor.viewport_input.has_pending_marquee()
            || ui.wants_mouse();
        if gesture_live {
            self.editor.status_bar.show_message("Finish or Escape the gesture first");
        }
        gesture_live
    }

    pub(super) fn refuse_during_drag(&mut self) -> bool {
        let drag_live = self.gizmo_drag.is_some();
        if drag_live {
            self.editor
                .status_bar
                .show_message("Finish or Escape the drag first");
        }
        drag_live
    }

    fn select_all_entities(&mut self, world: &ecs::World) {
        let all = entity_ops::selectable_entities(world);
        if !all.is_empty() {
            let count = all.len();
            self.editor.selection.select_multiple(all);
            self.editor
                .status_bar
                .show_message(format!("Selected {count} entities"));
        }
    }

    fn begin_rename_of_primary(&mut self, world: &ecs::World, ui: &mut ui::UIContext) {
        // Inline-rename the primary selection in the hierarchy, shown first if it is not:
        // a field nobody can see would take the keyboard.
        // An entity without a Name opens empty and only materializes one on a
        // non-empty commit (Escape stays a true no-op).
        if let Some(entity) = self.editor.selection.primary() {
            let initial = world
                .get::<ecs::Name>(entity)
                .map(|name| name.as_str().to_string())
                .unwrap_or_default();
            self.editor.dock_area.reveal(editor::PanelId::HIERARCHY);
            self.editor.hierarchy.begin_rename(entity);
            ui.focus_text_input(
                editor::HierarchyPanel::rename_widget_id(entity).as_str(),
                &initial,
            );
        }
    }

    fn create_entity_at_view_center(&mut self, archetype: editor::Archetype, world: &mut ecs::World) {
        let spawn_pos = self.editor.viewport.camera_position();
        let entity = entity_ops::create_archetype(
            archetype,
            world,
            &mut self.editor.selection,
            spawn_pos,
            &mut self.entity_counter,
        );
        let cmd = editor::commands::CreateEntityCommand::already_created(world, entity);
        self.command_history.push_already_executed(Box::new(cmd));
    }

    fn reset_layout_with_feedback(&mut self) {
        self.leave_conductor();
        self.editor.reset_layout();
        self.editor.status_bar.show_message("Layout reset to defaults");
    }

    fn cycle_game_locale_with_feedback(&mut self, strings: &mut engine_core::localization::Strings) {
        strings.cycle_locale();
        self.editor.status_bar.show_message(format!(
            "Game locale: {}",
            strings.current_display_name()
        ));
    }

    pub(super) fn report_save_result(&mut self, result: Result<(), super::scene_io::SceneIoError>) {
        if let Err(error) = result {
            self.editor.status_bar.show_error(format!("Save failed: {error}"));
            log::error!("Failed to save: {error}");
        }
    }

    fn dispatch_edit_action(
        &mut self,
        action: EditorAction,
        shift: bool,
        ctx: &mut GameContext,
    ) {
        use EditorAction as A;
        match action {
            A::Undo => {
                if self.refuse_during_drag() {
                    return;
                }
                self.undo_with_feedback(ctx.world);
            }
            A::Redo => {
                if self.refuse_during_drag() {
                    return;
                }
                self.redo_with_feedback(ctx.world);
            }
            A::Duplicate => {
                if self.refuse_during_drag() {
                    return;
                }
                self.duplicate_selected_entities(ctx.world);
            }
            A::Delete => {
                if self.refuse_during_drag() {
                    return;
                }
                self.delete_selected_entities(ctx.world);
            }
            A::Copy => self.copy_selection(ctx.world),
            A::CopyStatus => {
                if let Some(text) = self.editor.status_bar.shown_text() {
                    self.copy_status_text(text);
                } else {
                    self.editor.status_bar.show_notice("No status message to copy");
                }
            }
            A::Paste => {
                if self.refuse_during_drag() {
                    return;
                }
                self.paste_clipboard(ctx.world);
            }
            A::Cut => {
                if self.refuse_during_drag() {
                    return;
                }
                self.cut_selection(ctx.world);
            }
            A::SelectAll => self.select_all_entities(ctx.world),
            A::Cancel => self.cancel_cascade(ctx.world),
            A::NudgeLeft => self.nudge_selection(ctx.world, Vec2::new(-1.0, 0.0), shift),
            A::NudgeRight => self.nudge_selection(ctx.world, Vec2::new(1.0, 0.0), shift),
            A::NudgeUp => self.nudge_selection(ctx.world, Vec2::new(0.0, 1.0), shift),
            A::NudgeDown => self.nudge_selection(ctx.world, Vec2::new(0.0, -1.0), shift),
            A::RenameSelected => self.begin_rename_of_primary(ctx.world, ctx.ui),
            A::CreateEntity(archetype) => self.create_entity_at_view_center(archetype, ctx.world),
            other => log::error!("{other:?} is not an edit action"),
        }
    }

    fn dispatch_file_action(&mut self, action: EditorAction, ctx: &mut GameContext) {
        use EditorAction as A;
        match action {
            A::Save => {
                let result = self.save_scene(ctx.world, ctx.assets);
                self.report_save_result(result);
            }
            A::SaveAs => {
                let path = self.default_scene_path();
                let result = self.save_scene_as(ctx.world, ctx.assets, path);
                self.report_save_result(result);
            }
            A::NewScene => {
                if self.request_document_action(super::scene_confirm::PendingSceneAction::NewScene) {
                    self.new_scene(ctx.world);
                }
            }
            A::OpenScene => {
                let path = self.base_default_scene_path();
                let action = super::scene_confirm::PendingSceneAction::OpenScene(path);
                if self.request_document_action(action.clone()) {
                    self.perform_scene_action(ctx, action);
                }
            }
            A::OpenSong | A::SaveSong | A::SaveSongAs | A::CloseSong => {
                self.dispatch_song_action(action);
            }
            A::Exit => self.exit_from_menu(ctx),
            other => log::error!("{other:?} is not a file action"),
        }
    }

    fn dispatch_view_action(&mut self, action: EditorAction, ctx: &mut GameContext) {
        use EditorAction as A;
        match action {
            A::SetUiScale(_) | A::UiScaleUp | A::UiScaleDown | A::UiScaleReset
                if self.refuse_during_gesture(ctx.ui) => {}
            A::SetUiScale(preference) => self.ui_scale = preference,
            A::UiScaleUp => self.ui_scale = self.ui_scale.stepped(ctx.display_scale, true),
            A::UiScaleDown => self.ui_scale = self.ui_scale.stepped(ctx.display_scale, false),
            A::UiScaleReset => self.ui_scale = editor::editor_preferences::UiScale::FollowDisplay,
            A::ZoomIn => self.editor.zoom_camera(1.1),
            A::ZoomOut => self.editor.zoom_camera(0.9),
            A::ResetZoom => self.editor.reset_camera(),
            A::ToggleGrid => {
                self.editor.view.toggle(editor::ViewToggle::Grid);
            }
            A::ToggleColliders => {
                self.editor.view.toggle(editor::ViewToggle::Colliders);
            }
            A::ToggleGameFrame => {
                self.editor.view.toggle(editor::ViewToggle::GameFrame);
            }
            A::ToggleSnap => self.toggle_snap_with_feedback(),
            // A visible tab behind its group's active one is brought forward, not hidden:
            // View → Inspector means "show me the Inspector" until it is the one in front.
            A::TogglePanel(id) => {
                if self.editor.dock_area.is_active(id) {
                    self.editor.dock_area.set_panel_visible(id, false);
                } else { self.editor.dock_area.show_panel(id); }
                self.release_inactive_panel_focus();
            },
            A::ResetLayout => self.reset_layout_with_feedback(),
            A::CycleGameLocale => self.cycle_game_locale_with_feedback(ctx.strings),
            other => log::error!("{other:?} is not a view action"),
        }
    }

    fn dispatch_tool_action(&mut self, action: EditorAction) {
        use EditorAction as A;
        match action {
            A::ToolSelect => self.editor.set_tool(EditorTool::Select),
            A::ToolMove => self.editor.set_tool(EditorTool::Move),
            A::ToolRotate => self.editor.set_tool(EditorTool::Rotate),
            A::ToolScale => self.editor.set_tool(EditorTool::Scale),
            other => log::error!("{other:?} is not a tool action"),
        }
    }

    /// Execute one resolved editor action (Editing/Paused only — the caller
    /// has already peeled off play controls and the Playing state).
    ///
    /// Guards: file-replacing actions rely on the `in_play_session`
    /// choke points (refused while Paused too); entity edits run while
    /// Paused by design (warn-don't-block); transform/existence-mutating
    /// actions are suppressed while a gizmo drag is live — a mid-drag nudge
    /// would be silently swallowed by the drag's start→final commit.
    pub(super) fn dispatch_editor_action(&mut self, action: EditorAction, shift: bool, ctx: &mut GameContext) {
        use EditorAction as A;
        match action {
            A::Undo
            | A::Redo
            | A::Duplicate
            | A::Delete
            | A::Copy
            | A::CopyStatus
            | A::Paste
            | A::Cut
            | A::SelectAll
            | A::Cancel
            | A::NudgeLeft
            | A::NudgeRight
            | A::NudgeUp
            | A::NudgeDown
            | A::RenameSelected
            | A::CreateEntity(_) => self.dispatch_edit_action(action, shift, ctx),

            A::Save
            | A::SaveAs
            | A::NewScene
            | A::OpenScene
            | A::OpenSong
            | A::SaveSong
            | A::SaveSongAs
            | A::CloseSong
            | A::Exit => {
                self.dispatch_file_action(action, ctx);
            }

            A::FocusConductor | A::SongPlayStop => self.dispatch_song_action(action),

            A::UiScaleUp | A::UiScaleDown | A::UiScaleReset | A::SetUiScale(_)
            | A::ZoomIn
            | A::ZoomOut
            | A::ResetZoom
            | A::ToggleGrid
            | A::ToggleColliders
            | A::ToggleGameFrame
            | A::ToggleSnap
            | A::TogglePanel(_)
            | A::ResetLayout
            | A::CycleGameLocale => self.dispatch_view_action(action, ctx),

            A::ToolSelect | A::ToolMove | A::ToolRotate | A::ToolScale => {
                self.dispatch_tool_action(action);
            }

            A::PlayResume => {
                self.handle_play_action(PlayControlAction::Play, ctx.world);
            }

            A::OpenProject => self.open_project(),
            A::ShowExternalTools => self.editor.dock_area.show_panel(editor::PanelId::SETTINGS),

            // Poll-only actions: CONSUMED here (no-op) so an editor-bound
            // key never also reaches the inner game — the viewport polling
            // is their authoritative handler.
            A::Pan
            | A::FocusSelection
            | A::ResetCamera
            | A::Select
            | A::AddToSelection
            | A::ToggleSelection => {}

            // Peeled off by the caller before dispatch.
            A::TogglePlayPause | A::StopPlay | A::ToggleCameraFollow
            | A::FocusDockTabs | A::ActivateDockTab | A::DockTabMenu => {}
        }
    }

    /// Undo the top entry and name it on the status bar ("Undo: Delete
    /// Entity") — Edit → Undo and Ctrl+Z share this, so both report it. While the
    /// Conductor panel holds the keyboard the focused document is the song.
    pub(super) fn undo_with_feedback(&mut self, world: &mut ecs::World) {
        if self.conductor_holds_focus() {
            return self.undo_song_with_feedback();
        }
        if let Some(message) = self.play_boundary_refusal("Undo") {
            self.editor.status_bar.show_message(message);
            return;
        }
        if let Some(name) = self.command_history.undo_name() {
            self.editor.status_bar.show_message(format!("Undo: {name}"));
        }
        if self.command_history.undo(world) {
            self.apply_selection_restore();
        }
    }

    /// The line to show when `verb` is blocked by the Play boundary rather
    /// than by an empty stack — undoing past it would rewrite the authored
    /// scene while a simulation still holds the world.
    fn play_boundary_refusal(&self, verb: &str) -> Option<String> {
        let blocked = match verb {
            "Undo" => !self.command_history.can_undo(),
            _ => !self.command_history.can_redo(),
        };
        (self.command_history.in_session() && blocked)
            .then(|| format!("{verb} stops at the Play boundary — Stop first"))
    }

    /// Redo counterpart of [`Self::undo_with_feedback`].
    pub(super) fn redo_with_feedback(&mut self, world: &mut ecs::World) {
        if self.conductor_holds_focus() {
            return self.redo_song_with_feedback();
        }
        if let Some(message) = self.play_boundary_refusal("Redo") {
            self.editor.status_bar.show_message(message);
            return;
        }
        if let Some(name) = self.command_history.redo_name() {
            self.editor.status_bar.show_message(format!("Redo: {name}"));
        }
        if self.command_history.redo(world) {
            self.apply_selection_restore();
        }
    }

    /// Escape: cancel the most specific live thing, exactly one per press —
    /// the colour editor, else a gizmo drag, else a marquee, else the selection. The toolbar's open
    /// overflow menu is closed before this, in [`Self::route_editor_key`],
    /// because it must close while Playing too and Playing never reaches here.
    pub(super) fn cancel_cascade(&mut self, world: &mut ecs::World) {
        if self.editor.inspector_state.close_color_editor() {
            return;
        }
        if self.cancel_gizmo_drag(world) {
            return;
        }
        // Pending sub-threshold presses cancel too — Escape must suppress
        // the click that press would otherwise become on release.
        if self.editor.viewport_input.has_pending_marquee() {
            self.editor.viewport_input.cancel_marquee();
            return;
        }
        if !self.editor.selection.is_empty() {
            self.editor.selection.clear();
        }
    }

    /// Arrow-key nudge: move every selection root by one world unit (ten
    /// with Shift), as a merging `NudgeCommand` — OS key-repeat machine-guns
    /// `on_key_pressed`, and the merge plus the `break_merge` seal on key
    /// release turns a held arrow into ONE undo entry.
    pub(super) fn nudge_selection(&mut self, world: &mut ecs::World, direction: Vec2, shift: bool) {
        if self.gizmo_drag.is_some() {
            return;
        }
        let step = if shift { 10.0 } else { 1.0 };
        let delta = direction * step;
        let mut moves = Vec::new();
        for id in entity_ops::selection_roots(world, &self.editor.selection) {
            if let Some(transform) = world.get_mut::<common::Transform2D>(id) {
                let old = transform.position;
                transform.position += delta;
                moves.push((id, old, transform.position));
            }
        }
        if !moves.is_empty() {
            self.command_history
                .try_merge_or_push(Box::new(editor::commands::NudgeCommand::new(moves)));
        }
    }
}
