//! Widget interaction and state management.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use glam::Vec2;
use input::prelude::InputHandler;

use crate::input_state::{InputState, KeyRepeat};
use crate::text_edit::TextEditState;
use crate::{Rect, UiLayer};

mod traversal;
pub(crate) use traversal::FieldViewport;
use traversal::FieldTraversal;

/// Fallback frame delta for [`InteractionManager::begin_frame`] callers that
/// don't thread a real dt (key repeat paces off this).
const DEFAULT_FRAME_DT: f32 = 1.0 / 60.0;

/// Unique identifier for a widget.
/// Can be created from strings, integers, or tuples for hierarchical IDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WidgetId(u64);

impl WidgetId {
    /// Create a widget ID from a hash value.
    pub fn new(id: u64) -> Self {
        Self(id)
    }

    /// Create a widget ID by hashing a string.
    pub fn hashed(s: &str) -> Self {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        s.hash(&mut hasher);
        Self(hasher.finish())
    }

    /// Create a widget ID from a string and index (for lists).
    pub fn from_str_index(s: &str, index: usize) -> Self {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        s.hash(&mut hasher);
        index.hash(&mut hasher);
        Self(hasher.finish())
    }

    /// Get the raw ID value.
    pub fn value(&self) -> u64 {
        self.0
    }
}

impl From<&str> for WidgetId {
    fn from(s: &str) -> Self {
        Self::hashed(s)
    }
}

impl From<(&str, usize)> for WidgetId {
    fn from((s, index): (&str, usize)) -> Self {
        Self::from_str_index(s, index)
    }
}

/// State of a widget in the current frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WidgetState {
    /// Widget is not interacted with
    Normal,
    /// Mouse is hovering over the widget
    Hovered,
    /// Widget is being pressed/dragged
    Active,
    /// Widget is disabled and cannot be interacted with
    Disabled,
}

/// Result of a widget interaction.
#[derive(Debug, Clone, Copy)]
pub struct InteractionResult {
    /// Current state of the widget
    pub state: WidgetState,
    /// True if the widget was clicked (mouse released over it while active)
    pub clicked: bool,
    /// True if the widget is currently being dragged
    pub dragging: bool,
}

impl Default for InteractionResult {
    fn default() -> Self {
        Self {
            state: WidgetState::Normal,
            clicked: false,
            dragging: false,
        }
    }
}

/// Persistent state for widgets that need to track data across frames.
#[derive(Debug, Clone, Default)]
pub struct WidgetPersistentState {
    /// Whether the widget was seen this frame (for garbage collection)
    pub seen_this_frame: bool,
    /// Text-editing state (buffer, cursor, selection) for input widgets
    pub edit: TextEditState,
    /// How far a focused field's text is scrolled left, in points, so its caret stays in
    /// view when the text is longer than the field.
    pub(crate) edit_scroll: f32,
    /// In-flight drag-scrub gesture on a numeric input, if any
    pub scrub: Option<ScrubState>,
    /// Whether the edit buffer still holds the value seeded on focus without
    /// any editing mutation (typed characters, deletion, or arrow nudge).
    /// Cleared on programmatic focus and on any text edit so a float field
    /// whose two-decimal display rounds the underlying value commits untouched
    /// when navigated through without typing.
    pub(crate) edit_buffer_untouched: bool,
}

/// A drag-scrub gesture on a numeric input: armed on press, activated once
/// the pointer travels past the click threshold, cleared on release. Arming
/// re-seeds `press_x`/`start_value`, so stale state can never leak into a
/// later gesture (even across widgets that share an id).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrubState {
    /// Pointer x at the press that armed the gesture.
    pub press_x: f32,
    /// Value at the press — scrub output is `start + dx * step`.
    pub start_value: f32,
    /// Whether the pointer has crossed the click/scrub threshold.
    pub active: bool,
}

/// A region an open overlay claims for the rest of the frame, and the layer
/// it claims it on.
#[derive(Debug, Clone, Copy)]
struct BlockingRegion {
    rect: Rect,
    layer: UiLayer,
}

/// Tracks interaction state for all widgets in the UI.
pub struct InteractionManager {
    /// Currently active widget (being pressed/dragged)
    active_widget: Option<WidgetId>,
    /// Input state snapshot for this frame
    input: InputState,
    /// Persistent state storage for widgets
    persistent_state: HashMap<WidgetId, WidgetPersistentState>,
    /// Widget that had keyboard focus
    focus_widget: Option<WidgetId>,
    /// Regions (an open dropdown, a modal's scrim) that swallow mouse input.
    /// A widget outside any overlay scope is inert under every one of them;
    /// a widget inside a scope is inert only under a region from a higher
    /// layer. Cleared each frame.
    blocking_regions: Vec<BlockingRegion>,
    /// The layer of the overlay scope subsequent interact() calls belong
    /// to, `None` outside any scope. Cleared each frame.
    overlay_scope: Option<UiLayer>,
    /// Hold timers for key repeat (arrows, Backspace, Delete)
    key_repeat: KeyRepeat,
    /// Frame delta of the current frame (seconds). Kept so anything
    /// pacing off wall-clock time — key repeat today, the tooltip's
    /// rest-to-show delay — reads one number.
    frame_dt: f32,
    pub(crate) field_traversal: FieldTraversal,
}

impl Default for InteractionManager {
    fn default() -> Self {
        Self::new()
    }
}

impl InteractionManager {
    /// Create a new interaction manager.
    pub fn new() -> Self {
        Self {
            active_widget: None,
            input: InputState::default(),
            persistent_state: HashMap::new(),
            focus_widget: None,
            blocking_regions: Vec::new(),
            overlay_scope: None,
            key_repeat: KeyRepeat::default(),
            frame_dt: DEFAULT_FRAME_DT,
            field_traversal: FieldTraversal::default(),
        }
    }

    /// Begin a new frame with a default frame delta for key repeat.
    /// Prefer [`Self::begin_frame_dt`] when a real delta time is available.
    pub fn begin_frame(&mut self, input: &InputHandler) {
        self.begin_frame_dt(input, DEFAULT_FRAME_DT);
    }

    /// Begin a new frame, updating input state. `dt` (seconds since the last
    /// frame) paces held-key repeat for text inputs.
    pub fn begin_frame_dt(&mut self, input: &InputHandler, dt: f32) {
        self.input = InputState::from_input_handler_with_repeat(input, &mut self.key_repeat, dt);
        self.frame_dt = dt;

        self.field_traversal.begin_frame(
            self.input.mouse_just_pressed || self.input.mouse_right_just_pressed,
        );

        // Blocking regions are re-registered each frame by whatever overlay is open
        self.blocking_regions.clear();
        self.overlay_scope = None;

        // Don't clear active_widget here - let widgets check for clicks first
        // The active_widget will be cleared in end_frame() after click detection

        // ...unless focus was lost or the release event was missed entirely:
        // not held, not releasing — the gesture is over, and a stuck active
        // widget would block all other widgets and wants_mouse() consumers
        // until the next click.
        if self.input.focus_lost || (!self.input.mouse_down && !self.input.mouse_just_released) {
            self.active_widget = None;
        }

        // Mark all persistent state as not seen
        for state in self.persistent_state.values_mut() {
            state.seen_this_frame = false;
        }
    }

    /// End a frame, cleaning up stale state.
    pub fn end_frame(&mut self) {
        // Clear active widget if mouse was just released (after click detection)
        if self.input.mouse_just_released {
            self.active_widget = None;
        }

        // Focus loss or Escape cancels any live scrub even if the widget did not
        // draw on this frame.
        if self.input.focus_lost || self.input.escape_pressed {
            for state in self.persistent_state.values_mut() {
                state.scrub = None;
            }
        }

        // Garbage collect persistent state for widgets not submitted this frame.
        // Focused text inputs survive so they don't lose their edit buffer if a
        // panel skips a frame, and active scrubs survive while the pointer button
        // remains held so a row scrolled out of view resumes seamlessly.
        let focus = self.focus_widget;
        let keep_scrubs = self.input.mouse_down && !self.input.focus_lost && !self.input.escape_pressed;
        self.persistent_state.retain(|id, state| {
            state.seen_this_frame
                || focus == Some(*id)
                || (keep_scrubs && state.scrub.is_some_and(|scrub| scrub.active))
        });
    }

    /// Get the current input state.
    pub fn input(&self) -> &InputState {
        &self.input
    }

    /// Get the current mouse position.
    pub fn mouse_pos(&self) -> Vec2 {
        self.input.mouse_pos
    }

    /// Seconds since the previous frame, as passed to [`Self::begin_frame_dt`].
    pub(crate) fn frame_dt(&self) -> f32 {
        self.frame_dt
    }

    /// The layer of the overlay scope `interact()` calls currently belong
    /// to, `None` outside any overlay.
    pub(crate) fn overlay_scope(&self) -> Option<UiLayer> {
        self.overlay_scope
    }

    /// Check if a widget has keyboard focus.
    pub fn is_focused(&self, id: WidgetId) -> bool {
        self.focus_widget == Some(id)
    }

    /// Live edit buffer for `id` when it currently holds text focus.
    pub fn focused_edit_text(&self, id: WidgetId) -> Option<&str> {
        (self.focus_widget == Some(id))
            .then(|| self.persistent_state.get(&id).map(|state| state.edit.text.as_str()))
            .flatten()
    }

    /// Whether a widget currently holds an active drag-scrub gesture while the
    /// primary mouse button remains down without focus loss or Escape.
    pub fn is_scrubbing(&self, id: WidgetId) -> bool {
        self.input.mouse_down
            && !self.input.focus_lost
            && !self.input.escape_pressed
            && self
                .persistent_state
                .get(&id)
                .and_then(|state| state.scrub)
                .is_some_and(|scrub| scrub.active)
    }

    /// Cancel every stored scrub state so a replaced document or selection
    /// cannot inherit an in-flight scrub that shares a layout widget ID.
    pub fn cancel_active_scrubs(&mut self) {
        for (&id, state) in &mut self.persistent_state {
            if state.scrub.take().is_some() && self.active_widget == Some(id) {
                self.active_widget = None;
            }
        }
    }

    pub(crate) fn cancel_mouse_gesture(&mut self) {
        self.cancel_active_scrubs();
        self.active_widget = None;
    }

    /// Cancel an active scrub for `id` if Escape was pressed on this frame,
    /// returning its captured `start_value` so an off-screen row can roll back.
    pub fn cancel_scrub_on_escape(&mut self, id: WidgetId) -> Option<f32> {
        if !self.input.escape_pressed {
            return None;
        }
        let state = self.persistent_state.get_mut(&id)?;
        let scrub = state.scrub.take()?;
        if self.active_widget == Some(id) {
            self.active_widget = None;
        }
        scrub.active.then_some(scrub.start_value)
    }

    /// The widget holding keyboard focus, if any.
    pub fn focused_widget(&self) -> Option<WidgetId> {
        self.focus_widget
    }

    /// Check if any widget has keyboard focus (e.g. a text input being edited).
    pub(crate) fn has_focus(&self) -> bool {
        self.focus_widget.is_some()
    }

    /// Whether a host should suppress its own keyboard shortcuts: a widget
    /// has focus, OR a Tab/Shift-Tab commit is mid-traversal to one and it is
    /// currently reachable (not sitting behind an overlay). A target an
    /// overlay blocks is deliberately excluded — it can wait indefinitely
    /// for that overlay to close, and treating "waiting, possibly forever"
    /// the same as "about to land next frame" would swallow every editor
    /// shortcut, play controls included, for as long as the overlay stays
    /// open.
    pub(crate) fn wants_keyboard(&self) -> bool {
        self.has_focus() || self.field_traversal.wants_keyboard()
    }

    /// Whether a widget owns the current mouse gesture: true from the press
    /// that landed on a widget through the release frame (`active_widget` is
    /// cleared in [`Self::end_frame`], after click detection). Raw-input
    /// consumers (e.g. viewport picking) should not treat the mouse as theirs
    /// while this returns `true`.
    pub fn wants_mouse(&self) -> bool {
        self.active_widget.is_some()
    }

    /// Register a region that swallows mouse input, claimed by an overlay on
    /// `layer` (a dropdown on Floating, a modal's scrim on Modal). Widgets
    /// outside any overlay scope are inert under it; widgets inside a scope
    /// are inert under it only when their scope's layer is lower. Cleared
    /// each frame.
    pub fn push_blocking_rect(&mut self, rect: Rect, layer: UiLayer) {
        self.blocking_regions.push(BlockingRegion { rect, layer });
    }

    /// Set the overlay scope subsequent interact() calls belong to: the
    /// layer of the open overlay, or `None` outside any overlay.
    pub fn set_overlay_scope(&mut self, scope: Option<UiLayer>) {
        self.overlay_scope = scope;
    }

    /// Check if mouse input at the given position is swallowed by any
    /// blocking region — the question a raw-input consumer (viewport
    /// picking) asks, which lives outside every scope.
    pub fn is_blocked_at(&self, pos: Vec2) -> bool {
        self.is_blocked_for_scope(None, pos)
    }

    /// Whether a widget in `scope` is inert at `pos`: some region contains
    /// the point, and the widget is outside every scope or the region came
    /// from a higher layer. A scope on its own layer or above a region is
    /// exempt — a dropdown hanging over the toolbar strip stays live — but
    /// a modal's scrim reaches every scope below it, or a Play button drawn
    /// after the dialog would change the session while the dialog still asks.
    ///
    /// The tooltip asks this too, with [`Self::overlay_scope`]: an
    /// affordance that is inert must not raise one.
    pub(crate) fn is_blocked_for_scope(&self, scope: Option<UiLayer>, pos: Vec2) -> bool {
        self.blocking_regions.iter().any(|region| {
            region.rect.contains(pos)
                && match scope {
                    None => true,
                    Some(scope_layer) => region.layer > scope_layer,
                }
        })
    }

    /// Set keyboard focus to a widget.
    pub fn set_focus(&mut self, id: WidgetId) {
        self.focus_widget = Some(id);
    }

    /// Clear keyboard focus.
    pub fn clear_focus(&mut self) {
        self.focus_widget = None;
    }

    /// Get persistent state for a widget, creating default if not present.
    pub fn get_state(&mut self, id: WidgetId) -> &mut WidgetPersistentState {
        let state = self.persistent_state.entry(id).or_default();
        state.seen_this_frame = true;
        state
    }

    /// Get persistent state for a widget if it exists.
    pub fn get_state_if_exists(&self, id: WidgetId) -> Option<&WidgetPersistentState> {
        self.persistent_state.get(&id)
    }

    /// Process interaction for a widget.
    pub fn interact(&mut self, id: WidgetId, bounds: Rect, enabled: bool) -> InteractionResult {
        // Mark state as seen
        self.get_state(id).seen_this_frame = true;

        if !enabled {
            return InteractionResult {
                state: WidgetState::Disabled,
                ..Default::default()
            };
        }

        // A widget under a blocking region it is not exempt from is inert:
        // no hover, no click, no activation. An already-active widget keeps
        // its slot — end_frame clears it on mouse release.
        if self.is_blocked_for_scope(self.overlay_scope, self.input.mouse_pos) {
            return InteractionResult::default();
        }

        let mouse_in_bounds = bounds.contains(self.input.mouse_pos);

        // Check if this widget should become active
        if mouse_in_bounds && self.input.mouse_just_pressed && self.active_widget.is_none() {
            self.active_widget = Some(id);
        }

        // Determine state and interactions
        let is_active = self.active_widget == Some(id);
        let is_hot = self.input.mouse_inside_window && mouse_in_bounds;

        // Click happens when mouse is released while active AND still over the widget
        let clicked = is_active && self.input.mouse_just_released && mouse_in_bounds;

        let state = if is_active && !self.input.mouse_just_released {
            WidgetState::Active
        } else if is_hot {
            WidgetState::Hovered
        } else {
            WidgetState::Normal
        };

        InteractionResult {
            state,
            clicked,
            dragging: is_active && self.input.mouse_down,
        }
    }

    /// Temporarily clear UI mouse button and wheel flags, returning the saved state
    /// to pass back to [`Self::restore_mouse`].
    pub fn mask_mouse(&mut self) -> crate::input_state::MaskedMouseInput {
        self.input.mask_mouse()
    }

    /// Restore UI mouse button and wheel flags saved by [`Self::mask_mouse`].
    pub fn restore_mouse(&mut self, saved: crate::input_state::MaskedMouseInput) {
        self.input.restore_mouse(saved);
    }

    /// Temporarily clear UI keyboard flags, typed characters, widget focus, and
    /// field-traversal participation for a scoped pass, returning the saved state
    /// for [`Self::restore_keyboard`].
    pub fn mask_keyboard(
        &mut self,
    ) -> (crate::input_state::MaskedKeyboardInput, Option<WidgetId>, bool) {
        let keyboard = self.input.mask_keyboard();
        let focus = self.focus_widget.take();
        let prev_suspended = self.field_traversal.set_suspended(true);
        (keyboard, focus, prev_suspended)
    }

    /// Restore UI keyboard flags, widget focus, and traversal suspension saved
    /// by [`Self::mask_keyboard`].
    pub fn restore_keyboard(
        &mut self,
        saved: (crate::input_state::MaskedKeyboardInput, Option<WidgetId>, bool),
    ) {
        self.input.restore_keyboard(saved.0);
        self.focus_widget = saved.1;
        self.field_traversal.set_suspended(saved.2);
    }

    /// Number of fields registered so far in the current frame's Tab traversal.
    pub fn current_traversal_count(&self) -> usize {
        self.field_traversal.current_len()
    }

    /// Discard the first `count` fields registered this frame so fields rendered
    /// before an entering modal cannot remain in the modal's Tab order.
    pub fn discard_traversal_prefix(&mut self, count: usize) {
        self.field_traversal.discard_prefix(count);
    }
}

#[cfg(test)]
mod tests;
