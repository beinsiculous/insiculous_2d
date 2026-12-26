# UI Crate — Agent Context

Immediate-mode UI framework with fontdue text rendering. The dual glyph cache is intentional: `ui` caches rasterized bitmaps (`font/glyph_cache.rs`) to avoid re-rasterization, while `engine_core` caches GPU textures (`glyph_texture_cache.rs`) to avoid re-uploads.

`UIContext` accepts layout positions, rectangles, font sizes and scalar lengths in **points**.
`set_pixels_per_point` converts at the boundary; host input and the `begin_frame*` window size
are physical, retained interaction/clip/tooltip geometry and the draw list are physical, and
`mouse_pos`, `window_size` and `measure_text*` return points. Text rasterizes at size × scale,
measurement rounds physical dimensions up before dividing, and wheel deltas stay in notches.
A scale may change mid-frame without moving earlier hit regions; a tooltip remembers the scale
of its offer. Theme metrics remain points. Widget internals draw through the same boundary.

Use `UIContext::image_region_rotated` for an atlas image turned in quarter turns.
Pass its **final** bounds in points and its original texture region. Both the clip
test and the renderer use the turned footprint. The `rotation` field on
`DrawCommand::Image` is required for direct construction. The existing image
helpers select `ImageRotation::Upright`.

## Pattern
```rust
ui.begin_frame(&input, window_size);
ui.panel(rect);
ui.label("text", pos);
if ui.button("id", "label", rect) { /* clicked */ }
let val = ui.slider("id", current, rect);
ui.end_frame(); // collects draw commands
```

## File Map
- `UIContext::set_menu_selection` records the current visible choice for accessibility. Read `menu_selection()` at frame end. Both frame entry points and an opening modal clear the selection. Lower layers cannot replace a modal choice.
- `UIContext::set_focused_control` and `push_status_announcement` expose canvas-drawn controls (`FocusedControl` with panel, full name, `AccessibleRole`, live value, and states) and ordered `StatusAnnouncement`s under the same per-frame reset and modal-floor arbitration.
- `context/` — `UIContext` frame lifecycle, widgets (button, slider, checkbox), edit fields (drag-scrub with 4px click threshold, Up/Down nudge, soft vs hard ranges, Tab/Shift-Tab traversal between the fields registered this frame — `InteractionManager` keeps the frame's registration order and a commit schedules the neighbour the next frame claims), the hover tooltip (`tooltip.rs` — `UIContext::tooltip(anchor, text)` takes a widget's rect and one sentence; the panel is drawn from `end_frame` on `UiLayer::Tooltip` once the pointer has rested for `TOOLTIP_DELAY`; the frame's anchor is settled at `end_frame` against the frame's complete blocking regions — a widget the pointer is not on claims nothing, of live nested widgets the smallest wins, and a button down, held or clicked inside one frame, keeps the panel down; long text wraps inside the window, and a cursor exit drops the panel), and the pointer shape (`cursor.rs` — `CursorIcon` with `request_cursor`/`requested_cursor`, reset each `begin_frame`; the host maps it to the platform's), and labels shown whole or not at all (`whole_label.rs`).
- `font/` — `FontManager` loading and measurement; `GlyphCache` stores rasterized bitmaps as `Arc<[u8]>`.
- `draw/` — `DrawCommand` and `DrawList` with `UiLayer` z-bands; elevated layers flush after Content at `end_frame` so popups escape panel clipping.
- `interaction/` — widget state and persistent focus (`UIContext::focused_widget` reads the holder, `commit_key_pressed` whether Enter or Tab is down this frame — a walk drawing fields in order reads the focus once at its start, since an earlier field's click takes it before a later field commits); `wants_mouse()` indicates a widget owns the current press→release gesture. Blocking regions carry the `UiLayer` that claimed them: a widget in an overlay scope is inert only under a region from a higher layer, so a modal's scrim reaches a strip or a dropdown opened after it while a dropdown over the strip stays live. Every gesture consults `is_blocked_for_scope`, the tooltip's eligibility and the float scrub's arming press included — a gesture that reads raw mouse state must run that test itself on the press, and only on the press: an armed gesture is the field's until release or Escape, whatever opens over it meanwhile (a modal from a keyboard chord mid-drag included — undo covers that; cutting the gesture short was the worse trade). A widget's state is pruned the frame it goes unseen, so a gesture cannot outlive its widget.
- `interaction/traversal.rs` — last-frame Tab order and pending focus. A host can give its fields a viewport and their own order, enter it from either edge, and reveal its pending field before focus lands.
- `input_state.rs` — per-frame `InputState` snapshot and `KeyRepeat` (dt-driven hold repeat). The right button's press is `mouse_right_just_pressed` (`UIContext::mouse_right_just_pressed`), the press a context menu opens on; a focused edit field commits on it outside its bounds and a pending Tab traversal is dropped by it, as on a left press; no other widget reacts to it — a caller tests its own bounds or its interaction's `Hovered` state — and every other mouse field is the left button's. Cursor presence reaches `UIContext::cursor_inside_window` and the scale-aware `is_pointer_over` hover helper; `mouse_pos` deliberately retains the last position for clicks and drags.

## Pitfalls and their guard tests
| Pitfall | Guard Test |
|---|---|
| Scaled rectangles, clips and scalar strokes must cross the boundary exactly once | `src/context/scale_tests.rs points_become_physical_rects_clips_and_strokes` |
| Fonts must rasterize at their physical size and long labels must round up before returning points | `src/context/scale_tests.rs a_scaled_label_rasterizes_at_the_physical_font_size` `src/context/scale_tests.rs a_long_label_measures_in_points_and_covers_its_physical_advance` |
| A physical pointer must hit the scaled button, and a scale-1 game must still respect editor blocking regions | `src/context/scale_tests.rs a_points_button_only_clicks_at_its_scaled_physical_position` `src/context/scale_tests.rs a_physical_game_pointer_is_blocked_by_scaled_editor_chrome` |
| End-of-frame tooltips must use the scale of their anchor even after the game changes it | `src/context/scale_tests.rs a_tooltip_keeps_its_offered_scale_when_the_frame_ends_at_another_scale` |
| Text fields must scrub in points and draw inside their scaled box | `src/context/scale_tests.rs a_scaled_field_scrubs_by_points_and_places_its_text_inside_its_box` |
| UI text y = baseline in `label_styled`; text inside a box must use `label_in_bounds_styled` to center via font metrics | `src/context/tests.rs test_label_in_bounds_styled_keeps_glyphs_inside_bounds_at_every_alignment` |
| An elevated `UiLayer` (Floating/Modal) must physically escape a Content-layer clip pair | `src/draw/tests.rs test_elevated_layer_escapes_content_clip_pair` |
| The release frame of a click is NOT `WidgetState::Active`, so consumers must gate on `wants_mouse` rather than widget state | `src/interaction/tests.rs test_wants_mouse_holds_from_widget_press_through_release_frame` |
| An overlay scope opened after a modal, on a lower band, must not escape the modal's scrim (the toolbar strip's Play behind the Stop dialog) | `src/interaction/tests.rs test_a_higher_layers_blocking_region_reaches_into_a_lower_overlay_scope` |
| A gesture that reads raw mouse state rather than the interaction result — the float scrub — must run the blocking test on its arming press, or a numeric row under a modal popup scrubs when the popup's own field is dragged; and only on the press, or the toolbar strip's chrome rect cuts a live inspector scrub short | `src/context/scrub_tests.rs test_a_float_field_under_a_modal_popup_neither_arms_nor_scrubs`, `test_an_armed_scrub_survives_the_pointer_crossing_a_chrome_scope` |
| A field inside a floating overlay can scrub while a field covered by it stays inert | `src/context/scrub_tests.rs test_a_floating_overlay_scrubs_its_own_field_without_editing_the_field_beneath_it` |
| A focused edit field commits on a press of either button outside it: on the left one only, a right press that opened a context menu left the field holding the keys the menu answers, and Enter committed the field instead of choosing. The same press must win over an arrow on its frame (the nudge returned before the commit) and over a pending Tab traversal (its target took focus and committed its seeded value in that one frame) | `src/context/tests.rs test_a_right_press_outside_a_focused_field_commits_it_and_releases_the_keyboard`, `src/context/scrub_tests.rs test_an_arrow_on_the_frame_of_a_right_press_outside_commits_the_field_instead_of_nudging_it`, `src/context/traversal_tests.rs test_a_right_press_discards_a_pending_traversal_as_a_left_press_does` |
| A Tab or Shift-Tab commit must hand focus to the neighbouring field on a LATER frame than the one that commits, never on the committing frame: a target drawn after the committing field matched the pending id there and then, entered edit mode, and its own commit branch read the same `tab_pressed` snapshot and re-committed — one physical key press cascaded through every field after the first, each committing its seeded value as a real edit. The `!tab_pressed` guard on the match is the whole mechanism, and it covers forward, backward and wrap uniformly, because `InputState` is one snapshot per frame; reasoning about where the target id came from instead of gating on the snapshot passed review twice and was false for the ordinary top-to-bottom case | `src/context/traversal_tests.rs test_one_tab_press_commits_only_the_focused_field_and_moves_focus_one_step_forward`, `test_shift_tab_from_the_first_field_wraps_to_the_last` |
| A float field's focused buffer is seeded to two decimals, so committing without editing must keep the full-precision fallback rather than re-parsing the display text (otherwise Tab traversal rounds `1.234` to `1.23` and zeroes `0.004`), while explicit typing of the same digits still commits and `hard_clamp` still clamps out-of-invariant values across mouse, Tab, and programmatic focus | `src/context/scrub_tests.rs test_float_focus_and_leave_untouched_preserves_full_precision_across_every_commit_path`, `src/context/scrub_tests.rs test_float_explicitly_typing_the_rounded_display_value_still_commits_a_change`, `src/context/scrub_tests.rs test_float_hard_range_untouched_preserves_in_range_precision_and_clamps_out_of_range_on_every_focus_path` |
| Every widget on screen offers its tooltip each frame; only the one the pointer rests on may claim it, or the last widget drawn wipes the anchor the hovered one claimed — and where two nest (a header and its chevron), the frame's anchor is settled once at `end_frame` or the two flip it every frame and the delay never elapses — and settled against the complete regions, or the smaller anchor an overlay opened over wins and nothing shows; a click that begins and ends inside one frame sets the press edge without the held flag | `src/context/tooltip_tests.rs test_only_the_anchor_under_the_pointer_claims_the_frame`, `test_the_innermost_of_two_nested_anchors_is_the_one_the_pointer_rests_on`, `test_an_overlay_opened_after_a_smaller_anchor_it_covers_shows_its_own_tooltip`, `test_a_click_that_begins_and_ends_inside_one_frame_takes_the_tooltip_down` |
| What cuts a label may be drawn after it, and input-blocking regions do not say what is drawn: a dialog claims the whole window for a smaller panel, a tooltip claims nothing. `label_whole_or_absent` judges the opaque fills above the label at `end_frame`, before the flush moves its indices | `src/context/whole_label.rs a_label_is_absent_from_the_very_frame_a_panel_drawn_after_it_cuts_it`, `a_tooltip_across_a_label_removes_it`, `what_is_drawn_beneath_clipped_away_or_dragged_past_a_label_leaves_it` |
| Long tooltip text wraps inside the window without losing characters, and `CursorLeft` drops the panel instead of hovering at its stale position | `src/context/tooltip_tests.rs test_a_tooltip_wider_than_the_window_wraps_to_fit`, `test_cursor_leaving_the_window_clears_the_tooltip` |


## Known Tech Debt
- Tracked on the Studio Board: issue #88 — all Lows: US-layout-only key mapping (JUN-T1b; general text input itself shipped Jul 2026), TextDrawData redundancy (ARCH-003), no layout helpers (JUN-T3), GlyphInfo cache-key duplication (GPP-L8)

## Testing
- `cargo test -p ui` — 0 failed, 0 ignored. `keycode_to_char` covers the US layout: digits and their shifted symbols, A–Z (shift = uppercase), space, and every punctuation key with its shifted symbol (`{`, `}`, `/`, `:`, `"`, `\` among them — a command template's braces and a program's path), the numpad's `+ * /` included. `TextDrawData.font_id` marks which font glyphs came from — downstream glyph caches key on it

## Godot Oracle
- Immediate-mode patterns: Godot doesn't use immediate-mode, but see `scene/gui/control.cpp` for widget lifecycle
- Font rendering: `modules/text_server_advanced/text_server_adv.cpp`
