//! Immediate-mode UI context managing frame lifecycle, layout, and widget interactions.

mod cursor;
mod scale;
mod edit_field;
mod text;
mod text_input;
mod tooltip;
mod whole_label;
mod widgets;

pub use cursor::CursorIcon;
pub use text_input::{FloatFieldOpts, FloatInputResult};

#[cfg(test)]
mod scrub_tests;
#[cfg(test)]
mod long_value_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tooltip_tests;
#[cfg(test)]
mod traversal_tests;
#[cfg(test)]
mod scale_tests;

use glam::Vec2;
use input::InputHandler;

/// Text alignment within a bounding box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextAlign {
    /// Align text to the left edge
    #[default]
    Left,
    /// Center text horizontally
    Center,
    /// Align text to the right edge
    Right,
}

use crate::{
    DrawList, FontError, FontHandle, FontManager, InteractionManager, InteractionResult,
    Rect, Theme, UiLayer, WidgetId,
};

use tooltip::TooltipState;
use whole_label::WholeLabel;

/// The main UI context for immediate-mode UI rendering.
///
/// # Example
/// ```
/// # use ui::{UIContext, Rect};
/// # use glam::Vec2;
/// # use input::InputHandler;
/// let mut ui = UIContext::new();
/// # let input_handler = InputHandler::new();
///
/// // In your update loop:
/// ui.begin_frame(&input_handler, Vec2::new(800.0, 600.0));
///
/// if ui.button("my_button", "Click Me!", Rect::new(10.0, 10.0, 100.0, 30.0)) {
///     println!("Button clicked!");
/// }
///
/// ui.end_frame();
///
/// // Get draw commands for rendering
/// let commands = ui.draw_list().commands();
/// # assert!(!commands.is_empty());
/// ```
pub struct UIContext {
    /// Interaction manager for widget state tracking
    interaction: InteractionManager,
    /// Draw list for collecting render commands
    draw_list: DrawList,
    /// Current theme
    theme: Theme,
    pixels_per_point: f32,
    /// Physical window size supplied by the host
    window_size: Vec2,
    /// Font manager for text rendering
    font_manager: FontManager,
    /// Widgets that committed an edit gesture this frame (typed commit or
    /// scrub release/cancel), keyed by widget ID and cleared each frame start.
    edit_commits: Vec<WidgetId>,
    /// The one hover tooltip this frame may raise
    tooltip_state: TooltipState,
    /// The pointer shape this frame's widgets asked for
    requested_cursor: CursorIcon,
    /// Labels to take back at the frame's end if an overlay cut them
    whole_labels: Vec<WholeLabel>,
    /// Only the frontmost menu may describe its selection to the host.
    menu_selection: (UiLayer, String),
    /// Lowest layer allowed to publish a focused control this frame (raised on modal open).
    focus_modal_floor: UiLayer,
    /// Frontmost focused canvas-drawn control reported this frame.
    focused_control: (UiLayer, Option<crate::FocusedControl>),
    /// Incremented whenever `set_focused_control` accepts a new snapshot.
    focused_control_generation: u32,
    /// Status-bar and transient control-state messages queued for assistive technology this frame.
    status_announcements: Vec<crate::StatusAnnouncement>,
}

impl Default for UIContext {
    fn default() -> Self {
        Self::new()
    }
}

impl UIContext {
    /// Create a new UI context with default theme.
    pub fn new() -> Self {
        Self {
            interaction: InteractionManager::new(),
            draw_list: DrawList::new(),
            edit_commits: Vec::new(),
            tooltip_state: TooltipState::default(),
            requested_cursor: CursorIcon::Default,
            whole_labels: Vec::new(),
            menu_selection: (UiLayer::Content, String::new()),
            focus_modal_floor: UiLayer::Content,
            focused_control: (UiLayer::Content, None),
            focused_control_generation: 0,
            status_announcements: Vec::new(),
            theme: Theme::default(),
            pixels_per_point: 1.0,
            window_size: Vec2::new(800.0, 600.0),
            font_manager: FontManager::new(),
        }
    }

    // ================== Font Methods ==================

    /// Load a font from file bytes.
    pub fn load_font(&mut self, font_data: &[u8]) -> Result<FontHandle, FontError> {
        self.font_manager.load_font(font_data)
    }

    /// Load a font from a file path.
    pub fn load_font_file(&mut self, path: &str) -> Result<FontHandle, FontError> {
        self.font_manager.load_font_file(path)
    }

    /// Get the default font handle.
    pub fn default_font(&self) -> Option<FontHandle> {
        self.font_manager.default_font()
    }

    /// Set the default font.
    pub fn set_default_font(&mut self, handle: FontHandle) {
        self.font_manager.set_default_font(handle);
    }

    // ================== Frame Lifecycle ==================

    /// Begin a new frame from physical host input and a physical window size.
    ///
    /// Key repeat paces off an assumed 60 FPS frame delta; prefer
    /// [`Self::begin_frame_dt`] when a real delta time is available.
    pub fn begin_frame(&mut self, input: &InputHandler, window_size: Vec2) {
        self.interaction.begin_frame(input);
        self.reset_frame(window_size);
    }

    /// Begin from physical host input and window size with a frame delta (seconds). The delta
    /// paces held-key repeat in text inputs.
    pub fn begin_frame_dt(&mut self, input: &InputHandler, window_size: Vec2, dt: f32) {
        self.interaction.begin_frame_dt(input, dt);
        self.reset_frame(window_size);
    }

    fn reset_frame(&mut self, window_size: Vec2) {
        self.draw_list.clear();
        self.whole_labels.clear();
        self.edit_commits.clear();
        self.window_size = window_size;
        self.requested_cursor = CursorIcon::Default;
        self.menu_selection.0 = UiLayer::Content;
        self.menu_selection.1.clear();
        self.focus_modal_floor = UiLayer::Content;
        self.focused_control = (UiLayer::Content, None);
        self.status_announcements.clear();
    }

    /// Record the visible selection for the host's accessibility adapter.
    pub fn set_menu_selection(&mut self, title: &str, item: &str) {
        let layer = self.draw_list.current_layer();
        let (front, label) = &mut self.menu_selection;
        if layer < *front {
            return;
        }
        *front = layer;
        label.clear();
        if !title.is_empty() {
            label.push_str(title);
            label.push_str(". ");
        }
        label.push_str(item);
    }

    /// Empty when no menu has a selection or a modal covers it.
    pub fn menu_selection(&self) -> &str {
        &self.menu_selection.1
    }

    /// Record the currently focused canvas-drawn control for assistive technology.
    /// Rejects controls below an open modal floor and preserves higher-layer controls.
    pub fn set_focused_control(&mut self, control: crate::FocusedControl) {
        let layer = self.draw_list.current_layer();
        if layer < self.focus_modal_floor || layer < self.focused_control.0 {
            return;
        }
        self.focused_control = (layer, Some(control));
        self.focused_control_generation = self.focused_control_generation.wrapping_add(1);
    }

    /// Monotonic counter incremented each time a focused control snapshot is accepted.
    pub fn focused_control_generation(&self) -> u32 { self.focused_control_generation }

    /// The frontmost focused canvas-drawn control reported this frame, if any.
    pub fn focused_control(&self) -> Option<&crate::FocusedControl> { self.focused_control.1.as_ref() }

    /// Mutable access to the current focused control so a container (such as the
    /// inspector) can attach section context to a child field's report.
    pub fn focused_control_mut(&mut self) -> Option<&mut crate::FocusedControl> { self.focused_control.1.as_mut() }

    /// Clear any reported focused control for this frame.
    pub fn clear_focused_control(&mut self) { self.focused_control.1 = None; }

    /// Live edit buffer for `id` when it currently holds text focus.
    pub fn focused_edit_text(&self, id: impl Into<WidgetId>) -> Option<&str> { self.interaction.focused_edit_text(id.into()) }

    /// Queue a status or control-state announcement for assistive technology this frame.
    pub fn push_status_announcement(&mut self, announcement: crate::StatusAnnouncement) {
        if !announcement.text.is_empty() {
            self.status_announcements.push(announcement);
        }
    }

    /// Status announcements queued during this frame, in emission order.
    pub fn status_announcements(&self) -> &[crate::StatusAnnouncement] {
        &self.status_announcements
    }

    /// End the frame. Call this after all UI elements have been created.
    pub fn end_frame(&mut self) {
        // Before the flush: the tooltip is raised by the widgets drawn this
        // frame, not at the call, so it lands on its own layer whatever the
        // ordering of the frame's begin/end overlay scopes was.
        self.end_frame_tooltip();
        self.drop_cut_labels();
        // Elevated layers (popups, modals, drag ghosts) flush after the
        // content stream so they physically escape any panel clip pairs.
        self.draw_list.flush_layers();
        self.interaction.end_frame();
    }

    /// Get the draw list containing all render commands.
    pub fn draw_list(&self) -> &DrawList {
        &self.draw_list
    }

    /// Get the current theme.
    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    /// Set a new theme.
    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
    }

    /// Get the window size in points.
    pub fn window_size(&self) -> Vec2 {
        self.to_points(self.window_size)
    }

    /// Get the current mouse position in points, including its last position
    /// during a drag or after the cursor leaves the window.
    pub fn mouse_pos(&self) -> Vec2 {
        self.to_points(self.interaction.mouse_pos())
    }

    /// Whether the cursor is currently inside the window.
    pub fn cursor_inside_window(&self) -> bool {
        self.interaction.input().mouse_inside_window
    }

    /// Whether the cursor is inside the window and over `bounds`, in points.
    /// Press/release and drag logic that needs the last position uses
    /// [`Self::mouse_pos`] instead.
    pub fn is_pointer_over(&self, bounds: Rect) -> bool {
        self.cursor_inside_window()
            && self.to_physical(bounds).contains(self.interaction.mouse_pos())
    }

    /// Whether the left mouse button was pressed this frame.
    pub fn mouse_just_pressed(&self) -> bool {
        self.interaction.input().mouse_just_pressed
    }

    /// Whether a key that commits a focused field — Enter, the numpad's Enter or Tab —
    /// was pressed this frame, so a walk can tell a keyboard commit from a press away.
    pub fn commit_key_pressed(&self) -> bool {
        let input = self.interaction.input();
        input.enter_pressed || input.tab_pressed
    }

    /// Queue a Tab into the first or last editable field of a region drawn
    /// in the last frame. The host supplies the direction from the key event.
    pub fn enter_field_region(&mut self, region: WidgetId, backwards: bool) -> bool {
        self.interaction.field_traversal.enter(region, backwards)
    }

    /// Drop a pending entry or traversal for a region the host replaced.
    pub fn leave_field_region(&mut self, region: WidgetId) {
        self.interaction.field_traversal.leave(region);
    }

    /// Give an editable field walk its own Tab order and visibility bounds.
    /// Returns the pending field's current bounds so the owner can reveal it.
    pub fn with_field_viewport<Result>(
        &mut self,
        region: WidgetId,
        bounds: Rect,
        draw: impl FnOnce(&mut Self) -> Result,
    ) -> (Result, Option<Rect>) {
        let viewport = crate::interaction::FieldViewport { id: region, bounds };
        let previous = self.interaction.field_traversal.viewport.replace(viewport);
        let result = draw(self);
        self.interaction.field_traversal.viewport = previous;
        (result, self.interaction.field_traversal.pending_bounds(viewport))
    }

    /// The widget holding keyboard focus as this frame stands: a walk that draws its
    /// fields in order reads it once at its start, since a field drawn earlier may take
    /// the focus a field drawn later still has to commit on.
    pub fn focused_widget(&self) -> Option<WidgetId> {
        self.interaction.focused_widget()
    }

    /// Whether the right mouse button was pressed this frame: the press that opens a
    /// context menu. A focused edit field commits on it outside its bounds, and a pending
    /// Tab traversal is dropped by it, as on a left press; no other widget reacts to it, so
    /// a caller tests its own bounds and
    /// [`Self::is_input_blocked_at`].
    pub fn mouse_right_just_pressed(&self) -> bool {
        self.interaction.input().mouse_right_just_pressed
    }

    /// Whether the left mouse button is currently held down.
    pub fn mouse_down(&self) -> bool {
        self.interaction.input().mouse_down
    }

    /// Whether the left mouse button was released this frame.
    pub fn mouse_just_released(&self) -> bool {
        self.interaction.input().mouse_just_released
    }

    /// Mouse wheel notches for this frame, independent of the UI scale.
    pub fn scroll_delta(&self) -> f32 {
        self.interaction.input().scroll_delta
    }

    /// Temporarily clear mouse button and wheel state on the UI context (for
    /// example while running an inner game whose pointer gesture belongs to
    /// editor chrome), returning the saved snapshot for [`Self::restore_mouse_input`].
    pub fn mask_mouse_input(&mut self) -> crate::input_state::MaskedMouseInput {
        self.interaction.mask_mouse()
    }

    /// Restore mouse button and wheel state saved by [`Self::mask_mouse_input`].
    pub fn restore_mouse_input(&mut self, saved: crate::input_state::MaskedMouseInput) {
        self.interaction.restore_mouse(saved);
    }

    /// Temporarily clear UI keyboard input, text focus, and Tab-traversal
    /// participation for a scoped pass, returning the saved snapshot for
    /// [`Self::restore_keyboard_input`].
    pub fn mask_keyboard_input(
        &mut self,
    ) -> (crate::input_state::MaskedKeyboardInput, Option<WidgetId>, bool) {
        self.interaction.mask_keyboard()
    }

    /// Restore UI keyboard state, text focus, and traversal suspension saved by
    /// [`Self::mask_keyboard_input`].
    pub fn restore_keyboard_input(
        &mut self,
        saved: (crate::input_state::MaskedKeyboardInput, Option<WidgetId>, bool),
    ) {
        self.interaction.restore_keyboard(saved);
    }

    /// Number of fields registered so far this frame for Tab traversal.
    pub fn current_traversal_count(&self) -> usize {
        self.interaction.current_traversal_count()
    }

    /// Remove the first `count` fields registered this frame from Tab traversal.
    pub fn discard_traversal_prefix(&mut self, count: usize) {
        self.interaction.discard_traversal_prefix(count);
    }

    /// Whether a widget (e.g. a text input being edited) currently has
    /// keyboard focus, OR a Tab/Shift-Tab commit has handed focus onward to
    /// a field that is still reachable soon (not sitting behind an overlay,
    /// which can hold it pending indefinitely — see
    /// `InteractionManager::wants_keyboard` for why that case is excluded).
    /// Hosts should suppress their own keyboard shortcuts while this returns
    /// `true` — a commit clears the committing field's focus before the
    /// destination claims its own, and a host that only checked live focus
    /// would have a one-frame gap where Delete or Ctrl+Z reaches the scene
    /// instead of the field mid-traversal.
    pub fn wants_keyboard(&self) -> bool {
        self.interaction.wants_keyboard()
    }

    /// Whether a widget owns the current mouse gesture — true from the press
    /// that landed on a widget through the release frame. Raw-input consumers
    /// (e.g. viewport picking) should not act on mouse clicks while this
    /// returns `true`, or a click on chrome falls through to what's beneath.
    pub fn wants_mouse(&self) -> bool {
        self.interaction.wants_mouse()
    }

    /// Whether the given widget currently has keyboard focus.
    pub fn is_focused(&self, id: impl Into<WidgetId>) -> bool {
        self.interaction.is_focused(id.into())
    }

    /// Whether the given widget currently holds an active drag-scrub gesture.
    pub fn is_scrubbing(&self, id: impl Into<WidgetId>) -> bool {
        self.interaction.is_scrubbing(id.into())
    }

    /// Cancel every stored scrub gesture across widgets so a document or
    /// selection switch cannot resume an older target's drag under the same ID.
    pub fn cancel_active_scrubs(&mut self) {
        self.interaction.cancel_active_scrubs();
    }

    /// End pointer ownership and scrubs, leaving keyboard focus and displayed values intact.
    pub fn cancel_mouse_gesture(&mut self) {
        self.interaction.cancel_mouse_gesture();
    }

    /// Cancel an active scrub on Escape for `id` even if its row was not
    /// drawn this frame, recording the commit boundary and returning its start value.
    pub fn cancel_scrub_on_escape(&mut self, id: impl Into<WidgetId>) -> Option<f32> {
        let id = id.into();
        let start_value = self.interaction.cancel_scrub_on_escape(id)?;
        self.note_edit_commit(id);
        Some(start_value)
    }

    /// Widget IDs recorded as committing an edit gesture so far this frame.
    pub fn edit_commits(&self) -> &[WidgetId] {
        &self.edit_commits
    }

    /// Consume and return whether `id` committed an edit gesture this frame.
    pub fn take_edit_commit_for(&mut self, id: impl Into<WidgetId>) -> bool {
        let id = id.into();
        if let Some(index) = self.edit_commits.iter().position(|entry| *entry == id) {
            self.edit_commits.remove(index);
            true
        } else {
            false
        }
    }

    /// Consume any edit commits recorded at or after `start_index`, returning
    /// whether any existed while preserving earlier commits from other hosts.
    pub fn take_edit_commits_since(&mut self, start_index: usize) -> bool {
        if start_index < self.edit_commits.len() {
            self.edit_commits.truncate(start_index);
            true
        } else {
            false
        }
    }

    /// Mark that widget `id` committed an edit gesture this frame. A text or scrub field says so
    /// itself; a host says it for a button whose click is an edit of its own.
    pub fn note_edit_commit(&mut self, id: impl Into<WidgetId>) {
        let id = id.into();
        if !self.edit_commits.contains(&id) {
            self.edit_commits.push(id);
        }
    }

    /// Drop keyboard focus from whatever text input holds it. A modal
    /// dialog calls this while it is up: the focused field must neither
    /// swallow the modal's keys nor keep receiving typed characters
    /// underneath it.
    pub fn clear_text_focus(&mut self) {
        self.interaction.clear_focus();
        self.interaction.field_traversal.schedule(None);
    }

    /// Programmatically focus a text input before it is next rendered,
    /// seeding its edit buffer with `initial` fully selected — typing
    /// replaces it, exactly as if the user had clicked the field. Lets hosts
    /// open an inline edit from a shortcut (e.g. F2 rename) instead of
    /// requiring a click. Also cancels a pending Tab/Shift-Tab traversal: a
    /// host that assigns focus explicitly is asserting where the keyboard
    /// goes, and a traversal that resolves later — once whatever is blocking
    /// it closes — must not then steal focus back from this field.
    pub fn focus_text_input(&mut self, id: impl Into<WidgetId>, initial: &str) {
        let id = id.into();
        self.interaction.field_traversal.schedule(None);
        self.interaction.set_focus(id);
        let state = self.interaction.get_state(id);
        state.edit.set_text_select_all(initial);
        state.edit_buffer_untouched = false;
    }

    // ================== Overlays ==================

    /// Begin an overlay (dropdown menu, popup) over `blocking_rect`.
    ///
    /// Until [`end_overlay`](Self::end_overlay):
    /// - draw commands go to a higher depth band so they render on top of
    ///   all base UI regardless of submission order, and
    /// - `interact()` calls stay live while widgets *outside* the overlay
    ///   become inert whenever the mouse is inside `blocking_rect` (for the
    ///   rest of the frame), so clicks don't pass through the overlay. A
    ///   later overlay on a LOWER layer is not exempt: a modal's scrim
    ///   reaches into a Floating dropdown or a PanelChrome strip opened
    ///   after it, while a scope on the same layer or above stays live.
    pub fn begin_overlay(&mut self, blocking_rect: Rect) {
        self.begin_overlay_in(UiLayer::Floating, blocking_rect);
    }

    /// [`begin_overlay`](Self::begin_overlay) into an explicit [`UiLayer`]
    /// band — a drag ghost belongs in [`UiLayer::DragGhost`] so it rides
    /// above an open dropdown, a modal in [`UiLayer::Modal`].
    ///
    /// Do not NEST overlay scopes: blocking rects accumulate for the
    /// whole frame (never popped, by design) and the interaction scope is
    /// a flag, not a stack — an inner `end_overlay` would already mark
    /// widgets between the scopes as outside-the-overlay. Draw sequential
    /// overlays back-to-back instead.
    pub fn begin_overlay_in(&mut self, layer: UiLayer, blocking_rect: Rect) {
        if layer == UiLayer::Modal {
            self.menu_selection.0 = layer;
            self.menu_selection.1.clear();
            self.focus_modal_floor = layer;
            self.focused_control = (layer, None);
        }
        self.draw_list.push_layer(layer);
        self.interaction.push_blocking_rect(self.to_physical(blocking_rect), layer);
        self.interaction.set_overlay_scope(Some(layer));
    }

    /// End the current overlay, returning to the base depth band and
    /// re-enabling input blocking for subsequent widgets.
    pub fn end_overlay(&mut self) {
        self.draw_list.pop_layer();
        self.interaction.set_overlay_scope(None);
    }

    /// Whether mouse input at `pos` is swallowed by an open overlay
    /// (dropdown/popup). Raw-input consumers (e.g. viewport picking) should
    /// check this before acting on mouse events.
    pub fn is_input_blocked_at(&self, pos: Vec2) -> bool {
        self.interaction.is_blocked_at(pos * self.pixels_per_point)
    }

    /// Whether mouse input at `pos` is swallowed by an overlay on a layer
    /// strictly above `layer`. Overlays that perform their own hit-testing
    /// (such as `Modal` menus) use this so they neither self-block nor get
    /// blocked by lower `Floating` scrims, while still yielding to anything
    /// drawn above them.
    pub fn is_blocked_above(&self, layer: UiLayer, pos: Vec2) -> bool {
        self.interaction
            .is_blocked_for_scope(Some(layer), pos * self.pixels_per_point)
    }

    // ================== Custom Widget Hooks ==================

    /// Get raw interaction result for custom widgets.
    pub fn interact(&mut self, id: impl Into<WidgetId>, bounds: Rect, enabled: bool) -> InteractionResult {
        self.interaction.interact(id.into(), self.to_physical(bounds), enabled)
    }
}
