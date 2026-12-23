# Settled Plan (v5): Shared Engine-Wide Settings Menu (`beinsiculous/insiculous_2d#313`)

**Part:** Games (`insiculous_2d`, `insiculous_web`, and the six arcade games)
**Status:** Settled after 4 rounds of adversarial review (Codex / Astra + Kimi)
**Owner / Author:** Gemini (Neon) with Jesse

## 1. Goal & Settled Product Direction

Provide one shared, engine-owned **Settings Menu** in `insiculous_2d` so every Be Insiculous game gets consistent, headless-testable controls for:

1. **Controller & keyboard remapping + gamepad assignment** (per-player `P1`, `P2`, …), fulfilling the existing promise on `beinsiculous.com` (`GameEmbed.astro:124` and `/games/<slug>/`).
2. **Studio-wide audio & visual/accessibility preferences** — settled by Jesse (2026-12-18): audio and visual preferences are shared studio-wide so players configure volumes, mute, bloom, and screen shake once across all games, while remaining **adaptable per-game** via game-declared capabilities/action labels, game-relative bloom scaling, and optional per-game sparse overrides + custom gameplay rows.
3. **Gameplay & language settings** — shared locale switcher (when a game ships >1 locale) plus an optional extension point for game-specific persisted rows.
4. **Shared entry points** — reachable from `PauseMenu` mid-match and reusable standalone from any game's Title menu, operable via keyboard, gamepad, and mouse (hover-selects / click-confirms), localized via `ctx.strings` with English defaults.

## 2. Explicit Assumptions & Invariants

- **Zero new crate dependencies.** Native OS config directory resolution uses standard environment variables (`XDG_CONFIG_HOME` / `HOME` on Unix, `APPDATA` on Windows, `HOME/Library/Application Support` on macOS) with fallback to `saves/` when none are set. Native cross-process transaction locking uses stdlib `std::fs::File::try_lock()` (`rustc 1.94.0`).
- **Explicit opt-in persistence (test, export & editor isolation).**
  - `GameConfig::studio_settings_path`, `GameConfig::game_settings_path`, and `GameConfig::input_settings_path` all default to `None` (`#[serde(default)]`).
  - `run_game` (`crates/engine_core/src/game.rs:101-113`) explicitly clears `studio_settings_path = None`, `game_settings_path = None`, and `input_settings_path = None` when `--achievements-manifest` export is active (unit-tested to assert zero disk/storage I/O on export).
  - `run_game_with_editor` / `editor_config` (`editor_integration`) clears `studio_settings_path = None`, `game_settings_path = None`, `input_settings_path = None`, `former_input_settings_path = None`, and sets `allow_window_settings = false` so editor sessions stay strictly in memory and never overwrite player bindings/settings or toggle OS fullscreen/vsync.
  - Real game entry points (`main.rs` and non-editor `web_entry.rs`) call:
    - `GameConfig::with_default_studio_settings()` → `<config_dir>/beinsiculous/settings.json` natively, `"beinsiculous.games.settings"` on `wasm32`.
    - `GameConfig::with_default_game_settings(site_slug)` → `<config_dir>/beinsiculous/games/<site_slug>.json` natively, `"beinsiculous.games.<site_slug>.settings"` on `wasm32` (using exact site slugs from `docs/WEB_SAVES.md`: `tong`, `food-pyramid`, `toast-busters`, `bratdog`, `meatieroids`, `chicken-coop`). Required for any game declaring persistent `CustomSettingSpec` rows or `allow_game_overrides = true`.
- **Non-blocking serialized transactions, field-level merge, & forward compatibility across all three slots (`studio`, `game`, `input`).**
  - `save_store::write` (`crates/engine_core/src/save_store/mod.rs`) creates an exclusively-opened unique temp file per write (`<slot>.<pid>.<atomic_counter>.tmp` via `OpenOptions::create_new(true)`), cleans up only that writer's temp file on error, and renames atomically over `<slot>`.
  - `save_store::with_slot_lock(slot, f)` uses **non-blocking** `File::try_lock()` on sibling `<slot>.lock` on native targets. Contention returns `io::ErrorKind::WouldBlock`, which leaves the slot dirty for the 2s backoff retry without ever stalling the frame loop (`shutdown()` retries briefly up to a 100ms bound, never hanging indefinitely). On `wasm32`, `localStorage` is synchronous on the single-threaded JS loop and offers no synchronous cross-tab lock compatible with `pagehide`; `docs/WEB_SAVES.md` documents the browser contract explicitly (synchronous read–validate–merge–write protects sequential cross-tab edits at different instants, with the same simultaneous-instant caveat already documented for achievements/scores).
  - `save_store::is_durable() -> bool` returns `true` natively and on wasm `WebBackend::Local`, and `false` on wasm `WebBackend::Mem` so the UI never claims `"Saved"` when storage is session-only.
  - All three preference slots (`studio`, `game`, **and `input`**) retain per-slot `LoadStatus` (`Clean`, `UnsupportedVersion(u32)`, `Corrupt`, `Unreadable`) AND re-validate the stored document's schema version inside `with_slot_lock` **before every write** (including `shutdown()` and wasm `pagehide`):
    - `UnsupportedVersion` / `Corrupt`: read-only protected; never overwritten unless the player explicitly confirms `Reset / Replace`.
    - `Unreadable` (transient I/O failure): retries non-destructively on the 2s backoff timer (re-reading and validating before merging locally dirtied fields if storage recovers at `version == 1`, or transitioning to `UnsupportedVersion`/`Corrupt` if invalid — strictly separate from destructive `Reset / Replace`).
  - **Field-level read–merge–write for `studio` and `game` slots:** Inside `with_slot_lock`, re-reads current stored JSON, verifies `version == 1`, merges **only** locally dirtied leaf fields / `custom` keys onto the fresh JSON document (preserving untouched fields edited by another game/tab AND unknown `v1` fields), and writes atomically.
  - **Synchronous web `pagehide` flush:** On `wasm32`, the `pagehide` guard invokes a registered flush callback that synchronously runs the version-checked write for any backoff-pending dirty preference slots (`studio`, `game`, `input`) while `localStorage` is still writable.
- **Web save-fence compatibility.** `"beinsiculous.games.settings"` and `"beinsiculous.games.<site_slug>.settings"` both sit under `"beinsiculous.games."`, automatically inheriting `fenceGameSaves()` (`insiculous_web/src/lib/game-progress-lock.js:27`) while staying outside `/profile/`'s achievement/score backup envelope (`docs/WEB_SAVES.md`).
- **Local-only ownership of SettingsMenu & capture (Party Room isolation).**
  - Every `SettingsMenu` input (navigation, toggles, tab switching, pad assignment, binding capture, and all Reset actions) reads through **local-only** helpers that never inspect `InputHandler::remote_players()`.
- **System-reserved Pause/Cancel keys & modal input isolation.**
  - `KeyCode::Escape` and `GamepadButton::Start` are reserved system Pause/Cancel keys, and `GameAction::Menu` is **non-rebindable** (displayed read-only as `Escape / Start` in Controls and rejected by `rebind_with_swap`). Every destination of a swap is validated against reserved keys before committing.
  - Games integrating `PauseMenu` / `SettingsMenu` handle gameplay/exit keys in `update()` after the modal branch rather than in `Game::on_key_pressed` (verified: zero of the 6 arcade games or `hello_world` implement `on_key_pressed`). While a modal/capture is active, `GameRunner` also suppresses `on_key_pressed` in `dispatch_key_event`.
  - `UIContext::is_blocked_above(layer: UiLayer, pos: Vec2) -> bool` checks only blocking rects on layers strictly above `layer` so `SettingsMenu` and `PauseMenu` never self-block or get blocked by lower `Floating` scrims.
  - In Editor Play, `EditorGame` persists `inner_modal_active: bool` (fed from `ctx.is_modal_input_active()`) and skips editor chrome pointer/camera/play-chord processing while active; both Pause and Settings push a window-wide `UiLayer::Modal` input blocker while centering their visible panel inside `game_ui_bounds`.
- **No dead toggles on Web or Editor.** Native window/surface toggles (`Fullscreen`, `VSync`) are shown only when `#[cfg(not(target_arch = "wasm32"))]` AND `config.allow_window_settings` is `true`, and are explicitly studio-only.
- **File size & quality guardrails.** Every `.rs` file stays under 600 lines; zero `unwrap()` outside tests; zero `#[allow(...)]`; zero issue numbers or reviewer tags in source comments; `cargo test --workspace`, `cargo clippy --workspace --all-targets`, `scripts/check_features.sh`, and `scripts/check_wasm.sh` all clean.

## 3. Architecture

### 3.1 Two-Tier Settings Model & Persistence (`crates/engine_core/src/user_settings/`)

Focused submodules (each <300 lines):
- `mod.rs` — `StudioSettings`, `GameSettingsOverride`, `EffectiveSettings`, `SettingsManager`, `LoadStatus`, `SlotSaveState`, `CombinedSaveStatus`, `ScreenShakeLevel`, `GameSettingValue`, `StudioDirtyFields`, `GameDirtyFields`, per-subsystem `ApplyDirty` flags (`audio`, `bloom`, `fullscreen`, `vsync`, `locale`), pure `resolve_effective`.
- `io.rs` — versioned JSON (`version: 1`) load + locked field-level read–validate–merge–write save through `crate::save_store`, `default_studio_settings_path()`, `default_game_settings_path(site_slug)`, plus `with_slot_lock` (`try_lock`), unique-temp-file `write`, and `is_durable()` in `crates/engine_core/src/save_store/mod.rs`.

#### Live engine application & lifecycle (`AudioManager`, `GameRunner`, `Renderer`, `RenderManager`, `WindowManager`)

1. **Orthogonal `AudioManager::set_muted(bool)` (`crates/audio/src/manager/music.rs`):**
   - `AudioManager` holds `muted: bool` orthogonal to `master_volume`. `effective_volume` multiplies by `0.0` when `muted == true`, so `Game::init()` calling `set_master_volume` + `play_music` can **never** break persistent mute during initialization!
2. **Pre-window & pre-`init` boot (`GameRunner::with_audio_manager`, skipped when exporting manifest):**
   - `open_save_documents(&config)` loads `studio_settings`, `game_overrides`, and `player_input` (each with `LoadStatus`, creating no files on missing slots).
   - **Pre-`init` audio apply:** Calls `audio_manager.set_muted(effective.muted)` and sets master/music/sfx volumes **before** `Game::init()` runs.
   - **Pre-registration locale apply:** If `effective.preferred_locale` is `Some(id)` and `strings.available_locales()` contains `id`, calls `strings.set_locale(id)` **before** `run_game` calls `game.register_achievements(...)`.
   - **Window & renderer startup flags:** Threads resolved `effective.vsync` into `RendererConfig { vsync }` and `effective.fullscreen` (when `allow_window_settings`) into `WindowConfig { fullscreen }` before `resumed()` creates the window and surface.
3. **Post-`Game::init()` boot apply (once, before the first rendered frame):**
   - Re-applies saved audio bus volumes and `muted` once if `studio_settings_path.is_some()` or `game_settings_path.is_some()`.
   - Captures `base_bloom_config: BloomConfig` **once** from `RenderManager::bloom_config()` *after* `Game::init()` returns, then applies `enabled = base.enabled && config.allow_bloom && effective.bloom_enabled` and `intensity = base.intensity * effective.bloom_intensity`.
4. **Per-frame write-through & live apply (`GameRunner::post_update`):**
   - Applies only set bits of `settings.take_apply_dirty()` (`audio`, `bloom`, `fullscreen`, `vsync` via deduped `Renderer::set_vsync` updating `self.config.present_mode`).
   - `locale`: `SettingsMenu::update` calls `ctx.strings.set_locale(id)` **immediately** before returning `locale_changed = true`, and `frame_tail::apply_locale_font` updates the font automatically after `update()`.
   - Persists dirty `Clean` slots (and non-destructively retries `Unreadable` slots) respecting the `2.0s` backoff timer, updating `CombinedSaveStatus`.
5. **Public `Strings::tr_or` & `UIContext::is_blocked_above`:** Non-warning locale fallback and strictly-higher-layer UI hit-block query.

### 3.2 Input Capture, Analog Movement, Ownership & Transactional Rebinding (`crates/input`)

Pure helpers in `crates/input` (zero UI dependency):

1. **Human-readable labels (`crates/input/src/source_label.rs`):** `PlayerSource::display_label()` and `InputSettings::action_summary()`.
2. **Local-only press & neutral-rearmed axis capture (`InputHandler::capture_local_source`):**
   - Signature: `capture_local_source(&self, axis_neutral_mask: &mut AxisNeutralMask, prefer_analog_triggers: bool) -> Option<CapturedLocalInput>`.
   - Excludes `KeyCode::Escape`, `GamepadButton::Start`, `MouseButton::Left`, and `remote_players()`.
   - `prefer_analog_triggers = true` on movement actions scans analog axes before `LeftTrigger`/`RightTrigger` digital buttons; `false` on digital actions scans buttons before trigger axes.
3. **Axis-aware `InputSettings::move_x` / `move_y`:** Resolves analog magnitude from the player's configured `PadAxis` bindings on `MoveLeft`/`MoveRight` and `MoveDown`/`MoveUp`.
4. **Physical-control alias conflict detection & full-scan transactional mutations (`crates/input/src/player.rs`):**
   - `PhysicalControl` maps `(PadButton(LeftTrigger), PadAxis(LeftTrigger, Positive))` → `LeftTrigger` and `(PadButton(RightTrigger), PadAxis(RightTrigger, Positive))` → `RightTrigger`, while keeping distinct classes (`Keyboard`, `Mouse`, `PadButton`, `PadAxis`) for replacement.
   - `rebind_with_swap` AND capture's combined `assign_pad_and_rebind` both run on a **cloned `players` vector**, inspect **all** conflicting owners matching the `PhysicalControl` (handling legacy duplicate bindings cleanly), validate every swap destination against reserved keys (`Escape`, `Start`) and `WouldStrand`, and commit atomically — any rejection mutates zero pad assignments and zero bindings!
   - `GameAction::Menu` is non-rebindable (`Err(RebindError::ReservedAction)`).
   - **A swap across players is remembered** (Jesse, 2026-12-23, #314): the control that lands on the other player acts in a two-player match and not in a one-player mode, which reads `InputSettings::solo()`.
   - `assign_pad_swap` enforces single-owner gamepad assignment across all local players.
   - `ensure_local_players` seeds materialized slots from default templates without marking dirty and tracks `persisted_player_count`.
   - `reset_all_to_defaults` atomically replaces all `0..player_count()` slots; `reset_player_to_defaults` validates the entire reset on a cloned `players` vector and rolls back cleanly on `WouldStrand` (`Err(ResetConflict { blocked_by })`).
5. **Local-only menu navigation (`crates/engine_core/src/menu_input.rs`):** `read_local` (no `remote_players()`, excludes `Start` from `confirm`), `read_local_horizontal`, `read_local_tab_delta`, `read_local_start_pressed`.

### 3.3 Shared `SettingsMenu` UI & Unified `PauseMenu` (`crates/engine_core/src/settings_menu/`, `pause.rs`)

- `descriptor.rs` — `SettingsDescriptor`, `ActionLabel`, `CustomSettingSpec`, `CustomSettingKind`.
- `layout.rs` — single source of truth `SettingsLayout` clamped to `game_ui_bounds` (up to `580×460` centered, compact chrome below 400px, unified scrollable tab body for all rows including Controls' `Player`, `Gamepad`, read-only `Pause: Escape / Start`, actions, and `Reset`).
- `mod.rs` — `SettingsMenu` state machine with exclusive `ArmedNextFrame` / `Listening` capture branch, immediate `Escape`/`Start`/Cancel-button cancellation, `B` bindability, immediate `ctx.strings.set_locale` before returning `locale_changed = true`, `LoadStatus` read-only protection banner + `Reset / Replace File`, and truthful `CombinedSaveStatus` footer.
- `render.rs` — window-wide `UiLayer::Modal` dim scrim + blocker, panel centered in `game_ui_bounds`, body viewport clipping, `!ui.is_blocked_above(UiLayer::Modal, mouse)`, `MenuStyle`, live `Strings::tr_or`.
- Unified `PauseMenu` (`pause.rs`) — single `Vec<PauseItem>` model, immutable emergency `Escape` / local `Start` pause entry, embedded `SettingsMenu`, `UiLayer::Modal` rendering inside `game_ui_bounds`.

## 4. Batched Delivery Plan

| Batch | Scope | Repos | Gates |
|---|---|---|---|
| **Batch 1** | `save_store`: non-blocking `with_slot_lock` (`File::try_lock()`), unique exclusive temp files, `is_durable()`, overlapping-transaction test; `AudioManager::set_muted`; `user_settings/`: `StudioSettings`, `GameSettingsOverride` (raw `serde_json::Value` `custom`), `SettingsManager`, `LoadStatus` (incl. `Unreadable` non-destructive retry), locked field-level read–validate–merge–write, `ApplyDirty`, unified version-checked `input` slot persistence + 2s backoff + wasm `pagehide` flush; `GameConfig` (`with_default_studio_settings`, `with_default_game_settings`, `allow_window_settings`, `allow_bloom`) + manifest-export nulling + editor clearing (incl. `input_settings_path`); pre-`init` & post-`init` audio apply; `WindowManager::set_fullscreen` + startup fullscreen; `Renderer::set_vsync` + `RenderManager::set_vsync` + single post-`init` bloom baseline; `Strings::tr_or`; `UIContext::is_blocked_above`; runner modal latch + `EditorGame` `inner_modal_active` gate; `docs/WEB_SAVES.md` update | `insiculous_2d` | `cargo test --workspace`, `cargo clippy --workspace --all-targets`, `scripts/check_features.sh`, `scripts/check_wasm.sh` |
| **Batch 2** | `crates/input`: `source_label.rs`, neutral-rearmed `capture_local_source` (`Escape`/`Start` reserved, `prefer_analog_triggers`), axis-driven `move_x`/`move_y`, `GamepadManager::connected_ids`, `PhysicalControl` trigger-alias conflict check + full-scan transactional `rebind_with_swap` & `assign_pad_and_rebind` (non-rebindable `Menu`, swap-destination check, `WouldStrand` guard), `assign_pad_swap`, template-seeded `ensure_local_players`, atomic `reset_all_to_defaults` & transactional `reset_player_to_defaults`; `engine_core::menu_input`: `read_local`, `read_local_horizontal`, `read_local_tab_delta`, `read_local_start_pressed` | `insiculous_2d` | `cargo test -p input -p engine_core`, `cargo test --workspace`, `cargo clippy --workspace --all-targets` |
| **Batch 3** | `engine_core::settings_menu/` (`descriptor.rs`, `layout.rs` unified scroll + compact tier, `mod.rs`, `render.rs`, `tests.rs`), unified `PauseMenu` with immutable Escape/Start entry & embedded `SettingsMenu`, `hello_world` example migrated onto `ctx.settings` + `SettingsMenu` | `insiculous_2d` | `cargo test --workspace`, `cargo clippy --workspace --all-targets`, `scripts/check_features.sh`, `scripts/check_wasm.sh`, `scripts/check_games.sh --test` |
| **Batch 4** | Wire `.with_default_studio_settings()`, `.with_default_game_settings("<site-slug>")`, Title + Pause `SettingsMenu`, per-game `SettingsDescriptor` (localized action keys + screen-shake scaling + Language routing), and locale keys across all 6 games (`pong`→`tong`, `snake`→`bratdog`, `frogger`→`chicken-coop`, `breakout`→`food-pyramid`, `asteroids`→`meatieroids`, `space_invaders`→`toast-busters`) + `game-template`. Bump `--kind games` WASM bundles only (4-place immutable version contract) + refresh `insiculous_web/tests/test_game_progress.py` digests; `/playground/<slug>/` editor bundles intentionally deferred in Batch 4 | `games/*`, `insiculous_web` | `insiculous_2d/scripts/check_games.sh --test`, working-set root `scripts/check-game-progress-fixtures.sh`, `insiculous_web` `npm run verify` |
