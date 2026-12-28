@training.md


# Solo Session Guardrails — READ FIRST (applies to every model)

This project is worked on by different Claude models across sessions. These rules
encode lessons already learned here — following them is cheaper than re-learning them.

## Non-Negotiable Workflow
1. **Never invent an API.** Before calling any engine function, `grep` for its
   definition or an existing call site. If you can't find it, it doesn't exist —
   check `training.md` or the crate's `CLAUDE.md` instead of guessing.
2. **Small verified steps.** After each edit: `cargo check --workspace`. After each
   feature: `cargo test -p <crate>`. Before claiming done: `cargo test --workspace`
   AND `cargo clippy --workspace --all-targets` (both must be fully clean —
   0 failed, 0 ignored, 0 warnings). Use the `/finish-task` skill for the full checklist.
3. **Never claim tests pass without running them.** Never delete/weaken a failing
   test to make it pass, never add `#[ignore]` or ` ```ignore ` doc examples
   (GPU/window-bound doc examples use ` ```no_run `).
4. **Do only what was asked.** No opportunistic refactors, no new dependencies, no
   `#[allow(...)]`, no `unwrap()` outside tests. Files stay under 600 lines — split
   instead of growing.
5. **Comments carry reasons, names carry meaning** (`training.md` § Comment Policy,
   § Explicit Naming and § No `#[allow]` are the rules; the Sep 2026 cleanup is why).
   `///` states the contract in a few lines. `//` survives only as a pitfall, an
   invariant, or a failed approach — never narration of the next line, never a
   numbered section header. Say why, not where it was decided: no issue numbers,
   reviewer tags, audit sections or sprint names in source. The gate is a grep,
   part of `/finish-task` Gate 3 and of every batch gate — nothing runs it at commit
   time, so run it yourself:
   `grep -riEn "//.*(kimi|codex|astra|gemini|issue #[0-9]+|GPP-[0-9]+|audit §|\(#[0-9]+\)|#[0-9]{1,4}\b|Sprint [0-9])" crates src examples --include=*.rs`
   must print nothing. It reads comments only, so a string may name a tool or a `#7`. No abbreviations, loop variables included; a value in
   converted units says so (`position_meters`). Too many parameters means a
   context struct, never a tuple parameter or an `#[allow]`.
6. **When stuck after 2 attempts, stop thrashing.** Consult the Godot oracle (below),
   write findings to `coordination/BLOCKERS.md`, and report to the user with what you
   tried. A clear blocker report beats a wrong "fix".
7. **Use the project skills** for recurring tasks: `/add-component` (wire a new ECS
   component through registry + editor), `/new-game` (20-games-challenge scaffold),
   `/finish-task` (definition-of-done verification), `/game-programming-patterns`
   (choosing or reviewing an architecture pattern; the engine's decision of record for each
   of the book's 19 patterns lives in `.claude/skills/game-programming-patterns/`, which any
   harness or reviewer can read even where it can't load the skill).

## Single Sources of Truth (edit HERE, nowhere else)
| Concern | The one place |
|---------|---------------|
| Editor-visible components | `crates/editor/src/stored_component.rs` — one line in `editor_component_registry!` |
| Dynamic component tier (create/insert/extract/remove by name) | `crates/ecs/src/component_registry/` — builtins in the global-init closure; downstream crates call `ecs::register_components(\|r\| r.register::<T>())` at startup (physics via `engine_core::component_registration`, games in `main()`); the editor's `editor_component_registry!` is a TYPED WIDGET OVERLAY on top, its `stored_component/dynamic.rs` bridges the rest by name |
| Scene RON schema (load) | `crates/engine_core/src/scene_data.rs` — `ComponentData` enum + `scene_loader.rs` |
| `.sheet.ron` sidecar schema | `crates/engine_core/src/sheet_file.rs` — `SheetFile` + `parse_sheet_file` + `into_parts` (validation lives here too) |
| Aseprite master reader and frame compositing | `crates/engine_core/src/aseprite/` — `decode_aseprite`. The working set's `scripts/check-aseprite-parity.sh` compares it with the art export. |
| `.mid.ron` song sidecar schema | `crates/music_midi/src/song_file.rs` — `SongFile` + `parse_song_file` / `write_song_file` + `SongFile::validate` (`song_file/validate.rs` holds every check); `docs/SONG_FORMAT.md` is the author's guide |
| Native development harness | Optional gameplay bookmarks live in `crates/engine_core/src/bookmarks.rs` (INSICULOUS_BOOKMARKS=1). The `harness` feature adds F8 in `crates/engine_core/src/game/harness/`. Ctrl+K opens the tool directory. Ctrl+I reviews one-turn attachments and Ctrl+G previews local Git operations. F5 selects a project-bound session or previews a text handoff in `sessions.rs`. Each turn streams through a private worker embedding the adjacent `harness_bridge.py`. Ctrl+. cancels while keeping the draft and completed history. From an empty prompt, Up and Down browse the active assistant’s last four answered questions. The wheel and trackpad scroll the transcript. Ctrl+Page Up and Ctrl+Page Down browse completed replies. F1 cycles code blocks and F2 copies the current view. Ctrl+F searches completed exchanges and Ctrl+J manages manual local snapshots. Ctrl+P previews a project listing in explorer.rs. F6 approves the listing and F2 switches from path filtering to content search. Ctrl+L previews local source references from completed replies. F2 stages selected lines and F3 requests a replacement in the viewer. Ctrl+Enter sends the preview. Only F6 after diff review writes via proposal.rs. Ctrl+U reviews source undo for the active assistant. Ctrl+T previews local workspace tests in test_runner.rs with F6 to start and F1 to cancel. In that preview F3 reopens the last completed run and F4 clears it. Each chat retains a workspace test result and a separate result for other operations in memory. In results, Shift+Up/Down selects diagnostics, F2 stages them, F4 finds a compiler location and Enter opens it. In an idle chat, Shift+Enter inserts a newline. Drag the prompt to select text or the left edge to resize. Ctrl+V pastes, Ctrl+C copies the selection, draft or current reply, and Ctrl+Shift+C copies the reply directly (Command on macOS). The separate `scripts/harness_edits.py` terminal owns opt-in rename and source approvals across editor launches. The optional F4 scene tools inspect a selection (Enter) or a saved scene (F7, including empty scenes) and share typed edits in `crates/engine_core/src/scene_edit.rs` and use `harness/scene/` and `scripts/scene_mcp.py`. See `docs/HARNESS.md` for the protocol and offline tests. |
| Editor song mutation | `SongDocument::apply` in `crates/editor/src/song/` — the one path the Conductor panel's GUI and the command API's `song edit` both take; the song's own `SongHistory` |
| Which program opens which file, and what reloads on save | `crates/editor/src/external_tools/file_type.rs` — `FileType` → its `ToolCategory`, its `{project}` base and its `ReloadPolicy`; `docs/EXTERNAL_TOOLS.md` is the user's guide |
| Animation clip wire format | `ClipData` in `scene_data.rs` — ONE DTO shared by scene RON and `.sheet.ron` |
| Player markers | Use `players_menu::markers::layout` for two moving actors. Supply centers in top-left coordinates, the playable area clear of score text, and the largest reach of the art. Transform the results with the actors and pass them to `markers::draw`. A game with fixed lanes can send its own bounds to `draw`. |
| World → RON save | `crates/engine_core/src/scene_serializer/components.rs` — table behind `extract_components()` (the ONLY save pipeline) |
| Inspector writeback / undo merge | `apply_component_edit()` in `crates/editor/src/component_editors.rs` (called by the registry-generated `edit_all_components`); `SetComponentCommand<T>` (one generic, twelve `Set*Command` aliases, `GIZMO_FIELD_HINT` for drags) in `crates/editor/src/commands/set_commands.rs` |
| Frame timing | `GameLoopManager` (`game_loop_manager.rs`) — there is no other frame timer |
| Single-sheet outfits | Pass the first loaded bare sheet and a list of `SheetLook` entries to `Wardrobe::load_sheets`. Use `SheetLook::optional_asset` with that list during web preload. The reference stays required. Only compatible textures enter the catalog. Games that need multiple roles or layers can use `Wardrobe::load` directly. |
| Gear from its own sheet | Bake only what the gear changes, with the wearer's clips and frames in smaller cells, and put a `WornSprite` on the wearer. The default `Game::render` draws it over his sprite on the same frame, mirrored and turned with him, and whatever covers him covers it. For pieces worn together, such as a hat with a tie, put `WornSprites` on him with the innermost first. Draw them in menus with `Preview::draw_dressed` or `players_menu::draw_dressed_cell`. Gear that differs only in colour from one wearer to the next is one file: `AssetManager::load_dyed_sheet` exchanges its colours as it loads. A sheet for every outfit repeats the whole character in download and texture memory, so prefer this. `src/grips.rs` in the Tong game (`games/pong`) and `src/wardrobe.rs` in Toast Busters (`games/space_invaders`) are the examples. |
| Player names | For a locale with a decorative font, capture `players_menu::names::PlayerFont` just after setting the game font in init. Use its draw scope for Players and seat numbers. Give `names::draw_name` only the result of `Wardrobe::label` so a shared picture stays anonymous. Allow at least 16 points of height. |
| Making a player with pictures | `players_menu/creator/` is what a game with `Wardrobe::with_codes` shows before a player's first match and from Profile: one question a screen, everything filled in, one big button. `layout.rs` places it for drawing, taps and arrow keys alike, so add a control there first. It covers the whole phone screen, so the pad goes away. Gear worn in several places at once needs `Wardrobe::load_with_rules` and a `GearRules` of slots and clashes. In tests, `GameHarness::choose_on_player_screen` presses what a screen reader would. |
| Local arcade players | `crates/engine_core/src/players/` owns the per-game roster. The `player-menu` feature adds `players_menu::PlayersMenu`, preview and sheet checks. With that feature, standalone games call `players_menu::route_page_tab` after drawing widgets on every update path, including overlays. Pass `TabUse::Menu`, `Actions(&[...])` with exactly the active local input slots, or `Custom` for raw Tab controls. Settings and editing widgets retain Tab. Pause releases gameplay controls to the page. Native calls do nothing and editors handle traversal separately. |
| Party Room seats | The browser host calls `set_remote_seats?.(mask)`, bit `n` for seat `n`, on every membership change and with 0 on teardown. This wasm export is part of the remote bridge even without `player-menu`. Earlier bundles may lack it. Native hosts and tests queue `InputEvent::RemoteSeatsChanged`. A party mode for more than two reads the same seats through `PartySeats`, and passes `route_page_tab` its `TabUse::Actions(PartySeats::local_players())` in a match and `PartySeats::lobby_tab_use` in the lobby. In a party mode draw each player with `Wardrobe::worn_by`, and everyone with `PartyResult::shown` once the match is over. While the profile screens hold the frame, still call `PartySeats::update`. Use `PlayersMenu::local_seats` for the editor and equipped actors. `Wardrobe` already does this. Local and phone gameplay input still combine. |
| Local names on a shared screen | Use `PlayersMenu::hud_label` for committed names and always draw seat numbers. A browser host starts the video track disabled and calls `set_room_picture_listener` with a synchronous callback that combines permission to show the picture with the host’s consent. While subscribed, HUD names stay hidden. Opening Players or hiding the page disables the picture until two successful presentations on separate visible frames. Stop the track on setter failure and before clearing the listener. This export requires `player-menu`. |
| Editor colors | `crates/editor/src/theme.rs` `EditorTheme` tokens — never hardcode colors in panels |
| Behavior | `crates/ecs/src/behavior.rs` — wire-frozen contract, `engine_core::scene_data::BehaviorData` is a type alias |

## Known Footguns (silent bugs already paid for once)
- **Physics ignores `Transform2D.scale`.** Colliders are absolute-pixel sized; sprites
  scaled via `scale` will visually drift from their collider. Games use
  `RENDER_UNIT = 80` (scale × 80 = pixel size). Check the collider overlay (C key in
  editor) when sprites and physics disagree. A collider's shape is one of six —
  `Box`, `Circle`, `CapsuleY`, `CapsuleX`, `Capsule` (between two points of the
  collider's frame) or `Compound` (several shapes, flattened to leaves) — and
  `Collider.offset` moves the whole shape. The in-game debug outline rotates both
  the shape and offset around the body. A compound that is empty after
  flattening has nothing to collide with: the scene loader refuses it with a dedicated error and
  the builder attaches no collider rather than a default box.
- **Live physics edits apply:** editing `Transform2D` on a live physics
  entity teleports the body (velocity preserved) and editing `Collider` rebuilds its
  rapier collider — detected by value-compare against a last-pushed baseline.
  A `RigidBody` config edit (body_type, damping, gravity_scale, can_rotate, ccd)
  reconfigures the body in place; writing its `velocity` on a live body does nothing.
- **`Box<dyn Component>` + blanket `Any` impl:** call `.as_ref().as_any()` /
  `.as_mut().as_any_mut()` before downcasting. Bare `.as_any()` on the Box resolves to
  the Box's own TypeId and every downcast fails (bit us in `ecs/component.rs`).
- **wgpu `queue.write_buffer` flushes at `submit()`, not encode time.** Rewriting one
  uniform buffer between passes in a single submit means all passes read the LAST
  write (broke bloom). One buffer per distinct per-frame value.
- **UI text y = baseline** in `label_styled`. For text inside a box use
  `label_in_bounds_styled` (vertically centers via font metrics) or glyphs straddle
  the box border.
- **Editor keyboard shortcuts must gate on `ctx.ui.wants_keyboard()`**, and raw mouse
  consumers (viewport picking) on `ctx.ui.is_input_blocked_at(mouse)` AND
  `ctx.ui.wants_mouse()` (a widget owns the gesture press→release — note the release
  frame, when click handlers fire, is NOT `WidgetState::Active`) — otherwise typing in
  an inspector field triggers Delete-entity/tool shortcuts, clicks pass through open
  dropdowns, and toolbar clicks silently reselect the sprite underneath.
- **Same-frame spawns:** `PhysicsSystem::set_velocity` and `reset_body` are buffered
  and apply once the body syncs — use them, don't reach for rapier directly.
- **Collision events:** drain once per frame with `physics.take_collision_events()`
  (owned `Vec`, no borrow held) and share the Vec among all consumers (gameplay,
  pickups). A second take in the same frame returns empty — never take twice.
- **Destroying a body on contact-start cancels rapier's impulse.** An entity
  destroyed the frame its collision event fires may never push the other body
  back (corner/gap contacts especially) — the mover sails straight through.
  If the response matters (breakout bricks), apply it in game code; see
  `brick_bounce_velocity` in `../games/breakout/src/gameplay.rs`.
- **`ctx.chaos_mode` is read-write** — the engine persists writes made during
  update/key handlers.
- **ECS access:** `world.get::<T>(entity)` / `get_mut` take `EntityId` by value and
  return `Option`. To update component B from component A, read A first, then
  `get_mut` B sequentially (no simultaneous borrows).
- Trust this file / memory for current test counts, not stale numbers inside older
  docs — when in doubt, `cargo test --workspace` is the truth.

# Agent Teams — Parallel Development System

When dispatching parallel work, use the Task tool to spawn subagents that work on
independent crates simultaneously. Each crate has its own `CLAUDE.md` with domain
expertise and Godot oracle references.

## How to Dispatch Work

**Task source of truth (Aug 19 2026): the org taskboard**
https://github.com/orgs/beinsiculous/projects/1 — query it with
`gh issue list -R beinsiculous/insiculous_2d` (games: their own repos). Always pass `-R`:
a bare `gh` command resolves against the session's working directory, which is often the
working-set root, so it lists and files against the wrong repository.

Open work is grouped into **sprint milestones**; each description records the batch's
internal order and its gates (F3 gates E5). Take the next
unblocked issue in a sprint, not an arbitrary one — `/continue` §1 walks the selection.
A sprint can span repos: the milestone is its per-repo half, the board's `Sprint` field
the half that crosses, and `scripts/check-sprint-sync.sh` in the working set holds the two
together.

Claim by assigning/commenting on the issue; close via "fixes …#N" commits.
`coordination/TODO.md` is a pointer; `coordination/PROGRESS.md` stays the
narrative log. Dispatch subagents by crate:

```
Task(subagent_type="general-purpose", prompt="
  Read crates/ecs/CLAUDE.md for domain context, then work on TASK-XXX:
  [paste task spec from TODO.md]
  ...
  When done, run cargo test -p ecs && cargo test --workspace.
")
```

Launch independent tasks in parallel (single message, multiple Task calls).
Wait for all to complete, then verify with `cargo test --workspace`.

## Coordination Protocol

### Task Lifecycle
1. **Claim**: Comment on / assign yourself the GitHub issue (replaces the old
   `coordination/current_tasks/` lock files)
2. **Work**: Subagent implements the task, writes tests, verifies
3. **Verify**: `cargo test --workspace` must pass (0 failures, 0 ignored)
4. **Log**: Append to `coordination/PROGRESS.md` with timestamp and summary
5. **Close**: Commit message references the issue ("fixes beinsiculous/insiculous_2d#N")

### Parallel Safety Rules
- Dispatch agents to **different crates** to avoid merge conflicts
- Never have two agents editing the same file
- Cross-crate tasks (editor_integration touches editor + ecs) should be single-agent
- After all subagents finish, run `cargo test --workspace` from the coordinator

### Crate → Agent Mapping
| Crate | Domain Focus | Test Command |
|-------|-------------|--------------|
| `ecs` | Components, queries, hierarchy, world ops | `cargo test -p ecs` |
| `renderer` | WGPU pipeline, sprites, textures, shaders | `cargo test -p renderer` |
| `physics` | Rapier2d, colliders, presets, spatial | `cargo test -p physics` |
| `editor` | Panels, inspector, picking, gizmos | `cargo test -p editor` |
| `editor_integration` | Wiring editor to engine, play/pause | `cargo test -p editor_integration` |
| `engine_core` | Game API, managers, scene loading | `cargo test -p engine_core` |
| `ui` | Immediate-mode widgets, fonts | `cargo test -p ui` |
| `input` | Keyboard, mouse, gamepad, actions | `cargo test -p input` |
| `audio` | Rodio playback, SFX and music buses, songs through the conductor | `cargo test -p audio` |
| `music_midi` | Song sidecar schema, owned MIDI data, tempo map, background sequencer, conductor, sources and triggers, sample instruments (no I/O, no rodio) | `cargo test -p music_midi` |
| `common` | Math, shared types | `cargo test -p common` |

## Quality Review Role

After subagents push changes, review their work:
- Run `cargo clippy --workspace` — no new warnings
- Check that file sizes stay under 600 lines
- Verify test names describe behavior, not implementation
- No `unwrap()` outside tests, no `#[allow(dead_code)]` additions
- Cross-reference against Godot oracle if architectural decisions look questionable

## Godot Oracle — Global Reference

When any agent (or you as coordinator) is stuck on design decisions, consult Godot:
Use `WebFetch` on `https://github.com/godotengine/godot/blob/master/<path>`

**Quick lookup by feature area:**
- Editor architecture: `editor/editor_node.cpp`
- Entity CRUD: `editor/scene_tree_dock.cpp` — `_tool_selected`
- Inspector: `editor/editor_inspector.cpp` — `_property_changed`
- Viewport picking: `editor/plugins/canvas_item_editor_plugin.cpp` — `_gui_input_viewport`
- Undo/redo: `core/object/undo_redo.cpp`, `editor/editor_undo_redo_manager.cpp`
- Scene save/load: `scene/resources/packed_scene.cpp`
- 2D rendering: `servers/rendering/renderer_canvas_cull.cpp`
- 2D physics: `servers/physics_2d/godot_step_2d.cpp`
- Node hierarchy: `scene/main/node.cpp`

**Rule:** Study Godot's *design patterns*. Adapt to our Rust ECS architecture. Don't copy C++.

## When Stuck — Escalation
1. Agent consults its crate's `CLAUDE.md` Godot oracle table
2. Agent uses `WebFetch` to read relevant Godot source
3. If still stuck, agent writes findings to `coordination/BLOCKERS.md`
4. Coordinator reviews blockers, may reassign or break down the task

## Coordination Files
- `coordination/TODO.md` — Task queue (highest priority at top)
- `coordination/PROGRESS.md` — Completed work log
- `coordination/BLOCKERS.md` — Issues with what-was-tried documentation
- `coordination/current_tasks/` — Lock files for active work


# Insiculous 2D - AI Agent Notes

**Reference:** Use `training.md` for detailed API, patterns, and examples
**This section:** Project status, architecture, and high-level guidance
(this whole file is the single agent ruleset — `AGENTS.md` is a symlink to it)

## Project Status (July 2026)

### Core Systems Complete
- **ECS**: HashMap-based per-type storage, type-safe queries, data-driven UI components (UiLabel/UiPanel/UiButton + UiAnchor), named-clip `SpriteAnimation` over `SheetGrid` (`play`/`ensure_playing` by clip name; `SpriteAnimationSystem` writes `Sprite.tex_region`)
- **Renderer**: WGPU 31, instanced sprites, SDF shapes (rounded rects/circles/borders in the sprite shader), nearest/linear `TextureFilter`, device-loss fail-stop (`DeviceLossLatch` in `device_status.rs` — wgpu lost/uncaptured-error callbacks, every render-path entry guards; same-size/zero-size surface reconfigures deduped)
- **Physics**: Rapier2d integration, presets, editor-facing enum helpers (`RigidBodyType::ALL/label/index`, `ColliderShape` variant cycling with dimension carry-across)
- **UI**: Immediate-mode, `UiLayer` z-bands (per-layer draw collection flushed in enum order at end_frame — Content/PanelChrome/Floating/Modal/Tooltip/DragGhost; `begin_overlay` = Floating sugar), fontdue integration, real text editing (cursor/selection/key-repeat; numeric `float_input` with drag-scrub/arrow-nudge/soft-range + red invalid state (`FloatFieldOpts`/`FloatInputResult`) + free-form `text_input`, full A–Z/space typing; `focus_text_input` programmatic focus; widget-keyed `take_edit_commit_for`/`take_edit_commits_since` commit queries and `is_scrubbing(id)` scrub query), hover tooltips (`UIContext::tooltip(anchor, text)` on a rest-to-show timer, one per frame, drawn on `UiLayer::Tooltip`), the pointer-shape request (`CursorIcon` + `request_cursor`/`requested_cursor`, mapped to the platform by the host), Image draw command
- **Input**: Event-based, generic action mapping (`InputMapping<A>`) + player-aware `InputSettings` layer (P1/P2 device routing, axis-as-button, serde bindings) + gilrs hardware backend in engine_core (GAP-001 closed Jul 2026)
- **Audio**: Rodio backend in three seams — `manager/mod.rs` (device/SFX), `manager/music.rs` (recorded music/buses), `manager/song.rs` with `song/transport.rs` and `song/replace.rs` (songs played by the conductor: `play_song`, triggers, the transport and beat queries, a song replaced at the next bar line; one music slot shared with recorded music) — gesture-gated web upgrade (`enable_output()` + pending music; the engine calls it on the first activation gesture — H7 closed Aug 27 2026)
- **Engine Core**: Game API, managers, scene serializer, generic pickups, shared arcade scaffolding (`MenuInput`, `spawn_background`, `default_playfield_grid`, `RENDER_UNIT`), tilemap render pass, main-camera sync, input-settings JSON persistence (save-on-change dirty tracking), runtime window retitling (`ctx.set_window_title` request + `WindowManager::set_title`), post-tonemap UI render pass (UI draws to the swapchain AFTER bloom/tonemap — authored UI colors display exactly; game/UI batches stay separate end-to-end), `save_store` persistence seam (native atomic files / wasm localStorage + `insiculous-save` event — `docs/WEB_SAVES.md` is the site contract), `Scores` high-score facility (`ctx.scores`), gilrs gamepad backend, PauseMenu + MenuPanel chrome (localizable via `PauseMenuLabels`), localization (`Strings`, RON locale files, per-locale fonts), data-driven UI element pass (`UiButtonPressed` events), input-driven camera look-ahead (`CameraFollow`), texture-filter config knob, sprite-sheet pipeline (`load_sprite_sheet`, `.sheet.ron` sidecar schema in `sheet_file.rs`, sidecar-as-SSOT scene reload, sidecar-declared filter on scene texture refs, E5 tex_region/visible/#solid:RRGGBB scene round-trip), GPU device-loss fail-stop (RenderManager surface-error streak escalation + `GameRunner.render_fatal` — the frame loop STOPS on device loss instead of submitting to a dead queue, which crashed Firefox's in-process WebGPU; web shows "reload the page", native takes clean shutdown)
- **Editor**: Dockable panels (hide/collapse/resize, View-menu toggles with check marks and toolbar strip toggle buttons, persisted layout), viewport, inspector (incl. string fields + UI components), hierarchy, asset browser + drag-drop state, typography/theme tokens (WCAG surface ladder surface_0..4 + popup_border with luminance guard tests), command API Stages A+B (`command_api/` — list/describe/selection/scene/commands queries + set/add/remove/rename/create/delete/select/undo/redo/save/batch write verbs, ALL through CommandHistory so API mutations are GUI-undoable; name-first EntityRef, transport-agnostic dispatch, generic `SetComponentValueCommand` over `StoredComponent`, non-finite rejection + GUI-parity hard floors), CommandHistory dirty watermark (id-of-top; merges reassign ids + clear redo), crate-shipped DejaVu chrome fonts (regular/bold/mono via include_bytes), shared `ScrollState` (inspector/hierarchy/assets), width-aware inspector layout (`row_layout.rs` pure layout math — measured/ellipsized labels, composite Vec2/RGBA rows in `composite_rows.rs`, right-aligned remove [X]), editable entity Name (registry builtin + `SetNameCommand`; F2 inline rename in the hierarchy via `focus_text_input`, unnamed entities materialize a Name only on non-empty commit, duplicate-name status-bar warning on BOTH rename paths), fully editable Behavior strings + EntityTag (string_edit) and RigidBodyType/ColliderShape cycle rows (the audit's fake '  Type:/  Shape:' sub-headers are gone — they're real fields now), numeric-field UX (#30: drag-scrub + arrows + soft ranges — friction 2.0 finally DISPLAYS as 2.00, `edit_normalized_f32` deleted; degrees with ° wrap on rotations; `CommandHistory::break_merge` gesture boundary), drawn authoring grid (#36: pure `grid_segments` LOD/axes + `render_grid_overlay` clipped ui.lines — the sprite pipeline with zero callers is gone), fixed gizmos (#38: default tool Move, annulus rotate ring with click-through center, multiplicative per-axis scale, panel clipping, multi-root drags committing ONE undo entry, Escape cancel with polled latch), reachable non-residual-eating snapping (#37: View-menu toggle + S + hold-Ctrl, primary-anchor snapped delta shared across roots, zero-grid NaN guard), visible marquee (#39: live fill+border rect, (0,0) sentinel dead, Ctrl toggles/Shift adds, Escape cancels incl. sub-threshold presses; `SelectionRect` deleted), ONE chord-aware shortcut system (#40: editor-owned `EditorBinding` Chord/KeyAnyMods/Mouse + `resolve` with exact-chord-wins and full-tuple eviction, single `dispatch_editor_action`, arrow-nudge as merging `NudgeCommand` = one undo per key hold, Escape cascade, Ctrl+A, entity clipboard `clipboard.rs` — `SpawnTreeCommand`/`DeleteTreeCommand` with whole-subtree undo and GPP-14 id-stable redo; Duplicate/Cut refactored onto them); the editor also runs in the browser at `/playground/` on wasm32/WebGPU (the `playground` crate: IndexedDB project store, JS bridge, zip export/import)
- **Editor Integration**: `run_game_with_editor()` wrapper + inspector writeback + play/pause/stop + scene save/load + viewport↔render camera sync + asset browser panel + editor prefs persistence + editor-font scoping (locale fonts apply to the game view only) + engine-time freeze outside Play (particles/animations hold still while Editing) + play-session data-loss guards (save/new/open refused mid-simulation, snapshot loss warnings on Play and Stop; load_scene parses + dry-runs into a scratch World before touching the live one), --api stdin/stdout query+write transport (hosted create/save verbs — factories + save choke point; `ApiSession` batch committed on Play, discarded on Stop), OS-title dirty indicator, unified key dispatch (`handle_editor_key` → `EditorInputMapping::resolve` → `dispatch_editor_action`; polled Q/W/E/R path deleted) + entity clipboard handlers + multi-root gizmo drag state (`gizmo_drag.rs` — idempotent apply, one-entry commit, Escape restore), `ProjectHost` (data-only host for a data project — scene + `Scripts`, no game crate — which owns the physics step and steps the script runner)

### Key Metrics
- **Tests**: `cargo test --workspace` is the truth; the invariant is 0 failed, 0 ignored. No doc records a count (Sep 2026 ruling)
- **Code Quality**: every doc example compiles and runs (window/GPU-bound ones are compile-only `no_run`); 0 tracked TODOs in production code (the ARCH-006/GPP-06 dynamic-component gap closed in Sprint 5 #43)
- Games (in `../games/`): breakout, pong, space_invaders, snake, asteroids, frogger — all tested, all clippy-clean, all 2-player; Pong and Frogger are fully localized (en + pirate, locale-driven font); Frogger is the first Tilemap consumer (Jul 2026)

### Current Priority
**The Deion Pivot** drives the roadmap (see `PROJECT_ROADMAP.md`, reworked Jul 28 2026 via adversarial review): the project's identity is **Deion the Insiculous** (SNES-styled hero — ball of DEIONized water with an icicle mohawk — in a food-coded world); the geometry-wars neon look becomes an FX/accent layer. The 20 Games Challenge is **paused at game 7 (Tetris)** while Phases E–I land: **E** engine asset pipeline (nearest filtering, `SheetGrid`, `SpriteAnimation` rework into named clips that actually write `Sprite.tex_region` — today it's disconnected from rendering, `.sheet.ron` sheet import, scene round-trip fixes), **F** `../deion_assets/DEION_STYLE.md` + asset production (Astra draws the sheets and tiles in Aseprite, Jesse draws the concepts and does the cleanup pass, agents do sidecars; 16px cells × 5 = RENDER_UNIT), **G** re-skin all 6 games (Pong → Frogger → Breakout → Snake → Invaders → Asteroids), **H** WASM port (H1 rodio-audio spike first; fetch-by-default assets; WebGPU-only), **I** deploy (Cloudflare Workers site `../insiculous_web/` — owned by Mily's GitHub account `milyramic` since Aug 2026 — then free itch.io via butler; Steam checklist only), **J** Mobile and the stores (outline only, rewritten Sep 25 2026: mobile web, native builds, the six games as free store apps with their AI art, then Insiculous Arcade — the first paid release, hand-drawn art only). **Studio premise (Aug 19 2026): Be Insiculous is an AI dev studio** — AI-assisted development is the product story; the **tiered AI-art rule** replaces "AI art never ships": free releases (website, free itch.io, free store apps) may ship AI art as workflow showcase, paid releases never do (`check_no_ai_assets.sh` gates paid paths only; DEION_STYLE.md §6 is SSOT). E1 (`TextureFilter` knob), E2 (`common::SheetGrid`), E6 (atlas.rs deleted) shipped Jul 30 2026 via adversarial-reviewed batch; H1 WASM spike PASSED same day (stay on rodio; see `coordination/H1_SPIKE.md`, listen test PASSED by Jesse — rodio decision FINAL). E3 (named-clip `SpriteAnimation`, wired to rendering + pause + editor freeze) and E4 (`load_sprite_sheet` + `.sheet.ron` v1 schema in `sheet_file.rs`) shipped Jul 30 2026 via the settled `review/plan-v4.md` — **SCHEMA FREEZE REACHED**. **Aug 19 2026: the Pong web vertical slice SHIPPED** — engine runs on wasm32/WebGPU (`common::clock` + `common::vfs` + web boot fetch, cfg-split frame loop with the native path byte-identical, async renderer init, `renderer::insert_canvas_into_dom`), Pong builds at 2.5 MiB via `scripts/build_wasm.sh`, browser-verified interactive, and the site deploy is staged in `../insiculous_web/` awaiting Jesse's push (I1). **Phase H is COMPLETE (Aug 27 2026)**: H6 save_store + web-saves wave (#6/#17), H7 gesture-gated audio (#8 — `enable_output` + first-gesture hook, pong paddle beep is the demo consumer, browser-verified), H8 wasm CI guard (#7 — `scripts/check_wasm.sh` + `wasm-check.yml`, workspace-scope, arc-lint decided), H5 include_bytes remainder closed won't-do (#9). **Editor Sprint 2 COMPLETE (Aug 27 2026)** — #50 (scene-load data-loss guard incl. AssetManager (path,filter) texture-load dedupe), #24 (CommandHistory dirty watermark + OS-title indicator; the confirm dialog on the Modal layer shipped later), #25 Stage A + #33 Stage B (command API queries + writes, `docs/EDITOR_COMMAND_API.md`, Stage C–D open), #29 (UiLayer z-bands), #28 (shared ScrollState + window-anchored add-component popup on Floating), #27 (crate-shipped DejaVu chrome fonts), #26 (post-tonemap UI pass — the audit's "gamma bug" was the Reinhard tonemap over UI, NOT an sRGB double-encode; WCAG ≥1.35:1 surface ladder + ≥3:1 popup borders, guard-tested). All seven kimi-reviewed; screenshot pass deferred (screen locked during the session). **Editor Sprint 6 ("polish & riders", #46/#51/#54/#55/#66) COMPLETE Sep 1 2026** — every item kimi-reviewed (one plan round + one code round per issue): #66 set/add refuse unissued texture handles, #55 soft-range typed values warn on the status bar, #54 numeric fields in the mono face, #51 primary-selection affordances (hierarchy fills + accent, inspector heading, collider widths, Shift range select), #46 **`GridBackdrop`** — the playfield spring grid as scene data (`ecs::GridBackdrop` + `engine_core::grid::GridBackdropSystem`, normalized rebuilds, `translate` on move, `ripple` impulse channel, `GridBackdropReset` on Stop; the six games' migration is the follow-up issue). **Editor Sprints 3 (#30–#35) AND 4 (#36–#40, "direct manipulation") COMPLETE Aug 28 2026** — all kimi-reviewed (sprint 4: 2 plan rounds + 4 code rounds; follow-up #59 selection-restore-on-undo). **The Web Playground SHIPPED Sep 6 2026** (#48, #49; ten batches, Sep 4–6; `docs/WEB_PLAYGROUND.md`, `docs/SCRIPTING.md`, `docs/WEB_SAVES.md`; the template `beinsiculous/game-template`). **The Playground UX sprint SHIPPED Sep 12 2026** (thirteen batches, Sep 8–12, a handoff loop reviewed by kimi and codex throughout — `coordination/playground-ux/plan.md`, `reviewer-comparison.md` beside it): Stop keeps or discards paused edits, the toolbar strip, the asset browser, the game-only preview, the site's application shell and the `Play ↗` preview window, the first run, the inspector during Play with collapsible sections and the colour editor, quieter overlays / View toggles / tooltips / resizing / Reset Layout, save state, and browser usability plus a performance budget — the focus ring, Tab/Shift-Tab traversal, an idle throttle, and a hard bundle-size gate, `docs/WEB_PLAYGROUND.md` § Acceptance and § Budget. Follow-ups: insiculous_2d#144 (keyboard-only entry into the inspector, scroll-into-view for an off-panel traversal target). Next actionable: the Studio Board — no editor sprint is queued yet as of this writing (`gh issue list -R beinsiculous/insiculous_2d`); F/G asset production continues as the parallel art track (F1 style guide exists — `../deion_assets/DEION_STYLE.md`), plus engine leftovers E5 (gated on F3 for the `#rgba` error) and E7 (alpha-cutoff). Editor: Phase 1 complete; the old Phase-2 (Ideal Editor UI) lettering is retired, and `docs/EDITOR_UX_AUDIT.md` is history (reconciled 2026-09-10, every item marked in the file; its §7 ran as sprints 1–5 and sprint 6, superseded by Playground UX above).
**History**: Phase A (games 1–5) ☑, Phase B (CameraFollow/Lifetime/Tilemap) ☑, game 6 Frogger ☑ (`../games/frogger/`, first Tilemap consumer).
**2-Player + universal input (Jul 16 2026)**: every game is now 2-player (Pong 2P human/AI, Breakout co-op top/bottom paddles + dedicated `*_2p` level scenes, Space Invaders & Asteroids co-op, Snake versus) on the engine's player-aware `InputSettings` layer (`ctx.players`, `GameContext`) with JSON-persisted bindings and gamepad-ready menus. Controller hardware works end-to-end via the gilrs backend (GAP-001 closed same day). Also same-day: universal pause (engine `PauseMenu` — Menu/Esc/Start toggles, Resume/Restart/Quit, world+particles freeze via `ctx.time_scale`) and menu window chrome (engine `MenuPanel`/`MenuStyle` — opaque themed panels, ▶-cursor rows) adopted by every game's menus, game-over screens, and pause overlay.
**Panels + data-driven UI + localization (Jul 16 2026)**: editor panels hide/collapse/resize with the layout persisted to `editor_prefs.json` (View-menu toggles with check marks, Reset Layout, toolbar follows the scene view); localization is engine-native (`ctx.strings` — `assets/locales/*.ron` tables, `tr()` with en fallback, per-locale fonts, font-aware glyph caches; editor chrome keeps its own font while the game view localizes); game UI is data-driven via `UiLabel`/`UiPanel`/`UiButton` components (anchor+offset placement, `@key` localized text, `UiButtonPressed` events, full scene round-trip + inspector editing, hidden in the editor until Play). hello_world/editor_demo demo both (L key / View→Cycle Game Locale); Pong is the first fully localized game (en + Pirate with BlackSamsGold font, localized menus/HUD/pause/achievements with a Language title item).

### Technical Debt (on the board since Aug 28 2026)
- Open debt = Studio Board issues with the `tech-debt` label
  (`gh issue list -R beinsiculous/insiculous_2d --label tech-debt`; games debt
  on the game's own repo). The per-crate `TECH_DEBT.md` and `ANALYSIS.md` files are
  retired — never recreate one; file/update an issue instead. Each crate guide's
  "Pitfalls and their guard tests" table is the index of the test that fails when a
  known trap regresses: a renamed test updates its row, and `— none` means the trap is
  unguarded, not that the row is stale.
- **Unfinished work becomes an issue.** Anything you don't finish — work you deferred,
  debt you created, a follow-up you spotted — is filed before you report done. Never
  buried in a doc, never left as a bare `TODO:`, never dropped. The `file-issue` skill
  carries the shape; `sprint-planning` groups issues into shippable batches.
- `log_archive.md` — resolved/completed history (incl. the closed Jul 2026 Game Programming Patterns audit); close the issue and, if the resolution carries reusable lessons, append them there

## AI-Friendly Development Principles

This engine is designed to be developed collaboratively with AI agents. Follow these principles:

### Everything Must Be CLI-Testable
- **All logic must be testable without a GPU or window.** Every test runs headless — including doc tests. Doc examples that genuinely need a window/GPU/device use ` ```no_run ` (compile-checked, not executed); never ` ```ignore `.
- **`cargo test --workspace`** is the single command to validate the entire engine. It must always pass.
- **`cargo test -p <crate>`** tests individual crates in isolation. Use this for faster iteration on a single system.
- **No manual testing required.** If a feature can't be verified by `cargo test`, it needs a test. AI agents can't click buttons or look at screens.
- **Prefer unit tests over integration tests.** Unit tests are faster and give better error localization. Integration tests are for cross-crate interactions.
- **Test names describe behavior**, not implementation: `test_selection_toggle_adds_and_removes` not `test_toggle_method`.

### Code Must Be Readable by AI
- **Explicit over implicit.** No hidden side effects, magic numbers, or clever tricks. AI agents read code linearly.
- **Small, focused files.** Files over 600 lines should be split. AI context windows are limited.
- **Consistent patterns.** Use the established patterns (Manager pattern, Component pattern, etc.) so AI can predict structure.
- **Strong typing.** Enums over strings, newtypes over primitives. Let the compiler catch errors AI might miss.
- **Doc comments on public APIs.** AI agents use these to understand intent without reading implementation.

### Verification Before Claims
- **Run `cargo test --workspace` before claiming any work is done.**
- **Run `cargo check --workspace` to catch compile errors fast** (faster than full test suite).
- **Check for warnings with `cargo clippy --workspace`** when doing cleanup work.
- **Never claim "tests pass" without actually running them.**

### Workflow for AI Agents
1. **Check the Studio Board** for current priorities (`gh issue list -R beinsiculous/insiculous_2d`); `PROJECT_ROADMAP.md` carries the vision + settled decisions
2. **Read `training.md`** for API patterns and coding guidelines
3. **Check the crate's `tech-debt` issues** (`--label tech-debt`) and its `CLAUDE.md` for known constraints
4. **Write tests first** when implementing new features
5. **Run `cargo test -p <crate>`** after each change to catch regressions fast
6. **Run `cargo test --workspace`** before considering work complete

## Recurring Themes

### ChaosMode (engine_core)
Project-wide "Normal / Insane / Ridiculous / Insiculous" intensity selector
carried on `GameConfig.chaos_mode` and mirrored on `GameContext.chaos_mode`.
The engine ships *no* gameplay logic for the variants — each game interprets
them per its own mechanics (Pong: Insane doubles ball speed per paddle hit,
Ridiculous starts with 2 balls, Insiculous = both). Helpers: `ChaosMode::ALL`,
`is_insane()`, `is_ridiculous()`, `label()`. Games that let the player pick at
runtime keep their own field as the source of truth; the engine field is for
games that set the mode once at startup via `GameConfig::with_chaos_mode()`.

## Architecture

### Manager Pattern (engine_core)
`GameRunner` is a thin orchestrator (`game.rs`) over three focused managers (holding `UIContext` directly):
- `GameLoopManager` - Frame timing (the ONLY frame timer)
- `RenderManager` - Renderer/sprite pipeline lifecycle
- `WindowManager` - Window creation and size tracking

Supporting modules: `game_config.rs`, `contexts.rs` (GameContext/RenderContext), `ui_integration.rs` (UI→renderer bridge), `glyph_texture_cache.rs`, `behavior_runner.rs`. (Refactoring history: `log_archive.md`.)

### Editor Integration
The `editor_integration` crate bridges `engine_core` and `editor` without circular deps:
- `EditorGame<G: Game>` — transparent wrapper that implements `Game`, intercepts all methods to add editor chrome
- `run_game_with_editor(game, config)` — public entry point, wraps game and enforces min window size (1024x720)
- `panel_renderer/` — panel content rendering (scene view, hierarchy, inspector)
- `EditorPlayState` (`Editing`/`Playing`/`Paused`): game logic runs only during Playing; `WorldSnapshot` typed-clone capture on Play, restore on Stop; while Playing the inspector draws its ordinary rows read-only (same rows, same heights, muted, no widget ids) and the heading says " · live"

**Dependency graph:**
```
engine_core ──→ ecs, renderer, input, physics, audio, ui
editor ──→ ecs, ui, input, renderer, physics, common, music_midi (no synth)  (NO engine_core dep)
editor_integration ──→ editor, engine_core, ecs, ui, input, renderer, common, audio
insiculous_2d (root) ──→ editor_integration (optional, behind "editor" feature)
```

Notes: Escape is NOT a hard-coded exit — it flows to `Game::on_key_pressed()`. `editor_demo.rs` wraps the full PlatformerGame (shares `examples/hello_world/platformer.rs` with `hello_world.rs`). A standalone editor binary exists: `cargo run --bin editor --features editor -- /path/to/project`.

In the native editor, File → Exit and the window close button both confirm unsaved scene edits before unsaved song edits. The prompt holds the simulation. To save while Play is active, use Stop first so the editor restores the authored scene and handles paused edits. The engine calls `Game::on_close_requested` for an OS window close, and the editor honors the game's decision after its own prompts.

## Review workflow

Approved plans and ≥100-changed-line commits get an adversarial review by a different vendor's CLI (`.claude/skills/adversarial-review/SKILL.md`, `.kimi-code/skills/adversarial-review/SKILL.md`, `.agents/skills/adversarial-review/SKILL.md`; hooks in `.claude/settings.json` running `scripts/plan-review-hook.sh` and `scripts/commit-review-hook.sh`). Put each review conversation in its own `review/<subject>/` directory (gitignored transients; claim with plain `mkdir review/<subject>`).

**`ADV_REVIEWED=1` is an assertion, not a skip.** Retrying a denied commit with `ADV_REVIEWED=1` asserts the review actually happened — it is not a way to skip one. Skipping is the developer's call, made in the last lines of the commit message (`Adversarial-Review-Skipped: <reason over 10 characters>` and `Skip-Signed-Off-By: <name>`); the hook cannot tell who typed them, so an agent never writes those trailers — it asks instead.

## Quick Reference

**Commands:**
```bash
cargo check --workspace              # Fast compile check (no tests)
cargo test --workspace               # Run every test (0 failed, 0 ignored is the invariant)
cargo test -p editor                 # Run editor tests only
cargo test -p editor_integration     # Run editor integration tests
cargo test -p ecs                    # Run ECS tests only
cargo clippy --workspace             # Lint check
cargo run --example hello_world      # Run platformer demo
cargo run --example editor_demo --features editor  # Run editor demo
cargo run --bin editor --features editor -- ../games/pong  # Standalone editor on a project
scripts/check_games.sh               # Check every game in its GAMES list (default + editor features, both wasm checks)
scripts/check_games.sh --test        # Test every game in its GAMES list (default + editor features, both wasm checks)
scripts/check_guide_tests.sh         # Every crate guide's pitfall-table citation names a test that exists
node --test scripts/check_room_picture.mjs  # Part of the wasm gate
scripts/check_features.sh            # engine_core compiles and is clippy-clean with --no-default-features
# After editing Players controls.js run both checks by hand. They use the sibling
# insiculous_web install or PLAYWRIGHT_FROM=/absolute/path/to/package.json with Playwright.
node scripts/check_player_focus.mjs chromium
node scripts/check_player_focus.mjs firefox
scripts/check_audio_provenance.sh    # Every audio file under assets/{music,soundfonts,sounds} or a crate's fixtures/ is named in a LICENSE beside it
scripts/check_project_layout.sh examples  # A project's asset tree follows docs/PROJECT_LAYOUT.md (also each crates/playground/assets/projects/*; check_games.sh runs it per game)
```

**Key Files:**
- `CLAUDE.md` - This file: guardrails + status + architecture (`AGENTS.md` is a symlink to it)
- `training.md` - Detailed API, patterns, examples
- `PROJECT_ROADMAP.md` - Vision + settled decisions + phase map (open tasks live on the Studio Board)
- Studio Board (https://github.com/orgs/beinsiculous/projects/1) - ALL open tasks incl. tech debt (`tech-debt` label)
- `log_archive.md` - Resolved/completed history (append lessons when closing work)
- `examples/hello_world.rs` - Working game demonstration
- `examples/editor_demo.rs` - Editor demo (requires `--features editor`)
- `examples/conductor_demo.rs` - Two enemy kinds on one shared song part: eligibility, despawn, the two pauses, `--stress` (its tests run under `cargo test`)
- `src/bin/editor.rs` - Standalone editor binary
- `../games/` - Sibling dir: one cargo project per game (pong, breakout, space_invaders)

**Test Status:** run `cargo test --workspace`; the only acceptable summary is 0 failed, 0 ignored.
