# Input Crate — Agent Context

Event-based input system with a generic action-mapping layer and a
player-aware settings layer (the universal mapping games consume).

## Key Types
- `InputHandler` — raw device state: keyboard, mouse, gamepads + event queue.
  A host queues `InputEvent::RoomGuestsChanged([first, second])` at boot, on membership
  changes and with both flags false at teardown. `room_guest(player)` survives input
  timeouts and focus loss. It protects local profiles without changing the merged controls.
- `InputSettings` (player.rs) — **the layer games use**: one `PlayerBindings`
  per local player (`PlayerId::P1/P2`), backed by `InputMapping<GameAction, PlayerSource>`,
  with device-relative sources (`PlayerSource::PadButton/PadAxis` resolve against the player's single
  `pad: Option<u32>` via `PlayerSource::on_pad(pad)` at query time — `assign_pad` never rewrites bindings).
  Queries: `is_active / just_activated (player, GameAction, &input)`,
  `just_activated_any`, and `move_x/move_y(player, &input) -> f32` (digital
  merged with left stick, clamped −1..1, +y = up).
  `default_two_player()`: P1 = WASD+Space+mouse+pad 0, P2 = arrows+Enter+pad 1.
  Pad bindings are built from `STANDARD_PAD_LAYOUT` (`pad_layout.rs`).
  Persisted via engine_core `input_settings_io` (JSON; `GameConfig::input_settings_path`).
  Dirty tracking: real mutations (`set_pad` change, new `bind`, effective `unbind`)
  flag the settings; the engine polls `take_dirty()` each frame and saves on change
  (`mark_dirty()` re-queues a failed save). Constructors/`from_players` start clean.
- `pad_layout.rs` — `STANDARD_PAD_LAYOUT`: the standard 14-entry `[(GameAction, PadSource)]` table
  shared by default gamepad bindings and player gamepad assignment.
- `InputMapping<A, S = InputSource>` — generic action bindings; `bind` and `unbind` return
  `bool` indicating whether the binding was inserted or removed; `iter()` inspects bindings.
  Games may define private enums:
  `mapping.bind(MyAction::Jump, InputSource::Keyboard(KeyCode::Space))`
- `GameAction` — the fixed engine action vocabulary (MoveUp/Down/Left/Right,
  Action1..4, Menu, Cancel, Select, Custom); also usable as an `InputMapping`
  preset via `with_default_bindings()` (used by `BehaviorRunner`)
- `InputSource::GamepadAxis(id, axis, AxisDirection)` — analog axis as a
  digital source, active past `AXIS_ACTIVATION_THRESHOLD` (0.5); edges come
  from `GamepadState`'s previous-frame axis snapshot
- `ButtonTracker<T>` — shared pressed/just_pressed/just_released tracker composed
  by `KeyboardState`, `MouseState`, `GamepadState`

## Frame Lifecycle
1. `handle_window_event()` queues events (engine does this automatically)
2. `process_queued_events()` at start of frame, followed by `advance_remote_timeouts(wall_delta_seconds)` to expire silent remote seats
3. Game logic reads state
4. `end_frame()` clears one-shot flags + mouse movement/wheel deltas

## Per-Frame Queries
- `is_key_pressed(key)` / `is_key_just_pressed(key)` / `is_key_just_released(key)`
- `is_source_pressed(&source)` family — works for any `InputSource`
- `mapping.is_active(action, &input)` — any bound source held
- `mapping.just_activated(action, &input)` — a bound source was pressed this frame and the action was not active at the end of the previous frame
- `mouse_movement_delta()` — accumulated over the frame, zero when mouse idle

## Design Notes
- `InputMapping::new()` is **empty** — no implicit default bindings
- `InputSettings::aim(player, [left, right, down, up], dead_zone, input)` reads a game's own four
  `GameAction::Custom` actions as a second stick, so aim is an ordinary binding. The stick and the
  keys never add up: a stick resting off centre would turn what a key aims. Party Room phones can send custom actions 0 to 3.
- `reset_player_to` / `reset_all_to` restore a game's own defaults. The
  first is recorded as `ReplacePlayer`, because recovery replays `ResetPlayer` from the engine's
  defaults. The second carries its defaults in `ResetAll`: replayed one player at a time, two
  players who had exchanged keys would each block the other's.
- Gamepads auto-register on first event; `InputEvent::GamepadConnected/
  Disconnected` also register/drop state (disconnect = sources read released,
  no just-released edge). The hardware backend is engine_core's
  `gamepad_backend.rs` (gilrs poll → these events); this crate stays
  hardware-agnostic, and tests drive gamepads via `queue_event()`
- Winit types (`KeyCode`, `MouseButton`) used directly by design (documented
  on `InputEvent`); serde derives on all binding types (winit `serde` feature)
- Scroll deltas normalized to notches (`PixelDelta` ÷ `SCROLL_PIXELS_PER_NOTCH`, 100)
- Stick Y follows gilrs convention: **positive = up**
- `GamepadState::axis_value` returns the raw axis verbatim without a dead zone; `AXIS_ACTIVATION_THRESHOLD` filters digital sources only
- `update()` shortcut fuses `process_queued_events` and `end_frame`, which can eat `just_*` reads if called before reading one-shot state

## Pitfalls and their guard tests
| Pitfall | Guard Test |
|---|---|
| A finger lifts without an event when focus is lost, a tab is hidden or the window is arranged anew: what it held must go with it, and a queued event of its own must not bring it back | `src/touch_tests.rs focus_loss_lifts_every_finger_and_a_resting_one_stays_lifted`, `src/touch_tests.rs a_touch_queued_before_the_picture_moved_never_lands_on_the_new_one` |
| Android's Back is no winit key code; it is Escape, for the input queue and `Game::on_key_pressed` alike, and Android's other unnamed keys stay nothing | `src/keyboard.rs androids_back_is_escape_and_its_other_unnamed_keys_are_nothing` |
| `InputHandler::update()` fuses event processing and frame cleanup, clearing one-shot flags before `just_*` checks can read them | `tests/input_event_queue.rs test_update_clears_edges_but_keeps_held_inputs` |
| `GamepadState::axis_value` returns the raw axis without dead-zone filtering; only digital thresholded sources are filtered | `tests/input_handler_integration.rs test_axis_activation_threshold_is_half_deflection_by_default` |
| Calling `end_frame()` before querying action activation clears one-shot flags and breaks edge detection | `tests/input_handler_integration.rs test_action_edges_fire_once_per_press_and_release_across_frames` |
| Gamepad disconnect drops state so sources read released without firing a `just_released` edge | `tests/input_handler_integration.rs test_pads_register_on_first_event_or_connect_and_disconnect_drops_state_without_an_edge` |
| `InputMapping::new()` is empty with no implicit bindings, requiring explicit binding configuration | `tests/input_mapping.rs test_new_mapping_binds_nothing_implicitly` |
| Scroll pixel deltas must be normalized to notches (`PixelDelta` ÷ 100) | `tests/mouse.rs test_wheel_notches_and_trackpad_pixels_accumulate_as_notches_and_clear_each_frame` |
| `CursorLeft` records an absent cursor until `CursorEntered` or a move; its last position must not keep hovering | `tests/mouse.rs test_cursor_entry_and_exit_are_processed_at_the_window_boundary` |
| Host window `FocusLost` must clear local devices without dropping connected remote controllers, and silent remote seats must auto-release on timeout | `tests/remote_input.rs test_host_focus_loss_clears_local_devices_but_preserves_remote_controllers` |

## Testing
- `cargo test -p input` — 0 failed, 0 ignored

