//! Contract tests for the float-input numeric UX: drag-scrub,
//! arrow nudge, soft vs hard ranges on typed commits, the invalid-buffer
//! state, and the display suffix.

use glam::Vec2;
use input::prelude::{KeyCode, MouseButton};

use crate::test_support::{focus_field, frame, idle, move_to, press_at, release, type_key};
use crate::{DrawCommand, FloatFieldOpts, FloatInputResult, Rect, UIContext};

const BOUNDS: Rect = Rect { x: 100.0, y: 100.0, width: 80.0, height: 20.0 };

fn opts() -> FloatFieldOpts {
    FloatFieldOpts::range(-100.0, 100.0)
}

/// The field under test, submitted with `value` and `opts`.
fn field(value: f32, opts: FloatFieldOpts) -> impl FnMut(&mut UIContext) -> FloatInputResult {
    move |ui| ui.float_input("scrub_field", value, opts, BOUNDS)
}

/// Press at the field center: the frame that arms a scrub.
fn press(ui: &mut UIContext, input: &mut input::InputHandler, value: f32) -> FloatInputResult {
    press_at(ui, input, BOUNDS.center(), field(value, opts()))
}

/// Move the held pointer `dx` pixels from the press point.
fn drag(ui: &mut UIContext, input: &mut input::InputHandler, value: f32, dx: f32) -> FloatInputResult {
    move_to(ui, input, BOUNDS.center() + Vec2::new(dx, 0.0), field(value, opts()))
}

/// Focus the field, type `keys`, and commit with Enter.
fn type_and_commit(
    ui: &mut UIContext,
    input: &mut input::InputHandler,
    value: f32,
    opts: FloatFieldOpts,
    keys: &[KeyCode],
) -> FloatInputResult {
    focus_field(ui, input, BOUNDS, field(value, opts));
    for &key in keys {
        type_key(ui, input, key, field(value, opts));
    }
    type_key(ui, input, KeyCode::Enter, field(value, opts))
}

// ================== Drag-scrub ==================

#[test]
fn test_float_scrub_arms_past_the_threshold_scrubs_from_the_press_value_and_commits_on_release() {
    let mut ui = UIContext::new();
    let mut input = input::InputHandler::new();

    let armed = press(&mut ui, &mut input, 5.0);
    assert!(!armed.scrubbing && !armed.changed, "the press frame changes nothing");
    let r = drag(&mut ui, &mut input, 5.0, 10.0);
    assert!(r.scrubbing && r.changed);
    assert_eq!(r.value, 15.0, "step 1.0 → 10px = +10");

    // The host wrote 15.0 back; further travel still scrubs from the START value.
    let r = drag(&mut ui, &mut input, 15.0, 30.0);
    assert_eq!(r.value, 35.0, "scrub output is start_value + dx, not compounding");

    let r = release(&mut ui, &mut input, field(35.0, opts()));
    assert!(r.committed && !r.scrubbing, "release seals the gesture (undo-merge boundary)");
    assert!(!ui.wants_keyboard(), "a scrub must not focus the field");
    assert!(ui.take_edit_commit_for("scrub_field"), "the commit flag reaches the host");

    // A second gesture on the same id re-seeds from ITS press value (a
    // stale press_x/start_value from the last gesture — possibly another
    // entity's field sharing this widget id — can never leak in)...
    press(&mut ui, &mut input, 70.0);
    assert_eq!(drag(&mut ui, &mut input, 70.0, 10.0).value, 80.0);
    // ...and clamps to the soft range.
    assert_eq!(drag(&mut ui, &mut input, 80.0, 50.0).value, 100.0, "scrub clamps at the soft max");
}

#[test]
fn test_float_scrub_sub_threshold_press_is_a_click_that_focuses() {
    let mut ui = UIContext::new();
    let mut input = input::InputHandler::new();

    press(&mut ui, &mut input, 5.0);
    let r = drag(&mut ui, &mut input, 5.0, 2.0); // below the 4px threshold
    assert!(!r.scrubbing && !r.changed, "sub-threshold travel must not scrub");
    assert_eq!(r.value, 5.0);

    let r = release(&mut ui, &mut input, field(5.0, opts()));
    assert!(!r.committed, "a click is not an edit gesture");
    assert!(ui.wants_keyboard(), "the sub-threshold release focuses the field");
}

#[test]
fn test_float_scrub_escape_restores_the_start_value() {
    let mut ui = UIContext::new();
    let mut input = input::InputHandler::new();

    press(&mut ui, &mut input, 5.0);
    assert_eq!(drag(&mut ui, &mut input, 5.0, 30.0).value, 35.0);

    let r = type_key(&mut ui, &mut input, KeyCode::Escape, field(35.0, opts()));
    assert_eq!(r.value, 5.0, "escape restores the pre-scrub value");
    assert!(r.changed && r.committed && !r.scrubbing);
}

#[test]
fn test_ctrl_scrub_snaps_to_whole_steps_even_in_shift_fine_mode() {
    // Ctrl-held scrubbing lands on exact multiples of the step.
    let mut ui = UIContext::new();
    let mut input = input::InputHandler::new();
    input.keyboard_mut().handle_key_press(KeyCode::ControlLeft);

    press(&mut ui, &mut input, 5.0);
    let r = drag(&mut ui, &mut input, 5.0, 4.3); // raw 9.3
    assert!(r.scrubbing);
    assert_eq!(r.value, 9.0, "ctrl snaps to whole steps");

    // Releasing Ctrl mid-scrub resumes smooth values.
    input.keyboard_mut().handle_key_release(KeyCode::ControlLeft);
    let r = drag(&mut ui, &mut input, 9.0, 4.3);
    assert!((r.value - 9.3).abs() < 1e-4, "smooth again without ctrl: {}", r.value);

    // Ctrl beats Shift's ×0.1 fine mode: snap applies to the value the
    // modifiers produced (fine dx of 12.3px → +1.23 → snapped to +1.0).
    let mut ui = UIContext::new();
    let mut input = input::InputHandler::new();
    input.keyboard_mut().handle_key_press(KeyCode::ControlRight); // either Ctrl
    input.keyboard_mut().handle_key_press(KeyCode::ShiftLeft);
    press(&mut ui, &mut input, 5.0);
    assert_eq!(drag(&mut ui, &mut input, 5.0, 12.3).value, 6.0, "ctrl+shift: fine value 6.23 snaps to 6.0");
}

// ================== Arrow nudge ==================

#[test]
fn test_float_arrow_up_down_steps_the_value_and_shift_is_10x() {
    let mut ui = UIContext::new();
    let mut input = input::InputHandler::new();
    let stepped = opts().with_step(0.5);

    focus_field(&mut ui, &mut input, BOUNDS, field(5.0, stepped));

    let r = type_key(&mut ui, &mut input, KeyCode::ArrowUp, field(5.0, stepped));
    assert!(r.changed);
    assert_eq!(r.value, 5.5, "ArrowUp nudges by the step");

    input.keyboard_mut().handle_key_press(KeyCode::ShiftLeft);
    let r = type_key(&mut ui, &mut input, KeyCode::ArrowDown, field(5.5, stepped));
    assert_eq!(r.value, 0.5, "Shift+ArrowDown nudges by 10× the step");
}

#[test]
fn test_an_arrow_on_the_frame_of_a_right_press_outside_commits_the_field_instead_of_nudging_it() {
    let mut ui = UIContext::new();
    let mut input = input::InputHandler::new();
    focus_field(&mut ui, &mut input, BOUNDS, field(5.0, opts()));

    // A held arrow's repeat lands on the frame a right press opens a context menu elsewhere.
    input.update();
    input.keyboard_mut().handle_key_press(KeyCode::ArrowUp);
    input.mouse_mut().update_position(500.0, 400.0);
    input.mouse_mut().handle_button_press(MouseButton::Right);
    let result = frame(&mut ui, &input, field(5.0, opts()));
    assert!(result.committed && !result.changed, "the right press away commits the field untouched");
    assert_eq!(result.value, 5.0, "a field being committed is not nudged");
    assert!(!ui.wants_keyboard(), "the keys go to whatever the right press opened, not the field");
}

// ================== Typed commits ==================

#[test]
fn test_float_typed_commit_soft_range_accepts_and_flags_while_hard_range_clamps_quietly() {
    let mut ui = UIContext::new();
    let mut input = input::InputHandler::new();
    let nines = [KeyCode::Digit9, KeyCode::Digit9];

    // Soft range 0..=10: a typed 99 is ACCEPTED — the audit's "type 1500,
    // get 1000" silent clamp is gone — and reported so the host can warn.
    let soft = type_and_commit(&mut ui, &mut input, 5.0, FloatFieldOpts::range(0.0, 10.0), &nines);
    assert!(soft.committed && soft.changed);
    assert_eq!(soft.value, 99.0, "a soft range must not clamp typed commits");
    assert!(soft.out_of_range, "99 lies outside the soft 0..=10");

    let in_range = type_and_commit(&mut ui, &mut input, 5.0, FloatFieldOpts::range(0.0, 10.0), &[KeyCode::Digit7]);
    assert_eq!(in_range.value, 7.0);
    assert!(!in_range.out_of_range, "in-range commits stay quiet");

    // hard_clamp (color channels): the clamp is the contract, so nothing to warn about.
    let hard = type_and_commit(&mut ui, &mut input, 5.0, FloatFieldOpts::hard(0.0, 10.0), &nines);
    assert_eq!(hard.value, 10.0, "99 must clamp to the max of 10");
    assert!(!hard.out_of_range);
}

#[test]
fn test_float_commit_of_an_unchanged_or_unparsable_buffer_reverts_and_never_flags() {
    let mut ui = UIContext::new();
    let mut input = input::InputHandler::new();
    let soft = FloatFieldOpts::range(0.0, 10.0);

    // A value ALREADY outside the soft range (a scene
    // author's 500 on a 0..=10 field) is not the user's doing — Enter
    // with nothing typed must stay quiet...
    let untouched = type_and_commit(&mut ui, &mut input, 500.0, soft, &[]);
    assert!(untouched.committed && !untouched.changed);
    assert!(!untouched.out_of_range, "no new value was typed");

    // ...and so must a parse failure, which reverts to that value.
    let garbage = type_and_commit(&mut ui, &mut input, 500.0, soft, &[KeyCode::KeyX]);
    assert_eq!(garbage.value, 500.0, "reverted");
    assert!(!garbage.changed && !garbage.out_of_range);
}

#[test]
fn test_float_invalid_buffer_flags_red_and_reverts_on_commit() {
    let mut ui = UIContext::new();
    let mut input = input::InputHandler::new();
    let invalid_border = ui.theme().text_input.border_invalid;

    // Focus, then type a minus over the selected text → "-" alone is not a
    // number: the field flags invalid and draws the red border...
    focus_field(&mut ui, &mut input, BOUNDS, field(5.0, opts()));
    let r = type_key(&mut ui, &mut input, KeyCode::Minus, field(5.0, opts()));
    assert!(r.invalid, "a non-numeric buffer must be flagged");
    assert!(
        ui.draw_list().commands().iter().any(|c| matches!(c, DrawCommand::RectBorder { color, .. } if *color == invalid_border)),
        "the invalid border color is drawn"
    );

    // ...and an Enter commit reverts to the pre-edit value instead of
    // committing garbage or silently keeping half a number.
    let r = type_key(&mut ui, &mut input, KeyCode::Enter, field(5.0, opts()));
    assert!(r.committed);
    assert!(!r.changed, "revert is not a change");
    assert_eq!(r.value, 5.0);
}

#[test]
fn test_float_suffix_renders_but_never_enters_the_buffer() {
    let mut ui = UIContext::new();
    let mut input = input::InputHandler::new();
    let degrees = opts().with_suffix("°");

    frame(&mut ui, &input, field(90.0, degrees));
    let has_suffix = ui.draw_list().commands().iter().any(|c| match c {
        DrawCommand::TextPlaceholder { text, .. } => text == "90.00°",
        DrawCommand::Text { data, .. } => data.text == "90.00°",
        _ => false,
    });
    assert!(has_suffix, "the display shows the suffix");

    // Focused, the edit buffer is the bare number: an untouched commit
    // parses cleanly (a suffix in the buffer would fail and revert).
    let r = type_and_commit(&mut ui, &mut input, 90.0, degrees, &[]);
    assert!(r.committed && !r.changed && !r.invalid);
    assert_eq!(r.value, 90.0);
}

// ================== Blocking ==================

#[test]
fn test_a_floating_overlay_scrubs_its_own_field_without_editing_the_field_beneath_it() {
    let mut ui = UIContext::new();
    let mut input = input::InputHandler::new();
    let fields = |ui: &mut UIContext| {
        ui.begin_overlay_in(crate::UiLayer::Floating, BOUNDS);
        let overlay_field = ui.float_input("overlay_field", 20.0, opts(), BOUNDS);
        ui.end_overlay();
        let covered_field = ui.float_input("covered_field", 5.0, opts(), BOUNDS);
        (overlay_field, covered_field)
    };

    press_at(&mut ui, &mut input, BOUNDS.center(), fields);
    let (overlay_field, covered_field) = move_to(
        &mut ui,
        &mut input,
        BOUNDS.center() + Vec2::new(12.0, 0.0),
        fields,
    );
    assert!(overlay_field.scrubbing && overlay_field.changed);
    assert_eq!(overlay_field.value, 32.0);
    assert!(!covered_field.scrubbing && !covered_field.changed);
    assert_eq!(covered_field.value, 5.0);
    let (overlay_field, covered_field) = release(&mut ui, &mut input, fields);
    assert!(overlay_field.committed);
    assert!(!covered_field.committed);
}

/// A press on a field under a modal popup is not a press on that field. The
/// scrub reads raw mouse state rather than the interaction result, so it
/// runs the blocking test itself: without that, dragging a popup's own
/// channel scrubbed whichever numeric row of the panel lay underneath it —
/// the one gesture the popup's blocking rect did not reach.
#[test]
fn test_a_float_field_under_a_modal_popup_neither_arms_nor_scrubs() {
    let mut ui = UIContext::new();
    let mut input = input::InputHandler::new();

    // A modal popup over the field's whole area, drawn before it — the
    // order the colour editor's pass runs in.
    let scrim = Rect::new(0.0, 0.0, 400.0, 300.0);
    let blocked_field = |ui: &mut UIContext| {
        ui.begin_overlay_in(crate::UiLayer::Modal, scrim);
        ui.end_overlay();
        ui.float_input("scrub_field", 5.0, opts(), BOUNDS)
    };

    let armed = press_at(&mut ui, &mut input, BOUNDS.center(), blocked_field);
    assert!(!armed.scrubbing && !armed.changed, "a popup's press is not the field's");

    let dragged = move_to(
        &mut ui,
        &mut input,
        BOUNDS.center() + Vec2::new(30.0, 0.0),
        blocked_field,
    );
    assert!(!dragged.scrubbing && !dragged.changed, "and its drag is not the field's either");
    assert_eq!(dragged.value, 5.0, "the field kept its value");

    let released = release(&mut ui, &mut input, blocked_field);
    assert!(!released.committed, "no gesture was ever open to seal");
}

/// Only the press is tested against the blocking regions. A scrub armed in
/// the open keeps going while the pointer crosses chrome drawn before the
/// field — the toolbar strip is such a scope, and it sits right where a
/// drag out of the inspector goes — so the gesture is neither cut short
/// nor committed behind the user's back, and Escape can still restore it.
#[test]
fn test_an_armed_scrub_survives_the_pointer_crossing_a_chrome_scope() {
    let mut ui = UIContext::new();
    let mut input = input::InputHandler::new();

    let armed = press(&mut ui, &mut input, 5.0);
    assert!(!armed.scrubbing, "the press frame only arms");

    // A chrome scope over where the pointer is heading, drawn before the
    // field as the strip is.
    let crossed = BOUNDS.center() + Vec2::new(30.0, 0.0);
    let strip = Rect::new(crossed.x - 10.0, crossed.y - 10.0, 200.0, 40.0);
    let field_behind_chrome = |ui: &mut UIContext| {
        ui.begin_overlay_in(crate::UiLayer::PanelChrome, strip);
        ui.end_overlay();
        ui.float_input("scrub_field", 5.0, opts(), BOUNDS)
    };
    let dragged = move_to(&mut ui, &mut input, crossed, field_behind_chrome);
    assert!(dragged.scrubbing && dragged.changed, "the gesture is still the field's");
    assert_eq!(dragged.value, 35.0, "and it scrubs from the press value");

    let released = release(&mut ui, &mut input, field_behind_chrome);
    assert!(released.committed, "release seals it, as it always did");
}

// ================== Precision preservation ==================

#[test]
fn test_float_focus_and_leave_untouched_preserves_full_precision_across_every_commit_path() {
    let mut ui = UIContext::new();
    let mut input = input::InputHandler::new();

    for value in [1.234_f32, 0.004_f32] {
        focus_field(&mut ui, &mut input, BOUNDS, field(value, opts()));
        let enter_result = type_key(&mut ui, &mut input, KeyCode::Enter, field(value, opts()));
        assert!(enter_result.committed && !enter_result.changed);
        assert_eq!(enter_result.value, value, "Enter untouched keeps full precision");

        focus_field(&mut ui, &mut input, BOUNDS, field(value, opts()));
        let left_outside = press_at(&mut ui, &mut input, Vec2::new(500.0, 400.0), field(value, opts()));
        assert!(left_outside.committed && !left_outside.changed);
        assert_eq!(left_outside.value, value, "left press outside untouched keeps full precision");
        release(&mut ui, &mut input, field(value, opts()));

        focus_field(&mut ui, &mut input, BOUNDS, field(value, opts()));
        input.update();
        input.mouse_mut().update_position(500.0, 400.0);
        input.mouse_mut().handle_button_press(MouseButton::Right);
        let right_outside = frame(&mut ui, &input, field(value, opts()));
        input.mouse_mut().handle_button_release(MouseButton::Right);
        assert!(right_outside.committed && !right_outside.changed);
        assert_eq!(right_outside.value, value, "right press outside untouched keeps full precision");

        focus_field(&mut ui, &mut input, BOUNDS, field(value, opts()));
        for key in [KeyCode::Home, KeyCode::Backspace, KeyCode::End, KeyCode::Delete] {
            type_key(&mut ui, &mut input, key, field(value, opts()));
        }
        let moved_result = type_key(&mut ui, &mut input, KeyCode::Enter, field(value, opts()));
        assert!(moved_result.committed && !moved_result.changed);
        assert_eq!(moved_result.value, value, "cursor moves and boundary no-op deletes stay untouched");
    }

    let first_bounds = Rect::new(100.0, 100.0, 80.0, 20.0);
    let second_bounds = Rect::new(100.0, 130.0, 80.0, 20.0);
    let stacked = |ui: &mut UIContext| -> [FloatInputResult; 2] {
        [
            ui.float_input("first_precise", 1.234, opts(), first_bounds),
            ui.float_input("second_precise", 0.004, opts(), second_bounds),
        ]
    };

    focus_field(&mut ui, &mut input, first_bounds, stacked);
    idle(&mut ui, &mut input, stacked);

    let first_tab = type_key(&mut ui, &mut input, KeyCode::Tab, stacked);
    assert!(first_tab[0].committed && !first_tab[0].changed && !first_tab[0].out_of_range);
    assert_eq!(first_tab[0].value, 1.234);

    idle(&mut ui, &mut input, stacked);
    assert!(ui.is_focused("second_precise"));
    let second_tab = type_key(&mut ui, &mut input, KeyCode::Tab, stacked);
    assert!(second_tab[1].committed && !second_tab[1].changed && !second_tab[1].out_of_range);
    assert_eq!(second_tab[1].value, 0.004);

    idle(&mut ui, &mut input, stacked);
    assert!(ui.is_focused("first_precise"));
    input.keyboard_mut().handle_key_press(KeyCode::ShiftLeft);
    let shift_tab = type_key(&mut ui, &mut input, KeyCode::Tab, stacked);
    input.keyboard_mut().handle_key_release(KeyCode::ShiftLeft);
    assert!(shift_tab[0].committed && !shift_tab[0].changed && !shift_tab[0].out_of_range);
    assert_eq!(shift_tab[0].value, 1.234);

    let soft = FloatFieldOpts::range(0.0, 10.0);
    let out_of_range_untouched = type_and_commit(&mut ui, &mut input, 500.004, soft, &[]);
    assert!(out_of_range_untouched.committed && !out_of_range_untouched.changed);
    assert!(!out_of_range_untouched.out_of_range);
    assert_eq!(out_of_range_untouched.value, 500.004);
}

#[test]
fn test_float_explicitly_typing_the_rounded_display_value_still_commits_a_change() {
    let mut ui = UIContext::new();
    let mut input = input::InputHandler::new();
    let keys = [KeyCode::Digit1, KeyCode::Period, KeyCode::Digit2, KeyCode::Digit3];

    let result = type_and_commit(&mut ui, &mut input, 1.234, opts(), &keys);
    assert!(result.committed && result.changed);
    assert!((result.value - 1.23).abs() < f32::EPSILON);
}

#[test]
fn test_float_hard_range_untouched_preserves_in_range_precision_and_clamps_out_of_range_on_every_focus_path() {
    let mut ui = UIContext::new();
    let mut input = input::InputHandler::new();

    let unit = FloatFieldOpts::hard(0.0, 1.0);
    let in_range_untouched = type_and_commit(&mut ui, &mut input, 0.504, unit, &[]);
    assert!(in_range_untouched.committed && !in_range_untouched.changed && !in_range_untouched.out_of_range);
    assert_eq!(in_range_untouched.value, 0.504);

    let gain = FloatFieldOpts::hard(0.0, 8.0);
    let mouse_out_of_range = type_and_commit(&mut ui, &mut input, 10.0, gain, &[]);
    assert!(mouse_out_of_range.committed && mouse_out_of_range.changed && !mouse_out_of_range.out_of_range);
    assert_eq!(mouse_out_of_range.value, 8.0);

    ui.focus_text_input("scrub_field", "10");
    let keyboard_out_of_range = type_key(&mut ui, &mut input, KeyCode::Enter, field(10.0, gain));
    assert!(keyboard_out_of_range.committed && keyboard_out_of_range.changed && !keyboard_out_of_range.out_of_range);
    assert_eq!(keyboard_out_of_range.value, 8.0);
}

#[test]
fn test_float_scrub_focus_loss_cancels_restores_value_and_allows_fresh_click_on_return() {
    let mut ui = UIContext::new();
    let mut input = input::InputHandler::new();

    press(&mut ui, &mut input, 5.0);
    let dragging = drag(&mut ui, &mut input, 5.0, 25.0);
    assert!(dragging.scrubbing);
    assert_eq!(dragging.value, 30.0);

    input.end_frame();
    input.queue_event(input::InputEvent::FocusLost);
    input.process_queued_events();

    let cancelled = frame(&mut ui, &input, field(30.0, opts()));
    assert_eq!(cancelled.value, 5.0);
    assert!(cancelled.changed);
    assert!(cancelled.committed);
    assert!(!cancelled.scrubbing);
    assert!(!ui.wants_keyboard());

    input.end_frame();
    frame(&mut ui, &input, field(5.0, opts()));

    press_at(&mut ui, &mut input, BOUNDS.center(), field(5.0, opts()));
    let clicked = release(&mut ui, &mut input, field(5.0, opts()));
    assert!(!clicked.committed);
    assert!(ui.is_focused("scrub_field"));
}

#[test]
fn test_undrawn_float_scrub_clears_at_end_frame_on_focus_loss() {
    let mut ui = UIContext::new();
    let mut input = input::InputHandler::new();

    press(&mut ui, &mut input, 5.0);
    let dragging = drag(&mut ui, &mut input, 5.0, 15.0);
    assert!(dragging.scrubbing);

    input.end_frame();
    input.queue_event(input::InputEvent::FocusLost);
    input.process_queued_events();

    frame(&mut ui, &input, |_| {});

    input.end_frame();
    frame(&mut ui, &input, |_| {});

    press_at(&mut ui, &mut input, BOUNDS.center(), field(20.0, opts()));
    let clicked = release(&mut ui, &mut input, field(20.0, opts()));
    assert!(!clicked.committed);
    assert!(ui.is_focused("scrub_field"));
}

#[test]
fn test_is_scrubbing_tracks_active_scrub_across_undrawn_frames_and_clears_on_release() {
    let mut ui = UIContext::new();
    let mut input = input::InputHandler::new();

    press(&mut ui, &mut input, 5.0);
    assert!(!ui.is_scrubbing("scrub_field"), "armed sub-threshold press is not yet scrubbing");

    let active = drag(&mut ui, &mut input, 5.0, 15.0);
    assert!(active.scrubbing);
    assert_eq!(active.value, 20.0);
    assert!(ui.is_scrubbing("scrub_field"));

    // Undrawn frame while left button stays held keeps ScrubState and is_scrubbing live.
    crate::test_support::move_to(&mut ui, &mut input, BOUNDS.center() + Vec2::new(25.0, 0.0), |_| {});
    assert!(ui.is_scrubbing("scrub_field"));

    // Reappearing while held resumes scrubbing from the original start_value (5.0 + 30.0 = 35.0).
    let resumed = drag(&mut ui, &mut input, 20.0, 30.0);
    assert!(resumed.scrubbing);
    assert_eq!(resumed.value, 35.0);

    // Releasing on a drawn frame drops is_scrubbing.
    let done = release(&mut ui, &mut input, field(35.0, opts()));
    assert!(done.committed);
    assert!(!ui.is_scrubbing("scrub_field"));

    // Releasing while the row is undrawn garbage-collects ScrubState and stops scrubbing.
    press(&mut ui, &mut input, 10.0);
    assert!(drag(&mut ui, &mut input, 10.0, 12.0).scrubbing);
    assert!(ui.is_scrubbing("scrub_field"));
    release(&mut ui, &mut input, |_| {});
    assert!(!ui.is_scrubbing("scrub_field"));
}

#[test]
fn test_cancel_active_scrubs_and_offscreen_escape_prevent_scrub_resume() {
    let mut ui = UIContext::new();
    let mut input = input::InputHandler::new();

    // cancel_active_scrubs clears an off-screen retained scrub before another target draws.
    press(&mut ui, &mut input, 5.0);
    assert!(drag(&mut ui, &mut input, 5.0, 15.0).scrubbing);
    crate::test_support::move_to(&mut ui, &mut input, BOUNDS.center() + Vec2::new(20.0, 0.0), |_| {});
    assert!(ui.is_scrubbing("scrub_field"));
    ui.cancel_active_scrubs();
    assert!(!ui.is_scrubbing("scrub_field"));
    let new_target = drag(&mut ui, &mut input, 9.0, 25.0);
    assert!(!new_target.scrubbing && !new_target.changed);
    crate::test_support::release_mouse(&mut input);

    // Off-screen Escape cancels and returns start_value, sets commit, and blocks resume.
    press(&mut ui, &mut input, 5.0);
    assert_eq!(drag(&mut ui, &mut input, 5.0, 15.0).value, 20.0);
    crate::test_support::next_frame(&mut input);
    input.keyboard_mut().handle_key_press(KeyCode::Escape);
    let restored = crate::test_support::frame(&mut ui, &input, |ui| {
        assert!(!ui.is_scrubbing("scrub_field"));
        ui.cancel_scrub_on_escape("scrub_field")
    });
    assert_eq!(restored, Some(5.0));
    assert!(ui.take_edit_commit_for("scrub_field"));

    input.keyboard_mut().handle_key_release(KeyCode::Escape);
    let after_escape = drag(&mut ui, &mut input, 5.0, 30.0);
    assert!(!after_escape.scrubbing && !after_escape.changed);
}
