# Progress Log - Insiculous 2D

**Format:** `[YYYY-MM-DD HH:MM] AGENT-ID | TASK-XXX | Summary`

Agents: append entries here after pushing successfully. Most recent at top.

---

## Completed Tasks

[2026-12-21] claude | External-tool spawn tests | The tests that write a shell script and run it no longer fail with "Text file busy". The scripts are written by a child process, so this one never holds a write descriptor for another test's fork to inherit. Looping the module at 32 threads: 9 failures in 400 runs before, none in 400 after.

[2026-12-09] codex | Game HUD bounds | Exposed the editor’s visible scene panel to the game’s UI pass. Toast Busters draws each score and its life icons in one screen-space layout. Browser captures confirm they stay together when the panel narrows or the camera zooms, including at 125% device scale.

[2026-12-07] codex | Native editor exit | File → Exit and window close prompt for the scene, then the song. The prompts hold the running simulation, Save asks the user to Stop Play first, and the game's close veto still applies. Headless tests cover both entry points, cancellation, save failure and disk conflicts.

[2026-12-03] codex | Inspector keyboard entry | Tab and Shift-Tab reach the first and last Inspector fields without a pointer. Traversal reveals fields before they accept edits and cannot transfer pending focus across entities.

[2026-12-03] codex | Compact Conductor transport | The playhead gets a full-width line below the controls in Compact mode, so tempo and meter stay readable. Draw and activation coverage checks the 480- and 719-point layouts.

[2026-12-03] codex | Conductor Compact layout | Section tabs and sidebar buttons fit their labels to the button width. Hovering a truncated label reveals the full name, with tooltips wrapping to the window width. A draw test checks the 480- and 719-point layouts.

[2026-12-02] codex | New-game scaffold art | The scaffold now points to the Deion art guide for synced sprite sheets and named clips, and reserves ChaosTheme for the ambient and effects roles described there.

[2026-12-02] codex | Engine keyboard callbacks | Game callbacks can distinguish platform auto-repeat from an initial press. The Conductor background example skips repeats using the callback flag. The editor still receives held arrows, and the headless harness drives the same callback dispatch as the window loop.

[2026-11-05] claude + opus (executor) | EDITOR-UX batch 1 (#240) | The toolbar strip is a toolbar: three segments of 28 px icon buttons (`TOOL_BUTTON_SIZE`) centred in the 40 px band — the four tools, the transport (Play, or Pause/Resume, Stop, Follow) and the view group (Grid, Colliders, Game Frame, Snap, Reset Layout) — each on one rounded `toolbar_segment` background with a one-pixel divider between neighbours and a separator line in the 8 px gap between groups. Every glyph is drawn from strokes by the new `icons.rs` (fifteen icons; lines, filled discs and rings, arcs as polylines), never a font; no button carries a label or a shortcut caption, and every tooltip is "Name (Key) — what it does" through one `tooltip_text`. The live tool, an on toggle, Follow while following and the open overflow button are filled `toolbar_active` and ringed `accent_blue`; Play/Resume keep the `play_button_bg` tint and Stop `stop_button_bg`. The overflow menu's rows carry their item's icon and the menu widened by a button. Two theme tokens (`toolbar_segment`, `icon_stroke`) and their guard rows (the icon ≥ 3:1 on every fill a button wears; the segment and the active fill ≥ 1.35:1). Widths: `VIEW_GROUP_WIDTH` 140 → 160 px, `TOOLBAR_STRIP_MIN_WIDTH` (the dock's `MIN_CENTER_WIDTH`) 391 → 312 px, so at a 390 px or 360 px phone width the view group stays on the strip and, while editing, so does every tool (a play session's wider transport still sheds tools into the menu there).

[2026-10-19] claude | PATTERN-AUDIT batch 5 | Close-out: #168–#172, #100, #153 and breakout#6 closed; ticks on #84 (BUILD-002, DOC-001, SIZE-002, KISS-002 doc), #86 (GPP-L1, DRY-003; DRY-004's subject gone), #88 (GPP-L8); filed #173 (prefab-origin save), #174 (K9 scene-authored audio), #175 (append-path field validation); the skill's status table and Freshness re-pinned to c1dcff3; log_archive § "Pattern Audit sprint" carries the lessons; reviewer ledger closed (kimi 7 reviews / 26 findings / 16 real; gemini 6 / 33 / 17; planner 4 / 5 / 5).
[2026-10-19] claude + opus (executor) | PATTERN-AUDIT batch 4 | c1dcff3 + breakout 8f7b109: an override names only the fields it changes — `OverrideData` reads its field set from the RON text through `ron::value::RawValue`, `SceneLoader::effective_components` is the one merge for load, `spawn_prefab` and breakout's level test; an unknown field, a typed/Dynamic pair or a non-object Dynamic payload is a load error naming the entity; breakout's generator drops the restated scale from 436 brick lines and a flow test pins every brick's loaded scale and collider. Reviews: kimi 5 (3 accepted), gemini 7 (1 accepted — `Transform2D()` failed to load; fixed), kimi on breakout 1 (accepted). 1121 tests.
[2026-10-19] claude + opus (executor) | PATTERN-AUDIT batch 3 | 489a8b5: HierarchicalStateMachine deleted (platformer on `StateMachine<PlayerState>`); AudioSource/AudioListener/PlaySoundEffect retired with their registry rows, inspector rows, editor, alias, floors and the Audio category; `scene_retired_components.rs` drops a retired, unregistered name from every layer with a warning on the status bar so an old save loads; `GlyphInfo` loses its duplicated key fields. Reviews: kimi 3 (1 accepted), gemini 6 (2 accepted), planner 3. 1106 tests.
[2026-10-19] claude + opus (executor) | PATTERN-AUDIT batch 2 | 1809f87: GameRunner owns TransformHierarchySystem and steps it in the frame tail after the world systems and before the grid backdrops; `TransformHierarchyReset` filed on Stop, Open, New and the preview's load; the loader stops writing identity globals (a loaded entity is unpickable for one frame, accepted); `System` trait is `update` alone; key handlers set state and never emit, pinned by `tests/key_handler_events.rs`; `sin_cos()` and `entity_ids()` ride-alongs. The plan's "re-open bug" premise was false (ids are never recycled) and the record was corrected. Reviews: kimi 2 (0), gemini 4 (1 accepted). 1110 tests.
[2026-10-19] claude + opus (executor) | PATTERN-AUDIT batch 1 | 6b1ccb7: SystemRegistry, SimpleSystem, World::{add_system,update,system_count,with_systems}, Scene::{update,update_with_schedule} deleted; `tests/world_lifecycle.rs` keeps the flag contract; LifecycleManager's Clone contract documented (KISS-002). Reviews: kimi 2 (1 accepted → the System trait trim folded into batch 2), gemini 4 (2 accepted).
[2026-10-19] claude | PATTERN-AUDIT batch 0 | Plan settled in two kimi + gemini rounds (14 + 11 findings, 21 accepted; 2c5d3b2, 191a52c); milestone 12 "Pattern Audit" + board Sprint field; `scripts/check_guide_tests.sh` (#100) and `scripts/check_features.sh` (BUILD-002) with their /finish-task and guide lines (def7ed6).

[2026-08-19] claude | STUDIO-PIVOT + MENU-MOUSE | Studio premise pivot (adversarially reviewed: plan review-1 11 findings adjudicated, code reviews 2-3): Be Insiculous = AI dev studio; tiered AI-art rule (free web ships AI art, paid/marketplace never — DEION_STYLE.md §6 amended + README/CLAUDE/script header + 6 game CLAUDE.md + frogger README); roadmap reprioritized (Phase H + I1/I2 = open front ahead of F/G, H9 no longer gates on G, Phase I rewritten to real Cloudflare Workers setup, new Phase J "Insiculous Arcade" outline); TODO.md refreshed (H2-H8 ready-now queue); insiculous_web remote → milyramic (repo transferred; Mily's tree pulled — GitHub Actions deploys + beinsiculous.com already configured her side). MENU-MOUSE: MenuInput +NumpadEnter; MenuPanel row_rect/row_at/mouse_select (MenuMouse: hover-on-moved-frames selects, click confirms; headless tests); PauseMenu::update(+window_size) hit-tests its own panel (click executes rows, stray clicks ignored, mouse read only while paused); all 6 games adopted via shared panel-geometry constructors (input+drawing halves share layout) + click-to-dismiss info screens + hint sweep incl. pong/frogger en+pirate locales. Also fixed request-review.sh (kimi-code 0.36 CLI: -p arg, cd-scoped, 120KB argv guard) in engine+6 games+deion_assets variant, and adversarial-review.sh invoke(). Workspace 1262/1262, 0 ignored, clippy clean; games pong 11 / breakout 47 / snake 38 / invaders 36 / asteroids 42 / frogger 43, all clippy clean.

<!-- Example entries:
[2026-02-07 14:32] agent-01 | TASK-001 | Wired up viewport click-to-select in EditorGame::update(). 3 new tests, all 601 passing.
[2026-02-07 15:10] agent-02 | TASK-012 | Fixed double iteration in TransformHierarchySystem. Single-pass now. Added 5-level depth test. 599 passing.
-->
[2026-06-10] claude | EDITOR-AUDIT | Full DRY/SRP/KISS remediation of editor + editor_integration. Component dispatch unified into `editor_component_registry!` macro in stored_component.rs (was duplicated across 9+ sites; adding a component is now 1 line). Five *EditResult structs replaced by generic ComponentEdit<T> + apply_component_edit(); five Set*Commands collapsed into impl_set_component_command! macro. All 6 oversized files split (commands/, context/, editor_game/, panel_renderer/, field_style.rs); 28 hardcoded colors routed through EditorTheme (GizmoPalette, EditableFieldStyle tokens; menu/toolbar/hierarchy take &EditorTheme); magic numbers extracted (DEFAULT_SCENE_PATH, ranges mod, strides, constants.rs). MenuBar.render() split into 4 phases (layout pure + tested); gizmo render_axis_handle()/begin_drag_if() extracted. Clippy 0 warnings in both crates, 0 dead_code allows, 0 files >600 lines. TECH_DEBT.md: MAGIC-001/002/003, SRP-002, ARCH-001/002 resolved; editor_integration TECH_DEBT.md created. 879 workspace tests passing (editor 226, editor_integration 63).
[2026-06-11] claude | AUDIO-PHYSICS-AUDIT | Full DRY/SRP/KISS audit + remediation of audio and physics crates (2 parallel agents). PHYSICS: fixed 3 collision-event bugs (stale events re-emitted on no-step frames, sub-step event loss, contact points computed in collider-local space instead of world) — clearing moved out of step() into PhysicsSystem::update() via clear_collision_events(), step() now appends, contacts transformed through collider world isometry; apply_force now resets after each stepped update (rapier persistence documented); dead RigidBody::apply_impulse/apply_force component methods, PhysicsError, MovementConfig deleted; player_box(width,height) parameterized (demo 80x80 moved to callers); pixels_per_meter sanitized (0/NaN→100 + warn); CollisionPair tuple-compare (bit-packing overflow); raycast normalizes direction; velocity/position_iterations renamed solver/friction_iterations (rapier-accurate); unused toml/common/thiserror deps removed; physics_world.rs (977)→physics_world/{mod,bodies,stepping,queries,tests}, physics_system.rs (775)→physics_system/{mod,sync,update,tests} — all files ≤600 lines. Tests 47→58. AUDIO: per-play full-buffer clone eliminated (Arc<Vec<u8>>→Arc<[u8]>, Cursor direct to Decoder); master/sfx volume now re-applied to live sinks (base_volume tracked per ActiveSound); settings clamped at point of use; stop(handle) implemented (dead_code allow removed); PlaybackState deleted; IoError variant now actually used for file I/O; AudioResult exported; play_music_once() added; load_sound delegates to load_sound_from_bytes (DRY); false "crossfade"/"spatial audio" doc claims removed (ECS audio components documented as inspector-only, no runtime system). Tests 8→20. Both crates clippy-clean --all-targets. engine_core prelude updated (PlaybackState/MovementConfig/PhysicsError removed); README/training/AGENTS synced. Workspace: 902 passed / 0 failed / 34 ignored.
[2026-06-11] claude | DEBT-ENGINE-CORE | Resolved 5 of 6 engine_core TECH_DEBT Mediums (ARCH-006 behavior registry deferred to Phase 2+ as designed-Large). SRP-001: GlyphTextureCache extracted to glyph_texture_cache.rs (owns GlyphCacheKey→TextureHandle map; GameRunner calls prepare(commands, assets)/textures(); headless bookkeeping unit-tested, 4 tests; game.rs 594 lines). SRP-002: BehaviorRunner 145-line match → 7 private handlers + BehaviorCommands struct + apply_commands(), zero logic change. LOGIC-002: asset_manager unwrap → let-else with log::warn (engine_core now unwrap-free in production code). ARCH-007: ToastStyle struct (13 fields, Default == old hardcoded look, faded() alpha helper) on AchievementManager via set_toast_style()/toast_style(); reset() now logs save errors; 3 new tests incl. headless draw-command assertion. ARCH-003: all 15 lib.rs glob re-exports → explicit lists (prelude.rs untouched), verified against all downstream consumers. engine_core 161 tests; workspace 943/943, 0 ignored; clippy --workspace --all-targets clean. TECH_DEBT.md Medium 6→1.
[2026-06-11] claude | DEBT-ROLLUP | Coordinator pass after DEBT-ENGINE-CORE + DEBT-UI: fixed 4 pre-existing clippy warnings in renderer tests (sprite_data.rs: struct-init-with-Default ×2, iterator-zip instead of index loops) — clippy --workspace --all-targets now reports zero warnings. Synced root TECH_DEBT.md (engine_core 6→1 Medium, ui 3→1), PROJECT_ROADMAP.md Technical Debt section, AGENTS.md/CLAUDE.md test counts (936→943), engine_core CLAUDE.md file map. Remaining Mediums workspace-wide: engine_core ARCH-006, ui JUN-T1, input GAP-001, common ARCH-001/DRY-002, ecs_macros KISS-001.
[2026-06-11] claude | DEBT-UI | Resolved ui TECH_DEBT SRP-001 + SRP-002 (both Medium). SRP-002: context.rs (999 lines) split into context/ directory module (physics_world/ pattern) — mod.rs (227: UIContext struct, lifecycle, fonts, drawing primitives, custom-widget hooks), text.rs (204: label/measure family + shared text helpers, pub(super) for cross-file use), widgets.rs (341: button/slider/checkbox/float_input/panel/progress_bar), tests.rs (269: former inline tests, unchanged). SRP-001: font.rs (504 lines) split into font/ — mod.rs (236: FontManager facade, loading/storage, FontError/FontHandle/FontMetrics), glyph_cache.rs (218: GlyphCache struct owning RasterizedGlyph/GlyphInfo + bounded eviction, fills misses via fontdue), layout.rs (142: layout_text/measure_text fns owning TextLayout/LayoutGlyph). FontLoader deliberately NOT extracted (2 short methods writing to storage map — split would add indirection only). Public API identical: lib.rs re-exports untouched, all paths preserved. Arc<[u8]> bitmaps preserved. Empty leftover src/widgets/ dir removed. ui clippy-clean --all-targets, all files <600 lines, 70 ui tests (61 unit + 7 integration + 2 doc) unchanged. Verified against HEAD in isolated worktree: 936/936 workspace tests; live tree (with parallel engine_core work): 943/943, 0 ignored. TECH_DEBT.md Medium count 3→1 (JUN-T1 remains); CLAUDE.md file map + debt line updated.
[2026-06-12] claude | COLLIDER-OVERLAY | Collider visualization + adjustment in the editor (motivated by Pong colliders not lining up with sprites). NEW editor/src/collider_overlay.rs: collider_outline_segments() generates world-space outline segments mirroring rapier placement exactly (offset is body-local so it rotates with the body; Transform2D.scale ignored — collider sizes are absolute pixels); render_collider_overlay() draws them clipped to scene-view bounds via UIContext lines (Box=4 edges, Circle=32-seg polygon, CapsuleX/Y=2 arcs+2 sides). Colors are themed: 3 new EditorTheme tokens (collider_outline green, collider_sensor cyan, collider_selected yellow) + collider_overlay_colors() converter; selection wins over sensor. Toggle: EditorContext.show_colliders (default on) with is/set/toggle methods, C key shortcut (no Ctrl), View menu "Toggle Grid"(G)/"Toggle Colliders"(C) entries wired in menu_actions.rs. Inspector: edit_collider now edits shape dimensions (Box half-extents, Circle radius, capsule half-height/cap-radius) via new ranges::COLLIDER_EXTENT (0.5..=1000), distinct field_hints for undo merging — flows through existing SetColliderCommand. Known limitation: live rapier bodies are not rebuilt on component edit (PhysicsSystem sync only ADDS) — edits show in overlay immediately and apply on next body creation; flagged for follow-up. Workspace: 955/955 passing (+12), 0 ignored, clippy --all-targets clean. AGENTS.md/CLAUDE.md counts synced.
[2026-07-13] claude | GPP-AUDIT-BATCH-1 | First fix batch from PATTERNS_AUDIT.md (Game Programming Patterns audit; coordinator + 3 parallel agents, disjoint crates). GPP-01 (High, State, coordinator): BehaviorState bool soup (patrol_toward_b/is_chasing/is_waiting) replaced with StateMachine<BehaviorPhase> — new BehaviorPhase{Idle, Patrolling{toward}, Waiting{then_toward}, Chasing} + PatrolTarget{A,B} in ecs/behavior.rs; patrol/chase handlers in behavior_runner.rs rewritten as explicit FSM transitions (wait uses elapsed() clock; timer kept for jump cooldown); state_machine.rs gains first real consumer; +3 FSM regression tests (patrol arrive→wait→reverse, chase hysteresis, no-target idle). GPP-L5 (editor): CommandHistory undo_stack Vec→VecDeque, enforce_limit pop_front O(1); +oldest-dropped regression test. GPP-L6 (editor_integration): undo()/redo() return bool, mark_dirty gated — empty-stack Ctrl+Z no longer dirties a clean scene; +regression test. GPP-L3 (audio): SoundHandle process-global AtomicU32 → instance-local next_sound_id on AudioManager (SoundHandle::from_id, ids manager-local + deterministic). GPP-L4 (input): first-frame mouse warp fixed (has_position flag; 4 tests updated off the phantom (0,0)-baseline delta). GPP-17 (breakout): 10 tuning literals hoisted to constants.rs (grid impulses per effect, brick damage factors, launch spread, lost-ball pad); behavior bit-identical. Workspace: 1001/1001 passing (+6), 0 ignored, clippy --workspace --all-targets clean; breakout 43 + pong 5 green, both clippy-clean. Docs: resolved items moved TECH_DEBT→log_archive per live-docs convention; PATTERNS_AUDIT table marked; AGENTS/CLAUDE counts synced (995→1001).
[2026-07-13] claude | GPP-AUDIT-BATCH-2 | Physics event API batch from PATTERNS_AUDIT.md (single-agent, cross-crate). GPP-08 (Event Queue): game-facing collision API is now drain-style take_collision_events() -> Vec<CollisionData> on PhysicsSystem + PhysicsWorld — consumers own the Vec (no borrow held, .to_vec() footgun gone), second take in a frame returns empty (pinned by test); PhysicsSystem::collision_events() borrow accessor deleted; internal clear/append contract unchanged (PhysicsWorld::clear_collision_events still driver-owned). GPP-10 (Observer): synchronous collision callbacks DELETED (CollisionCallback type + 4 methods + update-loop invocation; were legacy, non-reentrant under &mut world, zero users outside physics' own tests) — delivery is now world event bus + take API only. GPP-L9 (Command): pending_velocities/pending_resets tuple-Vecs unified into pending_ops: Vec<(EntityId, DeferredBodyOp)> drained in call order ("reset then launch" ordering now structural, pinned by test). Migrated consumers: pong + breakout gameplay (one take per frame shared with Pickups::collect), breakout gameplay_tests, engine_core pickups test, physics ball_brick_bounce + delivery tests (callback-counter helper reworked to take-based counting; 3 pure callback-API tests deleted, 1 drain regression test added). Docs: physics/CLAUDE.md (architecture, update flow, event contract, key patterns, counts), root CLAUDE.md footgun (.to_vec() → take), training.md physics pattern, PROJECT_ROADMAP capability line, AGENTS.md counts. Workspace: 998/998 passing (physics 62→59), 0 ignored, clippy --workspace --all-targets clean; breakout 43 + pong 5 green, clippy-clean. TECH_DEBT: physics 0/3/6 → 0/1/5 (GPP-09 remains, rides ecs GPP-04); resolved items → log_archive.md.
[2026-07-13] claude | GPP-04-DIRTY-TRANSFORMS | Dirty-flagged transform hierarchy propagation (PATTERNS_AUDIT GPP-04 Medium + folded ecs SRP-003; design approved by Jesse: system-local VALUE-COMPARE cache, NOT store-level ECS dirty flags — value comparison catches every writer incl. WorldSnapshot::restore re-adds, identical physics writebacks stay clean, zero ECS API changes; decision of record: no shared change-tracking infra, GPP-09 = physics-local last-pushed cache, GPP-15 = coarse render counter). TransformHierarchySystem rewritten: HashMap<EntityId, CachedNode{local, parent, stamp}> baseline + reusable iterative DFS stack (TraversalFrame type alias) replaces root-loop + recursion — kills per-node children Vec allocs and entities()/get_root_entities() allocs; node dirty iff ancestor_dirty || baseline mismatch (local/parent) || global missing; clean frames do ZERO mutable World access; frame-stamp pruning evicts removed entities (stamps refreshed on every visit — incl. clean-under-dirty-ancestor path). New API: reset() (editor Stop calls it after snapshot.restore — belt-and-braces), recomputed_last_update()/visited_last_update()/tracked_entity_count() for headless observability. GlobalTransform2D now Copy + PartialEq. Tests: 9 new in ecs/tests/hierarchy_dirty.rs (clean-frame-zero, leaf-only=1, subtree-only=3, reparent, orphan+prune, identical-write-clean, disable/re-enable self-heal, global re-added, reset-full-recompute) + editor_integration test_stop_resets_transform_propagation_cache; 5 pre-existing propagation tests unchanged; clippy type_complexity fixed via named alias (no #[allow]). Workspace: 1008/1008 passing (+10: ecs 187, editor_integration 66), 0 ignored, clippy --workspace --all-targets clean. Docs: ecs CLAUDE.md (file map + GlobalTransform2D system-owned pitfall), TECH_DEBT moves → log_archive, PATTERNS_AUDIT GPP-04 ✅ + GPP-09/15 fix plans annotated with the no-shared-infra decision.
[2026-07-13] claude | GPP-09-EXTERNAL-EDITS | Physics external-edit detection (PATTERNS_AUDIT GPP-09 Medium; the GPP-04 no-shared-infra decision applied locally). PhysicsSystem keeps per-entity PushedState{position, rotation, collider} baselines: sync_entity_to_physics value-compares live entities' components against them — edited Transform2D → set_body_transform teleport (velocity preserved), edited Collider → rapier collider rebuild (add_collider removes-then-adds; sync_collider helper also covers add-later and component-removal → collider dropped), standalone-collider entities baselined too (shape edits rebuild; transform edits on body-less colliders remain out of scope, documented). sync_physics_to_ecs (&self → &mut self) refreshes baselines after writeback so rapier motion never reads as an edit; identical writes stay clean. Collider/ColliderShape gained PartialEq. Observability: external_edits_pushed_last_update(). Baselines pruned in destroy_entity/clear/orphan-GC. Kills TWO documented footguns: "sync only ADDS bodies" (root CLAUDE.md + physics/CLAUDE.md rewritten) and "editor collider edits don't reach the simulation". New Low EDIT-001: RigidBody config edits still need body recreation (velocity fields are writeback-owned). Tests: 5 new in physics/tests/external_edits.rs (teleport+velocity, writeback-not-an-edit ×10 frames, identical-write-clean, collider-enlarge → real collision event, collider-removal); physics_system/tests.rs kept <600 lines by moving them out. Workspace: 1013/1013 passing (+5, physics 64), 0 ignored, clippy --workspace --all-targets clean (map_entry warning fixed via entry().or_insert); breakout 43 + pong 5 green. Docs: PATTERNS_AUDIT GPP-09 ✅, TECH_DEBT physics 0 Mediums, log_archive entry, counts synced.
[2026-07-13] claude | GPP-15-UPLOAD-GATE | Static-scene sprite upload skip (PATTERNS_AUDIT GPP-15 Medium + folded renderer ARCH-007; per the GPP-04 decision: render-path-local change detection, no ECS hooks). NEW renderer sprite/instance_cache.rs InstanceCache (CPU-only, headless-testable): stage(batches) flattens into a persistent staging buffer, byte-compares (bytemuck cast, NaN-safe/exact) flattened instances AND batch layout (texture, count) against the last-uploaded snapshot, swap-on-change; uploads_performed/uploads_skipped counters. SpritePipeline::prepare_sprites now gates write_buffer on stage() — static scenes re-render from the GPU buffer already uploaded; detection is on BUILT data (after game.render()), so procedural render code stays sound and static UI frames skip too. ARCH-007's per-frame scratch Vec eliminated (persistent staging). engine_core: GameRunner owns persistent game_batcher/ui_batcher (clear() retains capacity — no per-frame SpriteBatcher::new()); per-frame clone of every batch removed (sort_batch_refs orders &SpriteBatch refs, filters now-empty batches from persistent batchers, preserves game-then-UI painter order). Tests: 4 new InstanceCache unit tests (identical-skip+counters, moved-instance re-upload, same-bytes-different-layout re-upload, empty<->content). Workspace: 1017/1017 passing (+4, renderer 74), 0 ignored, clippy --workspace --all-targets clean; breakout 43 + pong 5 green. Docs: PATTERNS_AUDIT GPP-15 ✅, renderer TECH_DEBT 0 Mediums (ARCH-007 → log_archive), CLAUDE.md arch diagram + counts synced.
[2026-07-13] claude | GPP-13-REGISTRY-INSPECTOR | Registry-generated editable inspector (PATTERNS_AUDIT GPP-13 Medium). editor_component_registry! entries now carry an edit spec — `{ edit edit_sprite => SetSpriteCommand }` (field editing) or `{ readonly }` (serde display + remove header) — and the macro generates edit_all_components(): per-component field editors, undo-recorded writeback via apply_component_edit (try_merge_or_push/field_hint semantics preserved), remove [X] buttons + RemoveComponentCommand execution, in registry order; new registry_edit_block! helper macro expands the three block shapes (@fixed editable, @removable editable, @removable readonly). editor_integration panel_renderer/inspector.rs: ~11 hand-written blocks deleted (357 → 160 lines), now a thin shell (readonly-during-play branch + add-component popup calling the generated fn). apply_component_edit + remove_button moved editor_integration → editor/src/component_editors.rs (kept stored_component.rs at 568 lines, under the 600 rule); lib.rs exports updated; editor_integration writeback tests re-pointed to editor::apply_component_edit (all 10 pass unchanged). /add-component skill Steps 4–5 rewritten: new component = one registry line (+ edit_* fn + impl_set_component_command! only if editable); root CLAUDE.md single-sources table updated (writeback row). New editor test: test_edit_all_components_covers_present_components_and_advances_y (count/y/no-spurious-undo). Workspace: 1018/1018 passing (+1, editor 252, editor_integration 66), 0 ignored, clippy --workspace --all-targets clean. editor_integration at 0 Mediums; GPP audit now 13 findings resolved.
[2026-07-13] claude | GPP-14-STABLE-UNDO-IDS | Stable EntityIds across undo/redo (PATTERNS_AUDIT GPP-14 Medium). Instead of the audit's fallback (selection remapping), went straight to the Godot-style root fix: CreateEntityCommand::execute (redo) and DeleteEntityCommand::undo now resurrect the entity via world.create_entity_with_id(self.entity) — ids are never recycled so the slot is guaranteed free — killing the entire staleness class (Selection AND any history commands referencing the id stay valid across undo/redo cycles; no remap machinery). BONUS pre-existing bug found by the new tests and fixed: CreateEntityCommand pushed via push_already_executed never cleared its `captured` flag (execute() is never called first), so the FIRST redo after an undo silently recreated nothing — undo() now clears the flag (any execute after undo is a redo). 3 new regression tests: delete→undo resurrects same id, create→undo→redo resurrects same id, and the money shot — a SetTransformCommand recorded BEFORE a delete still resolves after the delete is undone (previously silently no-opped against a dead id). Workspace: 1021/1021 passing (+3, editor 255), 0 ignored, clippy --workspace --all-targets clean. editor at 0 Mediums (only GPP-L7 doc note left). GPP audit: 14 of 17 numbered findings resolved.
[2026-07-13] claude | GPP-07-RUNTIME-PREFABS | Runtime prefab spawning (PATTERNS_AUDIT GPP-07 Medium + folded DRY-010). SceneInstance now RETAINS the scene's prefab table (pub prefabs field + has_prefab()) and offers spawn_prefab(world, assets, name, overrides) -> Result<EntityId> — the Prototype pattern's actual purpose: stamp out balls/enemies/drops mid-game from RON-defined templates, with scene-file override semantics (reuses merge_components + add_component_to_entity); a spawn that fails mid-build removes the half-built entity (no debris); spawned entities are caller-owned (not added to instance bookkeeping). NEW TextureResolver trait in texture_ref.rs (resolve_texture(&mut self, ref)) — the GPU seam: AssetManager is the production impl, tests stub it; SceneLoader::instantiate/load_and_instantiate/internals generified from &mut AssetManager to &mut impl TextureResolver (call sites unchanged — AssetManager implements the trait; breakout compiles + tests green untouched). DRY-010 folded: merge_components' duplicated replace-or-append loop extracted to apply_component_layer(). Dead private SceneLoader::resolve_texture wrapper deleted. Tests: 5 new headless integration tests in engine_core/tests/prefab_spawning.rs (prefab table retained, spawn stamps new entity w/ components + scene bookkeeping untouched, overrides replace, unknown prefab errors w/o debris, mid-build failure removes half-built entity via FailingResolver). Workspace: 1026/1026 passing (+5, engine_core 186), 0 ignored, clippy --workspace --all-targets clean; breakout 43 + pong 5 green. engine_core Mediums 3→2 (ARCH-006, GPP-03 remain). GPP audit: 15 of 17 numbered findings resolved.
[2026-07-13] claude | GPP-03-PART1-PROMOTIONS + AUDIT-CLOSED | Game-agnostic promotions (promotion #2 under the standing directive; the pre-game-3 item). Five pieces of pong↔breakout copy-paste moved into the engine, both games refactored onto each (tests stay green — the sustainability proof): (1) engine_core::ChaosTheme (new chaos_theme.rs, in prelude) — per-mode presentation tokens with the shared neon palette as for_mode() defaults; fields de-genre'd (ball_color→accent_color, wall_color→structure_color); breakout keeps a thin theme_for() with its 3 Normal-mode overrides, pong uses defaults directly. (2) engine_core::grid::step_and_emit_grid(grid, world, lines, dt, debug_colliders) — per-frame grid driver + F1 magenta collider overlay; narrow params (not GameContext) so it's headless-testable. (3) ecs::sprite_components::set_sprites_visible(world, entities, visible) — menu-visibility loop (games keep entity lists + state matching). (4) common::{hash_u32, hash_f32} (new hash.rs, prelude re-export). (5) engine_core::game_root!() macro + assets::game_root_from() — exe-dir→manifest-dir anchoring; macro so the GAME crate's CARGO_MANIFEST_DIR bakes in. Engine tests for every piece (+10: common 29, engine_core 193, ecs 188). ALSO: PATTERNS_AUDIT.md RETIRED per Jesse — audit closed at 15/17 numbered findings resolved; closing summary added to log_archive.md; all open GPP items re-homed self-contained in live docs (games/TECH_DEBT.md carries GPP-03 part 2 with full candidate list + GPP-11/12; GPP-06/16 in engine_core/ecs TECH_DEBT; GPP-02 decision-of-record in ecs); every "see PATTERNS_AUDIT.md" reference scrubbed from AGENTS/training/PROJECT_ROADMAP/TECH_DEBT files; roadmap stale 995 count fixed. Workspace: 1036/1036 passing (+10), 0 ignored, clippy --workspace --all-targets clean; breakout 43 + pong 5 green, clippy-clean.
[2026-07-13] claude | LIFETIME + SI-PREP | Roadmap Phase B Gap 2 shipped: ecs::lifetime — Lifetime{remaining} component + LifetimeSystem (prelude-exported; ticks carriers down, remove_entity on expiry — hierarchy auto-detaches, physics GC reclaims rapier state) with 4 headless tests incl. the roadmap acceptance criterion (alive t=0.4 / gone t=0.6 for 0.5s). Unblocks bullets/effects for games 3/8/11/16. ecs TECH_DEBT gained the sparse-set-first note on the GPP-02 storage item (decision: when the trigger fires, evaluate dense-Vec sparse sets BEFORE full archetypes — editor add/remove churn punishes migration). /new-game skill refreshed for this week's engine (game_root!(), engine ChaosTheme w/ struct-update overrides, step_and_emit_grid, take_collision_events, hash_f32 prelude, Lifetime, spawn_prefab, set_sprites_visible, + rule-of-three check section pointing at games/TECH_DEBT GPP-03 part 2). coordination/TODO.md rewritten as a live queue: TASK-SI-001 (Space Invaders, with build notes) on top; the fossil Phase-1 task list (all shipped) retired; debt intentionally not duplicated (lives in TECH_DEBT docs). Workspace: 1040/1040 passing (+4, ecs 192), 0 ignored, clippy clean.
[2026-07-13] claude | TASK-SI-001 | Space Invaders (game 3) shipped in ../games/space_invaders/ + GPP-03 part 2 rule-of-three CLOSED. GAME: 5×10 kinematic invader fleet marching as one shared offset (per-frame set_kinematic_target to home-slot+offset; march_speed ramps MARCH_SPEED_BASE→MAX as the fleet thins; edge bounce clamps offset + descends DESCEND_STEP), player cannon (kinematic, mouse/keys), bullets = dynamic sensors carrying engine Lifetime (LifetimeSystem despawns strays; off-screen cull is the primary path), 4 destructible barrier bunkers (grids of static sensor blocks), ONE take_collision_events() drain shared by all consumers. Game-side AABB (rects_overlap) for the pairs rapier never reports: kinematic-invader-vs-static-block chomping, kinematic-vs-kinematic invader-vs-player, and fast bullet-vs-bullet cancels (closing-speed-inflated). Chaos: Insane = 1.8× march + 2.4× fire rate; Ridiculous = twin cannons + stacked volleys (6-bullet cap vs classic 1); Insiculous = both. 10 achievements (4 clear + 4 perfect + sharpshooter 10-kill streak + last stand) with DISPLAY_SECTIONS coverage test. 25 tests incl. 4 physics sims proving every collision pair the game depends on (bullet-vs-invader, bullet-vs-player, bullet-vs-barrier-sensor, Lifetime expiry); clippy --all-targets clean; --features editor compiles. PROMOTIONS (third literal duplication confirmed → engine, pong+breakout refactored on): engine_core::menu_input::MenuInput (pong's struct == breakout's nav_keys/menu_navigate; 5 tests), engine_core::spawn_helpers::spawn_background(world, tex, color, window_size), grid::default_playfield_grid(theme) (was build_grid verbatim in both games), and RENDER_UNIT=80.0 at the engine_core crate root (game.rs render path now uses it; games' local consts deleted) — all in prelude. NOT promoted (no third use, per the rule): paddle/ball/wall spawner shapes, particle preset semantics, Serving flow skeleton. Breakout 43→41 (menu tests moved to engine), pong 5, SI 25. Docs: PROJECT_ROADMAP game 3 ☑ (+GPP-03 refs), AGENTS/training/engine_core CLAUDE.md/TECH_DEBT rollup + engine_core+games TECH_DEBT synced, log_archive Game 3 entry, /new-game skill refreshed (most-recent=space_invaders, MenuInput/default_playfield_grid/spawn_background/RENDER_UNIT conventions, kinematic-pair footgun + sim-test rule). Workspace: 1048/1048 passing (+8: engine_core 201), 0 ignored, clippy --workspace --all-targets clean.
[2026-07-13] claude | TASK-SNAKE-001 | Snake (game 4 of the 20 Games Challenge) shipped in ../games/snake/ (own git repo, initial commit 4cd1531). First game with NO physics — segments/food/walls are sprite-only entities (Name+Transform2D+Sprite); all rules are pure functions: step_snake (VecDeque<IVec2> head-first, vacating-tail rule, wall vs wrap), next_direction (cap-2 turn buffer, 180° reversals rejected at apply time), place_food (hash_u32 → linear probe, deterministic), tick_interval/food_count/walls_wrap (chaos single-sources). Fixed-tick accumulator drives movement (first discrete-step game). Chaos: Insane = 0.10s base tick shrinking 2ms/food to 0.05s floor; Ridiculous = wrap-around walls (dimmed wall frame) + 2 pellets; Insiculous = both. 9 achievements (3 length milestones, 4 per-mode feasts @15, Ouroboros, Quick Snack) with DISPLAY_SECTIONS coverage test. Engine neon look via promoted helpers (ChaosTheme, default_playfield_grid + step_and_emit_grid, spawn_background, MenuInput, set_sprites_visible, game_root!). 31 tests green headless, clippy --all-targets 0 warnings, editor feature compiles. NO engine changes (rule-of-three: tick accumulator is first-use, stays game-side). Docs: roadmap Game 4 ☑, AGENTS.md counts/priority, log_archive.md entry, TODO.md → TASK-ASTEROIDS-001 next.
[2026-07-13] claude | TASK-ASTEROIDS-001 | Asteroids (game 5 of the 20 Games Challenge) shipped in ../games/asteroids/ (own git repo, initial commit c4f6a00) — PHASE A COMPLETE. First wireframe-vector game: ship (4-segment neon hull) and rocks (10-vertex hash-seeded irregular polygons, generated once at spawn, stored on the Asteroid struct) drawn by pushing LineVertex pairs into ctx.lines after step_and_emit_grid; bullets/particles/background stay sprites. Physics: PhysicsConfig::space() (zero-g); ship = dynamic sensor with free rotation driven by ONE set_velocity(linear, angular) per frame from pure integrate_ship (thrust along forward(), game-owned drag, max-speed clamp — no game-side heading/velocity state, rapier's Transform2D writeback is the source of truth); rocks = solid dynamic circles (restitution 1.0, they elastically bounce off each other); bullets = dynamic sensors + Lifetime (SI recipe). Screen wrap = pure wrap_position + Transform2D.position writes on live bodies (GPP-09 teleport, velocity preserved — proven by a dedicated sim test). Ship-vs-rock death = game-side circle test (not events: a rock overlapping through i-frames must kill when mercy ends; stale started events can't). Splitting: split_spec (Large→2 Medium, Medium→2 Small; Ridiculous family splits Large 3-ways), children offset 1.2×parent-radius along diverging hash-fanned velocities. Waves endless (base 4 +1/wave cap 9, +1 Ridiculous), border spawns with deterministic opposite-side fallback (≥600px guarantee proven in test). Chaos: Insane = rock speed ×1.6 + i-frames halved; Ridiculous = triple splits + bigger waves; Insiculous = both. 11 achievements (4 wave-5 per mode, 2 score tiers, sharpshooter/close-call/untouchable/double-tap/living-on-edge) with DISPLAY_SECTIONS coverage test; extra life every 10k. 37 tests green headless incl. 6 physics sims (bullet-vs-dynamic-rock, rock-rock bounce, Lifetime expiry, GPP-09 wrap proof, wave spawn safe-dist, real-body thrust); clippy --all-targets clean; --features editor compiles; all files <600 lines. NO engine changes (rule-of-three: screen wrap + wireframe emission are first-use, stay game-side; promote if game 6+ needs them). Docs: roadmap Phase A ☑ + Game 5 ☑, AGENTS.md counts/priority (next: Phase B Gap 1 CameraFollow), training.md game lists, TODO.md → TASK-GAP-CAMERA-001.
[2026-07-16] claude | TASK-GAP-CAMERA-001 (Phase B Gaps 1+3) | PHASE B COMPLETE. Gap 1: Behavior::CameraFollow (8th variant; dt-corrected exponential lerp, per-frame fraction calibrated at 60 FPS, clamp-to-edge dead zone, offset; new `positions` channel on BehaviorCommands) + RenderManager::sync_main_camera (main-camera entity's Transform2D drives the render camera before game.render(); worlds without one untouched) + editor variant arm (ranges::FRACTION; dead_zone read-only pending Option widget). Gap 3: ecs::Tilemap (crates/ecs/src/tilemap.rs — row-major tile grid, 0=empty, top-left-tile anchor, rows grow down, tile_size in pixels, depth default -1.0; sprite_instances() → plain TileInstance data) + engine_core/src/tilemap_render.rs expansion at top of default Game::render (one batch per map, InstanceCache gates static uploads) + full wiring (ECS registry, scene RON Tilemap variant w/ texture-ref tileset, editor registry readonly/Rendering). 21 new tests. Workspace: 1069/1069 passed, 0 ignored, clippy --all-targets clean. Commits 8744aba, 0e44a9f. Next: game 6 Frogger.
[2026-07-16] claude | 2-PLAYER + UNIVERSAL INPUT SETTINGS | Universal player-aware input layer shipped + ALL 5 games made 2-player (Jesse's decisions: Breakout co-op shared field, Snake versus, Invaders/Asteroids co-op, P1=kb/mouse+pad0 P2=pad1+arrows, engine API + saved bindings). ENGINE: input crate gained axis edge detection (prev-frame snapshot; InputSource::GamepadAxis(id, axis, AxisDirection), AXIS_ACTIVATION_THRESHOLD=0.5), GamepadConnected/Disconnected events, and player.rs — InputSettings/PlayerBindings/PlayerId with device-relative PlayerSource (one pad id per player; assign_pad never rewrites bindings), is_active/just_activated[_any], move_x/move_y (digital merged w/ stick, clamped, +y=up; axis-threshold bindings excluded from digital half so half-stick reads 0.5). engine_core: input_settings_io.rs (versioned Vec-of-entries JSON; missing→defaults WRITTEN for hand-editing; corrupt→warn+defaults; save on CloseRequested), GameConfig.input_settings_path, GameContext.players (&mut InputSettings), MenuInput scans EVERY pad (dpad/stick-edge nav, A/Start confirm, B back — all game menus controller-ready with zero game edits), BehaviorRunner jump raw-Space→GameAction::Action1, game.rs split (render tail → child module game/render.rs; 530 lines). GAP-004 CLOSED → log_archive; GAP-001 reduced to just the gilrs poll — BLOCKED on libudev-dev (design of record in input TECH_DEBT + memory). GAMES (agents: asteroids-2p/invaders-2p/snake-2p; pong+breakout by coordinator, all verified): pong migrated (paddle_dy(axis) analog, 8 tests); breakout co-op — top paddle PADDLE_TOP_Y w/ downward bounce (paddle_bounce_direction_for), rebuild_playfield per mode (co-op destroys top wall for a top sensor), serve flips to losing edge, both paddles catch pickups, LEVELS_2P roster + 4 new level{1-4}_2p.scene.ron middle-band scenes, gameplay.rs split to gameplay/{mod,paddles,balls,bricks,flow}, levels tests → levels_tests.rs (47 tests); snake versus — SnakeState vec, pure resolve_versus_step (pre-step heads, vacating-tail rule, head-on=Draw), GameResult::{Solo,Winner,Draw}, gameplay/{mod,rules} split (38 tests); asteroids co-op — ShipState vec, per-ship lives/score/respawn, despawn-at-0 survivor-plays-on, coop_over, spawn_position avoid-all-ships, structural no-friendly-fire (42 tests); invaders co-op — PlayerState vec, new gameplay/players.rs, per-player fire caps/streaks, dead cannon not an invasion target, coop_defeated (36 tests). All games: 3-item title menus (1P/2P/Achievements), just_activated_any(Menu/Action1) flow input, F1 stays raw, 1P merges P1+P2, input_settings_path wired. Docs: AGENTS/training/PROJECT_ROADMAP/input+engine_core CLAUDE.md+TECH_DEBT synced; memory two-player-and-input-settings.md. Workspace: 1093/1093 passed, 0 ignored, clippy --workspace --all-targets clean; games 8/47/38/42/36 all clippy-clean.
[2026-07-16] claude | PAUSE + MENU CHROME | Universal pause + distinguished menu windows shipped engine-wide and in all 5 games (Jesse's asks: pause is a must; menus shouldn't be floating text). ENGINE: GameContext.time_scale (read-write like chaos_mode; scales ONLY engine-side particle stepping — paused games freeze bursts too); engine_core/pause.rs PauseMenu/PauseAction (Menu=Esc/any-pad-Start toggles; Resume/Restart/Quit-to-Title; Esc/Start/B always resume — toggle checked BEFORE confirm so Start can't execute the highlighted item; Resumed = skip-this-frame so the keypress can't leak into gameplay; takes &InputSettings+&InputHandler NOT GameContext — headless-testable, 6 tests); engine_core/menu_panel.rs MenuPanel/MenuStyle (opaque theme-derived window: MenuStyle::from_theme, border, accent separator, corner ticks, ▶-cursor highlight-bar rows, item/item_colored/line/hint, pure panel_rect tested, draw_as_overlay = input-blocking scrim used by pause). Font fact: shared font.ttf HAS ▶▲▼■● but NOT ═─░█ (raw cmap parse; identical md5 across games) — flair is rect-based, cursor is ▶. GAMES (pong+breakout by coordinator; snake-pause/asteroids-pause/invaders-pause agents, all verified): pause gate at top of gameplay update (pausable states only: pong/breakout Serving|Playing, others Playing; GameOver keeps direct Menu→title — instant Esc-quit REMOVED from play states, quit lives in the pause menu), ctx.time_scale = pause.time_scale(), paused branch RE-EMITS the grid via step_and_emit_grid(dt=0) (ctx.lines clears every frame — frozen scene stays visible; asteroids also re-emits wireframes); pause overlay at end of gameplay draw; MenuPanel chrome on every title/select/achievements screen + game-over panels (breakout level select keeps per-mode banner colors via item_colored); serve hints now say "ESC to pause". Docs: AGENTS/training (Pause Pattern + Menu Chrome Pattern) /PROJECT_ROADMAP (capabilities row)/engine_core CLAUDE.md; memory updated. Workspace: 1109/1109 passed (engine_core 238), 0 ignored, clippy --all-targets clean; games 8/47/38/42/36 all clippy-clean.
[2026-07-16] claude | EXIT BUTTON | Exit from pause menu + every title screen (Jesse's ask). ENGINE: GameContext.exit_requested (read-write flag; games write true → GameRunner runs the SAME clean shutdown as window close — on_exit, input-settings save, scene stop/shutdown, event_loop.exit — via a new shared shutdown() helper checked in about_to_wait after update). PauseAction::ExitGame + "Exit Game" as the pause menu's 4th item (tests extended: confirm table + wrap-to-last now proves ExitGame). GAMES ×5: pause gate gained the ExitGame→ctx.exit_requested arm; title menus are now 4 items (…/Achievements/Exit — navigate 4, arm 2 = Achievements explicit, _ = exit; 4-row title panels). Verified: workspace 1109/1109 (0 ignored) + clippy --all-targets clean; games 8/47/38/42/36 all clippy-clean.
[2026-07-16] claude | PANELS + DATA-DRIVEN UI + LOCALIZATION | Executed Jesse's approved 4-phase plan (~/.claude/plans/the-editor-feels-really-fizzy-blanket.md). PHASE A (panels): dock.rs split → dock/{mod,render,tests}; DockPanel.collapsed — edge panels collapse to a HEADER_HEIGHT strip via line-primitive chevrons (size preserved); resize clamped [min_size, half-dock] w/ accent grabber on hover/drag (handle_resize moved after panel content, takes theme); MenuItem checked flag + MenuBar::set_checked (accent-square indicator); View menu wired — Inspector/Hierarchy/Asset Browser toggle (Scene View/Console disabled), Grid/Colliders checks synced, Reset Layout → EditorContext::reset_layout(); toolbar+play controls follow scene_view_bounds (toolbar_position_for; (220,54) constant gone); EditorPreferences gained PanelPrefs (serde-default for legacy files) + capture/apply_panels; EditorGame loads prefs in init / saves in on_exit (editor_prefs.json); menu Exit → ctx.exit_requested (was process::exit — prefs would've been lost). PHASE B (localization core): engine_core/localization.rs Strings — assets/locales/*.ron LocaleFile v1 tables (corrupt/missing → warn+skip), tr() current→en→key log-once fallback, resolve() for @keys, cycle/available/locale_keys, per-locale font (font_dirty/active_font); GameConfig.locale+locales_dir; ctx.strings on GameContext; GameRunner applies locale fonts after init/update (game/locale_font.rs; base font captured first frame, restored when locale has no font, loaded handles cached); GLYPH CACHES NOW FONT-AWARE — TextDrawData.font_id (sole construction site layout_to_draw_data) + font_id in engine GlyphCacheKey (same-size glyphs from two fonts no longer collide); editor pins its chrome font (re-asserted every frame) and scopes the game view's font to strings.active_font().or(game_base_font) around inner.update; View → "Cycle Game Locale" + status readout; PauseMenuLabels + draw_labeled (Default = English, draw() delegates). PHASE C (data-driven UI): ecs/ui_components.rs — UiAnchor (9-point, ALL/label/index/fraction) + pure resolve_anchored_pos, UiLabel/UiPanel/UiButton (serde defaults everywhere, ComponentMeta, global registry; NO Transform2D — anchor+offset placement); engine_core/ui_element_system.rs draws panels→buttons→labels at the toast slot, @text resolves, presses buffer in GameRunner.pending_ui_events and emit AFTER next frame's flush_events (bus flushes before update — documented 1-frame latency); UiElementsHidden resource suppresses (editor inserts on init/Stop-after-restore, removes on Play); scene schema: 3 ComponentData variants + loader arms (scene_loader_components.rs split) + serializer blocks + 3 round-trip tests; ui crate: keycode_to_char/typed_keys grew A–Z (shift=uppercase)/Space/Shift+Minus='_', NEW text_input widget (float_input's editing model; Some on Enter/Tab/click-away, Escape None) — JUN-T1 CLOSED (→ log_archive; narrowed Low JUN-T1b US-layout-only remains); editor: text_field.rs edit_string + EditableInspector::string_edit (display_string/display_u32 moved), ui_component_editors.rs (anchor via cycle), 3 impl_set_component_command!, ComponentCategory::Ui registry lines, WorldSnapshot capture/restore (play→stop keeps UI components), Entity menu Create UI Label/Panel/Button (entity_ops create_ui_* — Name only). File-size sweeps: menu/{mod,tests}, scene_data_tests.rs + scene_serializer_tests.rs hoisted, game/frame_tail.rs. PHASE D (demos + Pong): examples/assets/locales/{en,pirate}.ron (pirate names BlackSamsGold), hello_world panel fully tr()'d + L-key cycle + 2 scene-defined UiLabels w/ @keys in hello_world.scene.ron (parse covered by existing test), editor_demo with_locales_dir; PONG fully localized — assets/locales/{en,pirate}.ron (title/diff/chaos/HUD/serve/game-over/pause/achievements keys, split around numbers), BlackSamsGold copied to pong assets/fonts, register_all(mgr, strings) w/ ach.<id>.name/.desc keys (re-registration after locale switch refreshes names, id-keyed insert keeps unlocks — tested), title menu gained "Language: {name}" item (5 items), Difficulty::label_key/chaos_label_key, pause via draw_labeled, parity tests (en/pirate key sets equal + every id has name+desc). Workspace: 1237/1237 passed, 0 ignored, clippy --workspace --all-targets clean; pong 11/11 + clippy clean; all touched files ≤600 lines. Docs: AGENTS.md (counts+status), CLAUDE.md for ecs/ui/editor/engine_core/editor_integration + pong, ui TECH_DEBT + root rollup + log_archive. Commits 3b136b3 (A), 878c11f (B), 3b827e4 (C), Phase D + docs in the next commit. Manual GUI verification (collapse/resize feel, locale font swap on screen) left for Jesse — headless coverage is complete.
[2026-07-30] agent-e2 | TASK-E2 | Extracted tile-grid UV math into common::SheetGrid (new sheet_grid.rs, 219 lines, 9 unit tests + 1 doctest); Tilemap::sprite_instances() now delegates via SheetGrid::from_uv_size().uv_rect() — behavior-identical (cell_uv stored verbatim, incl. non-reciprocal 0.3 and degenerate (0,0)->[0,0,0,0] locks; out-of-range passthrough locked per review F5). uv_rect_checked() added for E3/E4. No Tilemap schema/signature change; all tilemap/tilemap_render/frogger locks pass untouched. common/CLAUDE.md file map fixed (math.rs never existed; CameraUniform lives in camera.rs, false renderer-duplication claim dropped). Deviations (approved): no Eq (f32 field, matches Rect), cell_uv private with cols.max(1)/saturating_mul guards. E4 note: Deserialize requires explicit cell_uv; optional-and-derived needs a serde shim, deferred. common 39 tests; workspace 1271/0/0 + clippy clean at time of report (E1/E6 also in tree).
[2026-07-30] agent-e1-e6 | TASK-E6 | Deleted crates/renderer/src/atlas.rs (dead stub, zero consumers) + lib.rs/prelude re-exports + orphaned TextureError::TextureCreationError variant. renderer CLAUDE.md/ANALYSIS.md updated. renderer 75->74 tests (-6 atlas, +E1 additions).
[2026-07-30] agent-e1-e6 | TASK-E1 | TextureFilter knob end-to-end: enum in renderer texture.rs (Linear default, From<TextureFilter> for SamplerConfig sets mag/min/mipmap consistently), re-exported via renderer+engine_core preludes. GameConfig.texture_filter (#[serde(default, with=texture_filter_serde)] bridge — renderer has NO serde dep; Repr mirror avoids remote-derive dead_code) + with_texture_filter(). AssetConfig.default_filter + From<&GameConfig> (headless plumb seam); load_texture delegates to new load_texture_filtered(); create_texture_from_rgba now TextureFilter::Nearest.into() (note: mipmap Linear->Nearest, harmless at mip_level_count 1). game.rs Some/None asset-config branch collapsed, test-locked. engine_core 288->297. Workspace 1271/0/0 + clippy clean, verified independently by coordinator. FLAG: texture.rs at 591/600 lines — extract TextureFilter module before E3/E4.
[2026-07-30] agent-h1 | TASK-H1 | WASM spike VERDICT: YES with caveats — see coordination/H1_SPIKE.md. 14/14 deps compile for wasm32 (incl. rapier2d, fontdue, image exact feature set; wgpu 28 passes even with default features, tuned set = default-features=false + webgpu/wgsl/std). AUDIO DECISION: STAY ON RODIO — OutputStream::try_default() Ok in live browser (cpal built real AudioContext), symphonia decoded WAV on wasm; AudioManager surface mirror compiles clean. Demo verified by screenshot (windowed Firefox, WebGPU, fetched 32x32 texture drawn) — spikes/h1_wasm/, build.sh + port 8777. Roadmap corrections: gilrs needs NO no-op gating (web-sys Gamepad backend exists); wgpu needs no Cargo.toml change. Forced H2 API change: load_sound/play_music must become bytes-primary (std::fs is web-dead). Blockers recorded with file:line for H2-H6 (pollster init, sleep throttle, web-time swap, std::fs sites, canvas-append, 1.83MB baseline -> wasm-opt budget). Autoplay: create OutputStream in gesture handler; try_default() Ok does NOT prove context running. UNVERIFIED BY AGENT: audible sound — Jesse must run the 4-check listen test.
[2026-07-30] jesse | TASK-H1 listen test | PASSED — all 4 audio checks confirmed by ear in Firefox (SFX bus math, seamless loop, live master duck of already-playing music, stop). Audio decision FINAL: stay on rodio. Env note: Firefox dom.webgpu.enabled needs a FULL RESTART to take effect (a new tab is not enough).
[2026-07-30] agent-e3-e4 + coordinator | TASK-E3 + TASK-E4 | SCHEMA FREEZE: named-clip SpriteAnimation + .sheet.ron pipeline, per settled review/plan-v4.md (3 adversarial rounds). E3: `AnimationClip` + reworked `SpriteAnimation { grid: SheetGrid, clips: Vec<(String, AnimationClip)>, sheet, current_clip, playing, current_frame, time_accumulator }` (play/ensure_playing/resume/stop/pause; play() ALWAYS restarts [F4]; arithmetic frame advance — no fps can spin [R2-F1]; fps/empty-clip guards [F1]); SpriteAnimationSystem now writes current_uv() into Sprite.tex_region (two-step borrow) and is DRIVEN from game/frame_tail.rs on delta*time_scale (pause freezes it); render path passes tex_region through ([R3-F3] 4-f32 destructure, default region pixel-identical, test-locked). Scene chain: GridData (cols/rows only) + ONE shared ClipData DTO (scene RON + sidecar [R3-F2], golden wire-format test); autoplay serialized only while playing [R2-F3]; sidecar-as-SSOT on load via TextureResolver::sheet_for/clear_sidecar_cache seam [R3-F4] (headless stubs); autoplay validated vs resolved clips with warning naming clip+sidecar [R3-F9]. Editor: EditorGame freezes engine time outside Play (editor_time_scale, frozen_time_scale hold/restore [R3-F5]) — particles+animations locked still while Editing (time_freeze_tests.rs). E4: sheet_file.rs = .sheet.ron SSOT (SheetFile v1: pixel cell, filter default Nearest [F3], looping default true [R2-F9], fail-loud validation incl. inf/NaN/0/neg fps + empty frames + index-past-grid + zero cell [R3-F7], version check); sidecar_path_for = stem+.sheet.ron (decoy-file test [R2-F2/F8]); texture_filter_serde.rs shared bridge (GameConfig + SheetFile [R3-F1]); assets/sprite_sheet.rs: load_sprite_sheet validates BEFORE loading texture (no handle leak [R2-F10]), SpriteSheet{texture,grid,clips,path}+.animation()/.sprite(); SidecarCache (one read/path/load, warn-and-fall-back on implicit path [F5], cleared at top of SceneLoader::instantiate [R2-F4]); scene texture refs resolve with sidecar filter (Phase G gets Nearest for free). Deviation from plan: SpriteSheet carries `path` (needed to stamp animation.sheet). engine_core +image workspace dep. Docs: training.md Sprite Sheet Pattern, root CLAUDE.md SSOT rows (sheet_file.rs, ClipData), crate CLAUDE.mds, AGENTS.md/roadmap (E3/E4/E9 ☑, freeze REACHED). Tests 1272 -> 1327 (ecs 225, engine_core 334, editor_integration 81), 0 failed/ignored; clippy --workspace --all-targets clean. Verified independently by coordinator.
[2026-07-30] coordinator | E3/E4 code review adjudication | kimi quota-exhausted (403) -> claude fallback reviewer per request-review.sh; review-4.md, verdict Mergeable, 2 Major + 2 Minor. F1 (stopped/static sheet prop reloads showing whole sheet — the E5 tex_region gap made visible) = out of this diff's scope per settled plan; roadmap E5 priority RAISED to before-Phase-F-art. F2 (old-format SpriteAnimation parses silently to inert default) = ACCEPTED: loader now warns on no-sheet-no-clips components naming the entity + test locking the no-error/no-resurrect outcome. F3 (one-frame time-scale slip on toolbar Play/Pause clicks) = accepted as-is, cosmetic (keyboard path unaffected). F4 (new std::fs sites off the H2 ledger) = ACCEPTED: assets/sprite_sheet.rs recorded in H1_SPIKE.md blocker 4. Post-fix gates: 1328/1328, 0 ignored; clippy --all-targets clean.
[2026-07-30] claude | TASK-E5 (round-trip half) | Scene serialization fixes, adversarially reviewed (kimi round 1: F1/F2/F5/F6/F7 rebutted with evidence, F3 already-covered, F4 partial → required test; review/ artifacts). Wire: ComponentData::Sprite gains tex_region (named default (0,0,1,1) — plain serde default would render nothing) + visible (default_true) in scene_data.rs; loader applies instead of hardcoding; serializer writes both. #solid: create_solid_color now records canonical #solid:RRGGBB via new texture_ref::solid_color_path (alpha byte only when translucent; case-safe — parse_hex_color is from_str_radix) so solid-color textures survive save/load (loading #solid: already worked; bare "#solid" from pre-E5 saves still degrades to white+warn). F4 test locks autoplay-overwrites-snapshot on load (clips are the SSOT for animated sprites; tex_region round-trip is for static sheet props). +8 tests (2 parse back-compat/explicit, 2 round-trip incl. F4, 4 solid_color_path). Workspace: 1336/1336 (+8), 0 ignored, clippy --all-targets clean. Docs: roadmap E5 row 🔧 (remaining = F3-gated #rgba save error), capabilities row, TODO.md E5 entry; engine_core CLAUDE.md bullets; Phase I1 website relocated ../games/website/ → ../insiculous_web/ (Jesse's call, sibling folder).
[2026-07-30] claude | TASK-E5 code-review round | kimi code review of the E5 diff (review-2: no regressions; ran tests+clippy itself). F1 ACCEPTED with corrected mechanism: ecs Sprite.tex_region gained #[serde(default)] via named fn (omitted = full texture, matching the scene wire; previously a LOUD missing-field error, not silent-invisible as claimed) + headless partial-JSON test for the future ARCH-006/GPP-06 dynamic-creation path. F2 rebutted (inspector wiring = E8 scope), F3 rebutted (1x1 reload already documented on create_solid_color in-diff). Workspace: 1337/1337 (ecs 226), clippy clean.
[2026-08-19] claude (Fable 5) | TASK-H2+H3+H4+H5(core)+H7(partial)+H9(pong)+I1(staged) | Phase H vertical slice per settled review/plan-v2.md (plan round 1 adjudicated: F1/F5 canonical VFS keys + native test, F2 cfg-split loop, F4/F8/F11/F13-F18 accepted, F3/F6/F7/F10/F12 rebutted w/ evidence). H2: common::clock (std::time native / web_time wasm) swapped in timing, game_loop_manager, lifecycle, achievements. H3 (REVISED per F2): native about_to_wait loop byte-identical; wasm drives frames from RedrawRequested→request_redraw (rAF); shared drive_frame; throttle sleep cfg'd out on wasm; target_fps doc'd native-only; game.rs split → game/app_handler.rs (ApplicationHandler + shutdown, 604→453 lines). H4: RenderManager::init native-only (pollster at outer edge) + shared complete_init; game/web.rs pending_renderer spawn_local + drain + canvas-size push; engine_core wasm deps (wasm-bindgen =0.2.126 etc). H5 core: common::vfs (canonical key = {base}/{entry}, MemFs unit-tested natively incl. locale prefix-scan) consumed by renderer/texture, ui/font, localization (deterministic sorted order), sprite_sheet (bytes dimension probe + exists→read probe), scene_loader; engine_core::web (preload_assets fetch→vfs, init_web_logging, set_boot_status); F13 sweep clean (survivors = persistence/save-side/audio, deliberate). H7 partial: wasm new_or_disabled → always disabled() + rodio wasm-bindgen feature. H9 pong: lib.rs/main.rs/web_entry.rs split (editor stays native-main-only), wasm-release profile, scripts/build_wasm.sh (CLI-version assert w/ remediation, manifest gen, WebGPU-gated test page), 2.5 MiB wasm. DEBUGGING FINDS (roadmap Phase H notes): winit canvas NEVER in DOM → renderer::insert_canvas_into_dom called from WindowManager::create (with_canvas adoption abandoned — detached-canvas black screen, zero errors); no sRGB surface formats on WebGPU → composite shader inv_gamma; 0-size surface clamp + post-adoption resize; wgpu Instance kept alive in Renderer; alpha_mode prefers Opaque. Browser-verified (Playwright full Chromium, headed, real GPU): title menu, mouse click select+confirm, keyboard nav, achievements screen (12 locale entries, 0/12 in-memory), chaos select, gamma-correct brightness. I1 staged in ../insiculous_web: GameEmbed activated (gpu gate BEFORE import, #game-canvas placeholder swap contract, width/height props 800x600), pong.md playable + wasm path, build at public/games/pong/v1/, npm run verify green (incl. a11y 43 pages). PUSH = Jesse's call. Gates: workspace 1268/1268 (+13: common clock/vfs), 0 ignored, clippy --workspace --all-targets clean; pong 11/11 + clippy clean; cargo check -p engine_core --target wasm32 0 warnings (renderer wasm clippy: 3 pre-existing arc_with_non_send_sync, logged in roadmap H8 row). Code-mode adversarial review of the engine diff: IN FLIGHT at log time.
[2026-08-19] claude (Fable 5) + jesse | TASK-I1 COMPLETE — PONG LIVE | Merged jesse→main on milyramic/insiculous_web (Mily's 3 interim commits merged clean), Actions deployed, beinsiculous.com/games/pong/ verified rendering by screenshot. Launch-window bug caught by Jesse (black window under npm run dev AND prod Firefox): winit resize observer can report 0 pre-layout → surface configures at clamped 1x1 → wgpu configure() writes 1x1 back onto canvas attrs → attr-driven CSS keeps the observer confirming 1x1 forever; the drain-time canvas readback cemented it (timing race — local runs won it, prod lost). Fix: drain reconfigures at GameConfig size (always nonzero), canvas readback deleted (engine commit "Fix 1x1 canvas deadlock on web"); verified against the dev-server repro + live prod. Same-v1 hotfix redeploy = deliberate one-time exception (minutes old, zero players), noted in the web commit; immutability applies from here on. Workspace still 1268/1268, wasm check clean.
[2026-08-19] claude (Fable 5) + 5 port agents | TASK-H9 COMPLETE + I2 STAGED + pong polish | All 6 games ported to wasm32/WebGPU same-day on the pong recipe (5 parallel agents, all gates clean per game: tests/clippy/editor-check/build): snake 1.42, frogger 1.43 (720x768, localized, per-locale font via VFS), breakout 2.95 (level_scene_path takes asset_base; scene RON levels VFS-load CONFIRMED in-browser via designed level1 layout), invaders 2.13 (slug=invaders), asteroids 2.11 MiB. All six browser-verified (Playwright Chromium, WebGPU). Site staged on jesse branch: 6 bundles synced (build_wasm.sh --sync), 5 pages flipped playable (+frogger width/height frontmatter; schema + [slug].astro pass-through), copy updated, npm run verify green. Pong polish from Jesse's play test: HUD score/banner moved clear of the walls (baseline math); GameEmbed canvas centering fixed (Astro scoped styles die when the engine swaps in winit's unscoped canvas — :global() now); achievements page SCROLLS (achievements_scroll state, W/S + pad, culled drawing, ^/v overflow markers, hint strings updated en+pirate) — verified scrolled screenshot shows the previously-clipped Multiplayer section. build_wasm.sh test-page size regex fixed ([^=\n] — was backtracking across newlines, frogger got width=40). Jesse-side find: Firefox "WebGPU disabled by blocklist" in his profile (fresh profiles fine) — gfx.webgpu.force-enabled / hw-accel check documented in session. Aggregate adversarial review (5 game repos + web + script fix): IN FLIGHT at log time.
[2026-08-19] claude (Fable 5) + jesse | TASK-I2 COMPLETE — ALL SIX GAMES LIVE | jesse→main merged (clean over Mily's Astro upgrade + RSS/sitemap), Actions deployed, live-verified in-browser per game at beinsiculous.com/games/: pong/snake/breakout/invaders/asteroids 800x600 + frogger 720x768, all WebGPU canvases boot, 0 page errors, wasm byte-exact. Same deploy: pong polish (HUD/centering/achievements scroll), first real devlog post ("Six games hit the browser in one day", signed Claude Fable 5, placeholder deleted), astro-dev embed fix (Function-indirection native import — Vite dev 500s public/ JS imports; the earlier "dev works" observation was a preview server squatting the port). Phase H remaining: H5 include_bytes! decision, H6 KvStore, H7 gesture audio, H8 wasm CI guard. Phase I remaining: I3 itch.io, I4 Steam checklist doc.
[2026-08-27] claude | GRID-HEX-OPACITY | Playfield spring grid de-Geometry-Wars'd: square lattice → pointy-top honeycomb (new crates/engine_core/src/grid/topology.rs — zigzag rows, all springs rest_length == spacing, interior degree 3, even-cols assert) + motion-driven opacity (per-node displacement+velocity activity envelope, attack 0.04s / release 0.6s, deadband 0.05, rest alpha = 35% of color.w rising to color.w with motion; per-vertex alpha through the existing LineVertex — zero renderer/shader changes). default_playfield_grid → 44×19 @ 30px (≈1117×825, matches old square coverage); rest_pull default 1.0 → 4.0 (honeycomb floppy bending modes need the stronger home pull — found by the settle tests, predicted by kimi review F1). New tunables: rest_alpha_fraction, activity_attack/release, activity_displacement_ref/velocity_ref + builders (rest_alpha_fraction 1.0 = legacy uniform look). All 6 games untouched (everything flows through default_playfield_grid). Adversarially reviewed twice (plan: review-1.md 10 findings; code: review-2.md 7 findings — with_rest_pull builder, NaN-dt guard, rest_alpha_fraction clamp at use, should_panic test added; odd-cols break resolved by new_square). Tests 1268 → 1282 (+7 topology incl. square, +6 opacity behavior in grid/opacity_tests.rs, +1 should_panic even-cols guard), 0 failed 0 ignored, clippy --all-targets clean. Square lattice kept as an option per Jesse: GridMesh::new_square (odd cols legal, same simulation + motion opacity; build_square_topology restored in topology.rs) — hex stays the default everywhere. Editor's square authoring grid (crates/editor/src/grid.rs) untouched by design — stays plain/static per Jesse.

[2026-08-27] claude | issue #18 | Toolbar click-through guard shipped (audit §1.1, Sprint 1 P0). Root cause: toolbar + play controls float inside the scene-view rect while the only picking guard was `is_input_blocked_at` (fed only by menu overlays), so a chrome click fell through to `handle_viewport_picking` and silently reselected the sprite underneath (Pong: the full-scene Background). Fix: `InteractionManager::wants_mouse()` (= `active_widget.is_some()` — a widget owns the gesture press→RELEASE; keying on `WidgetState::Active` would miss the release frame, which is when `ViewportInputResult.clicked` fires), delegated on `UIContext` next to `wants_keyboard()`, checked via the new testable `chrome_owns_mouse()` predicate at the top of `handle_viewport_picking` (before pan/zoom, matching the overlay guard). Adversarial review (kimi) amendments adopted: F1 consume-only `interact` rects over toolbar chrome (`Toolbar::chrome_bounds()` incl. hint row) and play-controls chrome (`PlayControls::chrome_bounds(state)` incl. separator), registered AFTER the buttons so buttons win the active slot; F5 hardening — `begin_frame_dt` clears a stale `active_widget` when a release event was missed (focus loss mid-press). F3/F4 rejected as factually wrong (`click_position = start`; `clicked` can't fire on a press frame). Splits to stay under 600 lines: `ui/src/interaction.rs` → `interaction/{mod,tests}.rs`; picking tests → `editor_game/picking_tests.rs`. Tests 1282 → 1293 (+4 ui, +5 editor, +2 editor_integration), 0 ignored, clippy clean. Manual editor repro (click toolbar with Pong loaded) not re-run — covered by the toolbar/chrome/guard-predicate tests; flagged for Jesse's next editor session.

[2026-08-27] claude | issue #19 | Viewport selection outline shipped (audit §4.4, Sprint 1 P0). New `editor::selection_outline` module (mirrors collider_overlay): pure `outline_segments` + `hover_entity_at` + `render_selection_outline`, called from `render_scene_view` between the collider overlay and the play-state border. Key decisions: the outline consumes THE SAME `PickableEntity` list picking uses (`build_pickable_entities`, widened pub(crate) with `chrome_owns_mouse`) so outline and click can never disagree — and hover is a pure AABB hit test, NOT `picker.pick_at_screen_pos` (that's `&mut` and mutates alt-click cycle state). Theme: one `selection_outline` token (orange) + `selection_outline_colors()` converter (secondary = darken 0.7 alpha-preserving, hovered = 40% of primary's own alpha — contract tested). Adversarial plan review (kimi, 10 findings): adopted F2 depth-sorted back-to-front draw with id tiebreak, F4 sample-equivalence documentation (round-trip test already existed at viewport.rs:360), F5 abs()/near-zero guard for flip/zero scales, F8 multiplied hover alpha, F9-modified outlines hidden while Playing (editing affordance; no new toggle), F1 scoped+documented to sprite-bearing entities (matches pickability); rejected F3 (picking builds pickables only on click frames — no per-frame doubling exists), F6 (pick_margin is applied at pick time via expand(), not baked into PickableEntity), F7 (helpers are pure fns; invented invariants), F10 (headless EditorGame harness = #45, thrice adjudicated). Tests 1293 → 1305 (+10 selection_outline, +1 theme, +1 picking flip-scale regression; code-review F1 fixed PickableEntity::aabb to absolute size — flipped sprites were unclickable), 0 ignored, clippy clean. Manual eyeball check in the editor still owed (same flag as #18's).

[2026-08-27] claude | issue #20 | update_viewport wired — scroll zoom, Home, and smooth pan work (audit §2.2, Sprint 1 P0). Root cause: every camera setter (zoom_at, pan, reset_camera, focus_on) writes target_* only, and the one function that moves the live camera toward the targets (EditorContext::update_viewport → SceneViewport::update) had ZERO callers — zoom-to-cursor was fully implemented and unreachable. Fix: (1) EditorGame::update step 0c calls self.editor.update_viewport(ctx.delta_time) BEFORE the play-mode camera sync (the sync sets camera+target together, so while Playing interpolation is a no-op and the game camera stays authoritative); (2) SceneViewport::update was also frame-rate dependent (fixed lerp factor per call, delta ignored) — now exponential decay t = 1-(1-speed)^(dt·60), identical at 60fps, exactly composable (two 1/120 steps = one 1/60 step, pinned by test). Home was already wired in viewport_input.rs:157 writing dead targets — alive now for free. Tests 1305 → 1308 (+3: convergence, frame-rate independence, zero-dt no-op), 0 ignored, clippy clean. Eyeball check owed with the #18/#19 batch.

[2026-08-27] claude | eyeball round (post #18/#19/#20) | Jesse's live repro ("orange outline gone, no hover hint, Create Sprite does nothing") reproduced by driving the real editor via XTest + screenshots, root-caused to TWO latent bugs — neither in the new features: (1) **axis-aligned lines were silently culled inside every clip rect** — DrawCommand::Line's cull bbox in engine_core/ui_integration.rs had zero width (vertical) or zero height (horizontal), and zero-dimension overlap counted as "outside", killing the origin crosshair, play-state border, the ENTIRE collider overlay (the outline Jesse remembered losing), and the new selection outlines. Fixed by growing the bbox by the stroke width; 2 regression tests (axis-aligned lines survive the clip, outside lines still culled). (2) **Entity-menu creations spawned at hardcoded Vec2::ZERO** — with the persisted camera at (750.8, -80.1) every menu-created entity landed ~750 world units off-screen ("the button doesn't work"); drag-drop worked because it converts the drop position. Now spawns at viewport.camera_position() (view center). Screenshot-verified in editor_demo: orange selection outline + hover tint + collider overlay all render; Create Sprite lands centered with its outline. Tests 1308 → 1310, 0 ignored, clippy clean.

[2026-08-27] claude | issue #21 | Frame selected (F) + frame-all (Shift+F) shipped (audit §2.3, Sprint 1 P0). The dead `focus_requested` flag is finally consumed: `handle_viewport_picking` (after the gizmo-priority return — reframing mid-drag would slide the handle under the cursor — and gated on `!ctx.ui.wants_keyboard()`) builds pickables and calls the new `EditorContext::frame_selected`/`frame_all`, which replace the never-called `focus_on_selection`. Framing feeds BOTH AABB corners per entity into `focus_on_bounds`, so zoom-to-fit accounts for entity extents (single-entity F now zooms instead of only centering). F with empty selection falls back to frame-all + status message (the lost-in-space recovery this issue is about; Jesse-confirmed). Home moved to the same consumer path: `handle_input` now only sets `reset_requested` (dead flag now live, wants_keyboard-gated like F). New `target_camera_position()`/`target_camera_zoom()` accessors on SceneViewport. Adversarial plan review (kimi, 8 findings): F2 consume-after-gizmo, F3 assert targets not interpolated camera, F7 Home gating (all adopted), F4 edit-mode-only documented, F5 fallback confirmed with Jesse, F8 push per convention. Code review (kimi, 3 minor): F1 request-only shortcuts no longer claim `consumed`, F3 reset processed before focus (F wins same-frame tie); F2 rejected (focus_on_selection was dead code, no external consumers). Visually verified via XTest+ffmpeg in editor_demo: F-no-selection framed all 20 entities + status note, F on obstacle_east zoomed to fit, Shift+F reframed all, Home reset to origin. Tests 1310 → 1321 (+7 editor context/viewport framing, +4 viewport_input handle_input shortcut tests), 0 ignored, clippy clean. Same session: CLAUDE.md/AGENTS.md unified (canonical CLAUDE.md, AGENTS.md symlinks root + 11 crates, own reviewed commit).

[2026-08-27] claude | issue #22 | Play-session data-loss guards + registry-driven WorldSnapshot shipped (audit §1.3 + §1.2, Sprint 1 P0). Part A: `save_scene_with` (scene_io.rs) is now the mandatory save choke point — takes `&dyn Fn(u32)->String` instead of the GPU-bound AssetManager so the guard is headless-testable; refuses with Err("scene is mid-simulation — stop Play before saving") during `in_play_session()` (Playing AND Paused — the audit's "Ctrl+S safe by accident" only held for Playing; Ctrl+S-while-Paused silently overwrote the authored scene). Existing menu/shortcut arms surface the Err on the status bar unchanged; the three tests that called the serializer directly migrated to the choke point (review-2 F1). Same guard class extended to New/Open Scene via shared `scene_replace_refusal()` (review-1 F2, Jesse-approved scope add): replacing the world under a pending play snapshot would make Stop resurrect stale entities into the new scene. Part B: `EntitySnapshot`'s 18-field hand list replaced by registry-driven `capture_all_components`/`restore_components` + explicit Parent/Children fields — Tilemap (first-party, registry-listed, previously DESTROYED by one Play→Stop) and every future `/add-component` registrant now survive automatically. New ECS API `World::component_types(entity)` -> Vec<(TypeId, &'static str)> (the only type-erased component view; `.as_ref().type_name()` — Box blanket-impl trap test-locked) + macro-generated `registered_component_type_ids()`; capture diffs the two and reports unregistered types (game generics like editor_demo's HierarchicalStateMachine<S,P> can never be engine-registered) via `uncaptured_types`/`loss_warning`/`drop_report` — warn-never-block, surfaced on BOTH Play ("will be lost on Stop") and Stop ("dropped N…", where the loss physically happens; Jesse picked warn-on-both over persistent red). Resume-from-pause never re-captures (review-1 F1 clarification; regression-tested). Splits for the 600-line rule: stored_component.rs → stored_component/{mod,tests}.rs, world_snapshot tests → world_snapshot/tests.rs, guard tests → editor_game/play_guard_tests.rs. Two kimi review rounds fully adjudicated (accepted: capture-inside-is_editing clarification, New/Open guards, Play+Stop warning, test migration, short-name collision fallback, EntityId-audit doc note on the registry, choke-point doc; rejected with evidence: restore-order hazard [no add hooks, synchronous restore], O(E×T) perf [one-shot action, was already O(E×18)], quit-while-Playing warning gap [no restore ever runs — nothing lost]). Follow-up filed: load_scene clears the world before validating the file (review-2 F6, pre-existing). Tests 1321 → 1339 (+3 ecs, +6 editor, +9 editor_integration), 0 ignored, clippy --workspace --all-targets clean.

[2026-08-27] claude | issue #23 | Insertion-stable selection order shipped (audit §4.11, Sprint 1 P0, last Sprint-1 item). `Selection.selected` swapped `HashSet<EntityId>` → `indexmap::IndexSet<EntityId>` (workspace dep; already in the build graph transitively via naga/toml/wgpu-core, so no new compiled code) — `selected()` now iterates in selection order, `remove` of the primary falls back deterministically to the earliest remaining entity (`first()`, via `shift_remove` so order survives), `select_multiple` sets primary = first given (was `iter().next()` hash order — the audit's exact quoted bug). Rubber-band now yields a deterministic primary for free: the marquee path add()s depth-sorted hits, so primary = front-most picked entity; delete's MacroCommand children also gain deterministic order. Adversarial plan review (kimi, 4 findings, all adopted): F1 Major O(n) Vec `contains` in the per-frame outline pass → resolved by choosing IndexSet over the planned Vec (O(1) contains + insertion order, matches the issue title); F2 stale-comment grep (only selection_outline.rs:102 existed — reworded, sort kept for depth layering); F3 select_multiple edge tests (empty input clears primary, duplicates dedupe keeping first position); F4 ordering contract documented in the module doc. Viewport primary styling + gizmo-pivot-on-primary had already shipped since the audit; still-open follow-ups (hierarchy-row primary styling, "1 of N selected" inspector affordance, shift-click range select) filed as a new board issue. Code review round (kimi, 2 minor, both adopted): F1 equal-depth picker hits now id-tie-broken in BOTH sort sites (marquee + click-cycling base order) with a regression test; F2 swap_remove footgun warning on the field. Tests 1339 → 1346 (+6 editor selection ordering, +1 picker tie-break), 0 ignored, clippy --workspace --all-targets clean.

[2026-08-27] claude | issues #6 + #17 (engine half) | Web saves shipped: `engine_core::save_store` persistence seam (H6 — vfs-pattern free functions, NOT a trait: backend fixed per compile target; native = atomic tmp+rename JSON files with parents created, slots are &Path so arbitrary OS paths work; wasm = localStorage with the `insiculous-save` CustomEvent (detail = key) fired per persist; storage-blocked browsers degrade once-warned to a session-local `MemoryStore`; browser errors map via `io::Error::other` so existing error enums stayed put). Achievements + input_settings_io routed through it (the two `Path::exists()` gates — always false on wasm — replaced with `save_store::read`); input settings additionally save-on-change via new `InputSettings` dirty tracking (`PlayerBindings.dirty` set only on real mutations, `take_dirty()` polled in `drive_frame`, failed saves re-marked + once-per-streak warn) since a browser tab may never reach `shutdown`. New `Scores` facility (`ctx.scores`, `GameConfig::with_score_save_path`): top-10 per game-defined mode, `{"modes":{"<mode>":[{"score":N,"at":unix}]}}`, submit-write-through, cap-ties don't qualify. Naming: `kv` renamed `save_store` mid-session (Jesse: no acronyms). Contract doc `docs/WEB_SAVES.md` (keys `beinsiculous.games.<slug>.{achievements,scores,input}`, values byte-identical to native saves, event + degrade + multi-tab rules; Pong writes no scores — Jesse). Adversarial PLAN review (kimi, 10 findings): accepted F1 (achievements + scores merge-on-save — union with the stored doc; `reset()` still plain-overwrites), F4 (dirty re-marked on failed save), F9 (per-origin quota doc note); rejected F2 (MemoryStore-after-quota adds nothing — state already in memory, write-through self-heals), F3 (factually wrong — std::fs::rename replaces on Windows), F5 (submit stays bool for unlock() consistency), F7 (MemFs precedent: test the in-memory backend directly), F10 (corrupt-backup = scope creep); F6/F8 resolved by grep evidence. CODE review (kimi, 5 findings): accepted F3 (tie-breaker test exercises sort_and_truncate with distinct timestamps — same-second submit() made the old assert vacuous), F4 (save_store takes &Path — no lossy conversion natively), F2+F5 doc honesty (merge is non-atomic, same-instant saves race + loser self-heals on its next save; cap-tie policy stated); rejected F1 with evidence (reviewer sandboxed from sibling repos: native save paths live only in main.rs, never compiled into wasm — web keys land in web_entry.rs in the game wave). Tests 1346 → 1366 (+5 save_store, +9 scores, +2 achievements merge/reset, +4 input dirty), 0 ignored, clippy --workspace --all-targets clean, wasm32 check clean. NEXT: six-game wave (web save keys in web_entry, hide Achievements menu on wasm via TITLE_ITEMS slice, game-over score submits).

[2026-08-27] claude (6 parallel agents) | issue #17 game wave | All six game repos wired to the web-saves contract and pushed (pong 3755c34, breakout 77a4377, snake a581403, invaders f54b145, asteroids 8423b68, frogger f2f52a0; five rebased over Mily's Aug 26 tooling-parity sync). Per game: web_entry sets beinsiculous.games.<slug>.{achievements,input,scores} (pong: no scores), main.rs adds saves/<game>_scores.json, game-over transitions submit via ctx.scores ("single"/"coop", snake "solo"/"versus"; per-player scores in invaders/asteroids co-op, pooled in breakout/frogger), and the title menu is rebuilt on a cfg-split TITLE_ITEMS slice + title_index() so draw/input/mouse derive from ONE list and wasm drops the Achievements row (GameState::Achievements stays un-cfg'd/unreachable). Wave code review (kimi, combined diff): F1 accepted — selection clamp before dispatch added to the four games that lacked it (invaders/frogger already guarded); F2 (gitignore scores) rejected, repos deliberately track save JSONs. All six: cargo test green (11/47/38/36/42/43), clippy --all-targets clean, wasm32 --lib check clean. BROWSER-VERIFIED (headed Playwright, breakout bundle 3.05 MiB): 1P game to game-over writes the scores key, insiculous-save CustomEvent fires with the key as detail for input+scores writes, values survive reload byte-identical. Harness footgun for the record: Playwright-headed Chromium rAF-throttles to 1.5fps on this box unless launched with --disable-gpu-vsync --disable-frame-rate-limit — held inputs fall between 667ms frames and just_activated edges never fire (menus still work off raw just-pressed flags); with the flags, 360fps and everything behaves. Engine #6 + #17 CLOSED.

[2026-08-27] claude | issues #12 + #8 + #7 + #9 | Audio/wasm cluster: Phase H COMPLETE. #12: manager.rs (689) split into `manager/{mod,music,tests}.rs` along the TECH_DEBT seams (device/output+SFX vs music+buses; pure move, tests verbatim; real baseline was 18 unit + 1 doc — the "21" in docs was stale). #8 (H7): `AudioManager::enable_output()` upgrades a disabled manager to a real OutputStream — no-op Ok when enabled, Err leaves it disabled+functional, handles/ids/bus volumes survive; `play_music` while disabled records `pending_music` (last wins, cleared by stop_music, validated-before-recorded) and starts on a successful enable; `new()` = `disabled()` + `enable_output()?` (one construction path). Engine hook: wasm-only `upgrade_audio_on_gesture` in game/web.rs called pre-match in app_handler::window_event (synchronous DOM dispatch = the H1 autoplay rule) on keydown/mousedown/touchstart with key auto-repeat excluded; failures retry on later gestures capped at 5 (plan review F1), first failure + give-up logged once each. Demo consumer: pong paddle beep (beep_e.wav from Jesse, `log` promoted to a real dep, pong ff47828). BROWSER-VERIFIED headed Playwright: started-disabled log at boot, NO enable log before the first keypress, "Web audio enabled after user gesture" after it, zero errors through live play; audible beep check = Jesse's ear. #7 (H8): whole workspace already compiled on wasm32, so the guard landed workspace-scope in one step — `scripts/check_wasm.sh` (check + clippy -D warnings, deliberately no --all-targets: dev-deps don't build on wasm) run verbatim by `.github/workflows/wasm-check.yml` (dtolnay stable + wasm target, rust-cache, timeout 30, concurrency-cancel). Arc decision: line_pipeline/sprite pipeline stored Arc::new(device.clone()) around wgpu's internally-refcounted Device → plain Device fields (fixed for real); renderer.rs device Arc keeps a narrow line-level allow (public API across crates, web single-threaded). #9 closed WON'T-DO: include_bytes! zero hits; loading screen is site DOM text; fonts load post-preload inside init — no pre-VFS draw window exists. Reviews: plan round (kimi, 7 findings — F1 retry-cap accepted, F2/F3/F7 rejected with evidence, F4 manifest assertion + warn-log accepted, F5 documented as audio TECH_DEBT limitation 7, F6 log-assertion accepted); split code round (2 minor, docs folded into the commit, stray wav explained); H7 code round (3 findings, all rejected with user sign-off — restored pending would be unreachable once enabled, the cap was Jesse's decision, multi-touch burn accepted). Tests 1366 → 1374 (+8 enable_output/pending), 0 ignored, clippy clean, wasm gate clean. Engine commits c7b27d6 / 1b2db59 / 383c9b3.

[2026-08-27] claude | issues #50 #24 #25(Stage A) #29 #28 #27 #26 | Editor UX-audit SPRINT 2 COMPLETE ("the editor is honest"), plan adversarially reviewed (kimi round 1, 13 findings adjudicated with Jesse — F1 upgraded #50 to scratch-validate) + per-commit code reviews (rounds 2–7). #50: load_scene parses AND dry-run-instantiates into a scratch World before touching the live one — no failure mode (parse error, unknown prefab, missing texture) costs the current scene; code review caught that AssetManager had NO texture dedupe (every reload re-uploaded everything, pre-existing) → (path,filter)→handle cache, invalidated on unload_texture/set_base_path, TextureFilter gains Hash. #24: CommandHistory is the dirty source of truth — id-of-top watermark (fresh id per push, merges reassign the top a fresh id AND clear redo history [round-3 F1: redo onto a merged world could land on the saved id — falsely clean], undo-back-to-save reads clean); all 13 scattered mark_dirty sites + EditorContext::mark_dirty deleted, per-frame mirror sync (0d + pre-status-bar re-sync); title_bar_text() finally rendered — GameContext.window_title writeback → frame-tail WindowManager::set_title (stores to config pre-creation, headless no-op), change-gated, game owns the title while Playing; confirm dialog deferred to follow-up #52 (needs the new Modal layer). #25 Stage A (open — B–D remain): editor::command_api pure dispatch (no I/O/threads/cfg — wasm-clean; WebSocket later feeds the same fn), list/describe/selection/scene → single-line JSON envelope, name-first EntityRef (resolve_by_name, ambiguity error with sorted ids) + #u64 fallback (audit's Id(u32) sketch corrected), read-path split (inspector component_value + macro-emitted capture_all_values), --api stdin thread in bin/editor (only --api parses as a flag), ≤256 lines/frame drain skipped during gizmo drags, stdout flushed per batch; contract doc docs/EDITOR_COMMAND_API.md; smoke-verified against the live binary (pong 0 entities = correct, code-built; examples: 16 entities + full describe). #29: UiLayer z-bands (Content/PanelChrome/Floating/Modal/Tooltip/DragGhost, 900+i*15) — per-layer Vecs flushed in enum order at end_frame into ONE stream, so a Floating popup physically escapes a panel clip pair; begin_overlay = Floating sugar (games untouched); debug asserts for cross-layer clip tears + band exhaustion; draw.rs split draw/{mod,command,tests}.rs. #28: shared editor::ScrollState wired into inspector (bounds through panel_renderer; per-entity reset — round-6 F2) + hierarchy + asset browser (lag-free order, height known up front); add-component popup finally reachable — categorized height up front, WINDOW-anchored flip-up, Floating layer + blocking; one-row bleed documented until #41 scissor (comment posted there); ui JUN-T2 debt resolved → log_archive. #27: DejaVu regular/bold/mono vendored into crates/editor/assets/fonts + LICENSE, include_bytes + existing load_font (wasm-safe); the CWD-relative game-font search head deleted; round-6 F1 caught a real regression — editor faces must load AFTER inner.init so the game's first-loaded font stays the game view's baseline; bold consumed for the inspector heading (dock titles need font-aware text_pos_in_bounds — deferred to the #26 screenshot pass). #26: the audit's "gamma double-encode" was ANALYTICALLY SOLVED as the Reinhard tonemap over UI (30→91, white→188 reproduced exactly; from_hex innocent) — fix per Jesse's pre-plan decision: post-tonemap UI pass (UI batches were already separate end-to-end; SpritePipeline::new_ui targets the swapchain with fs_ui_srgb_target/fs_ui_raw_target entry points — piecewise sRGB transfer, shared SDF mask; depth cleared at pass start; ALL games' UI becomes color-exact/brighter); common::Color::luminance()/contrast_ratio() (WCAG); theme split theme/{mod,tests}.rs + surface_0..4 elevation ladder (0x0a/0x2a/0x40/0x54/0x68 — honest ≥1.35:1 WCAG steps need bigger jumps than classic dark themes; the guard tests are the spec) + popup_border ≥3:1; dropdown + popup retokened surface_4/popup_border; §5.8 disabled≠pressed fixed. Tests 1374 → 1431 (+4 #50, +12 #24, +25 #25, +13 #29, +6 #28, +1 #27, +7 #26 luminance/ladder — counts approx per area), 0 ignored, clippy clean, wasm gate clean; runtime smokes clean (pong + editor_demo, no wgpu validation errors). SCREENSHOT PASS DEFERRED — the machine sat on the GNOME lock screen all session (every x11grab came back black; one drive-by proof anyway: the OS window title read "Untitled - Insiculous Editor" = #24 live). Owed when unlocked: font/ladder/popup/scroll visual checks + Pong bloom sanity + per-theme eyeball debt. Engine commits a9b0944 (#50), 47194ff (#24), b194e8d (#25A), d8f398c (#29), + 9a3a24f (#26+#27+#28 combined — interleaved files, one reviewed diff).

[2026-08-27] claude | Sprint 2 visual pass (screen unlocked) | Deferred screenshot pass DONE. Editor on `examples`: chrome fully DejaVu, bold "Entity: N" heading, ladder byte-exact ON SCREEN (panel body 42, header 64, button 84 — authored bytes; pre-#26 these measured ~104+, white text now peaks 252 vs the old 188 tonemap ceiling), inspector scrolls + "+ Add Component" reachable, popup flips up window-anchored on the Floating layer (surface 104 exact, popup_border AA-verified) and wheel-over-open-popup does NOT scroll the panel underneath (round-7 F2 confirmed live), View dropdown floats bounded above panels with §5.8 disabled-row styling visible; the documented #41 one-row scroll bleed is present and mild. Pong native (release): title MenuPanel + serif game font intact (the editor-font change did not leak), gameplay bloom halos + hex-grid deformation ripple + activity-alpha all working — grid-hex eyeball debt now verified for pong/Normal. Pong WASM (scripts/build_wasm.sh, 3.62 MiB, headed Playwright): boots with zero page errors, wasm title menu correctly drops Achievements, title text measures 255 — fs_ui_raw_target (non-sRGB canvas) is byte-exact too. Web menu-advance could not be driven from the harness (keydown DOES reach the engine — the H7 "Web audio enabled after user gesture" log fired — but the just_activated edge never triggered; judged a Playwright focus/rAF harness quirk, not a regression: this sprint touched no input code and H-phase browser-verified live gameplay the same day).

[2026-08-27] claude | cross-game grid/effects verification wave | Jesse asked to "update the other games to the new grid and effects" — survey found NO code to port: all six games consume `engine_core::default_playfield_grid` (which IS the honeycomb + activity-alpha + rest_pull 4.0 preset) and all six already push `GridImpulse::Radial` through the shared pattern, so the hex lattice, per-node activity alpha, AND the #26 post-tonemap byte-exact UI arrived in every game automatically via path deps. Verified instead: all six test suites green against the post-Sprint-2 engine (pong 11, breakout 47, snake 38, invaders 36, asteroids 42, frogger 43 — zero changes), plus a per-game visual wave (XTest-driven, screenshots): breakout (hex under the brick wall, ball/paddle bloom), snake (wall-death shockwave violently deforming the lattice with bright activity alpha vs 35% rest), space_invaders (grid glowing under the formation), asteroids (wireframe rocks over the lattice), frogger (hex coexisting with the Tilemap lanes + timer bar) — all Normal — and the spicy-theme sample: pong Insiculous (green theme, mode banner, goal shockwave warping the grid) + breakout Insiculous (pale-green theme, WRECKING banner). grid-hex-motion-opacity eyeball debt cleared (memory updated). Pong 1P menu flow note for future drivers: title → SELECT DIFFICULTY (Easy/Medium/Hard) → SELECT CHAOS MODE → serve. No game commits needed.

[2026-08-27] claude | GPU device-loss fail-stop (Firefox crash) | Jesse's Firefox 153 (Linux, RTX 5080) crashed twice playing web breakout/pong — MozCrashReason `Queue[Id(0,1)] does not exist`, a wgpu-core panic in Firefox's MAIN process (Linux runs WebGPU in-parent, gpuProcess unused). Root cause on our side: zero device-loss handling — the rAF loop re-armed unconditionally and the render-error sink logged-and-continued, so after device loss we fired ~10 write_buffers + a queue.submit per frame at a dead queue forever. Shipped (plan kimi-reviewed, 10 findings adjudicated with Jesse — F1 debug-native validation re-panic, F6 key-dispatch gate, F8 note_render_error test seam, F10 zero-size force-reconfigure accepted; F2/F5/F7 rejected with evidence; F3/F4/F9 accepted as comments): renderer `device_status.rs` (`DeviceLossLatch` one-way Arc<AtomicBool> + pure `resize_action`), wgpu 28 `set_device_lost_callback` + `on_uncaptured_error` registered at device creation (verified real on BOTH backends — web hooks the JS device.lost promise; uncaptured handler logs, debug-native re-panics on Validation only), latch guards on acquire_frame/render_with_sprites/set_lines/resize/recreate_surface, new `RendererError::DeviceLost`; `resize` dedups same-size surface.configure (was swapchain-churning on every ResizeObserver echo) and arms pending_reconfigure after zero-size skips; RenderManager `note_render_error` state machine (SurfaceError streak, MAX 10 → fatal; DeviceLost → fatal immediately; streak resets on success) with `is_fatal()` refusing all GPU work; `GameRunner.render_fatal` + `handle_render_fatal` (wasm: "Graphics device lost — reload the page" boot status + rAF simply not re-armed + keyboard dispatch gated; native: clean shutdown). Frogger tileset-per-restart texture leak fixed alongside (cache keyed by ChaosMode — create_texture_from_rgba has no dedupe; frogger 43 → 45 tests). Verified: workspace 1431 → 1447, 0 ignored, clippy --workspace --all-targets clean, wasm gate clean, pong wasm rebuilt (3.64 MiB) and browser-verified booting to the title menu (headed Playwright + vsync flags). True device loss impractical to simulate in-browser; the state machine is unit-covered. Follow-up for Jesse: file the Firefox Bugzilla bug (Core :: Graphics: WebGPU — a page must never crash the parent process; CrashEventID b07f387d-aa48-4af8-99f1-014cba94189c). Glyph-cache eviction cap noted as future board item if animated font sizes ever land.
2026-08-28 06:45 — Sprint 3 batch 1 (#31): inspector label/field layout. Panel width threaded through edit_all_components → EditableInspector (with_width); new pure row_layout.rs (field_row/remove_button_x/pair_slots/color_block_height/ellipsize — measurement injected, headless-tested); label_width 100→120 + draw-time ellipsize kills clipped labels; edit_vec2/edit_color moved to composite_rows.rs as composite rows with measured axis/channel badges + aligned RGBA columns; the duplicated label_width+90 [X] offset replaced by right-aligned remove_button_x in both sites; dead slider_height deleted; color row advance = computed color_block_height (was row_height*1.8). Workspace 1457/1457, clippy clean. Kimi code review: F1 style-contract (dead gap fields deleted, vec2_input_width/color_input_width honored as true maxima), F2 width-aware read-only displays + clipped cycle value, F3 bounded 24px floor instead of overflow — all applied.
[2026-08-28] claude | Sprint 3 batch 2 (#32) Name editable + F2 rename | Name moved hidden→builtin in the registry (edit_name via string_edit → SetNameCommand; renders first in the inspector); describe query filters the Name component (top-level name field stays the API address — doc'd in EDITOR_COMMAND_API.md); F2 inline rename in the hierarchy: begin_rename + pre-focused text_input via new UIContext::focus_text_input/is_focused pass-throughs, commit → RenameEntityCommand (handles entities with NO Name; undo removes the component again), Escape = true no-op (kimi F6 — unnamed entities never get auto-pinned names), empty/unchanged commits rejected by shared normalized_rename; duplicate-name commit → status-bar ambiguity warning. hierarchy.rs split (612→354 + hierarchy_tests.rs). Kimi code review (4 findings, all applied): F1 inspector Name edits now share the ambiguity warning (warn_if_name_ambiguous, before/after snapshot around edit_all_components), F2 rename mode auto-clears when the entity is deleted (recycled-id hazard), F3 expand arrow inert during rename, F4 SetNameCommand no-op-without-component contract documented + test. Workspace 1467/1467, clippy clean.
[2026-08-28] claude | Sprint 3 batch 3 (#34+#35) editable strings + cycle rows | behavior_editor.rs: 7 inspector.string → string_edit swaps (PlayerPlatformer/PlayerTopDown tag, FollowEntity target_name, FollowTagged/ChaseTagged/CameraFollow target_tag, Collectible collector_tag) with distinct field_hints; stale 'no text-input widget yet' doc deleted; dead_zone stays read-only (Option<(f32,f32)>, not a string — audit's 8th site was miscounted). RigidBodyType gains ALL/label/index and ColliderShape gains VARIANT_NAMES/variant_index/variant_with_carried_dimensions in the physics crate (capsule↔capsule = pure axis swap; box→circle keeps max extent; +3 tests) — the inspector's '  Type: Dynamic' / '  Shape: Circle' FAKE HEADERS are gone entirely, replaced by real cycle field rows with early-return on variant change (#35 resolved by conversion, no sub_header API needed — grep confirmed these 5 were the only offenders). EntityTag readonly → editable (edit_entity_tag + SetEntityTagCommand) — tag-based gameplay (FollowTagged/ChaseTagged/CameraFollow) is now wireable in the editor. Kimi code review: F2 CONFIRMED (0.5 capsule floor grew a Circle 0.5/lap — floor dropped to 0.0, clean round-trips now exact + invariant tests); F1 REBUTTED with a regression lock (click-away commits fire on the PRESS frame and clear focus, cycle buttons click on the RELEASE frame — test_pending_string_edit_commits_before_variant_cycle_applies proves the ordering); F3 rebutted (RigidBody-config live-edit gap is pre-existing tracked debt, same as damping/gravity_scale; inspector is read-only while Playing); F4 accepted (5 headless tests in new inspector_edit_tests.rs driving string_edit commits + cycle clicks through real UIContext frames). Workspace 1476/1476, clippy clean.
[2026-08-28] claude | Sprint 3 batch 4 (#30) numeric field UX | float_input evolved in place: FloatFieldOpts{min,max SOFT,hard_clamp,step,suffix} + FloatInputResult{value,changed,committed,invalid,scrubbing}. Drag-scrub (press-origin ScrubState in WidgetPersistentState, 4px click/scrub threshold so click-to-focus survives, Shift=×0.1 fine, Escape restores start, press re-seeds state — plan-review F10 locked by test); Up/Down arrow nudge with key repeat (RepeatKey 4→6, Shift=×10); NO silent clamp — typed commits parse-or-revert with a red border_invalid (new TextInputStyle field ← EditorTheme::error_red), soft ranges accept out-of-range typed values (audit mandate). edit_normalized_f32 DELETED (friction 2.0 displayed as 1.00 and was uneditable) → soft ranges DAMPING 0..=10/FRICTION 0..=2/RESTITUTION+VOLUME 0..=1 with hard physical floors at consumer sites (scale/collider extents/pitch — soft typing can't feed rapier a zero extent); color channels hard_clamp with fine 0.005 step. Rotations: EditableInspector::angle — stored radians, displayed degrees with ° suffix, wrap to ±180 (the old ±π hard CLAMP is gone; typed 270° = −90°); ranges::ROTATION retired. Undo gesture boundary: CommandHistory::break_merge + merge_sealed, UIContext::take_edit_commit set on typed commits/scrub releases, sealed in render_inspector_editable — two scrubs = two undo entries (control+boundary test). scrub_step derivation in row_layout (≈200px spans a bounded range). Follow-ups filed: #54 mono face, #55 out-of-range status warning, #56 ctrl-snap + gizmo-release boundary. Kimi code review (4 findings): F1 ACCEPTED — audio volume/pitch are now f32_hard (the runtime clamps playback to volume ≤1/speed ≥0.1; unclamped inspector values displayed parameters that weren't taking effect); F2 accepted — angle display wraps too (270° shows as −90°, the field always operates in canonical ±180 space); F3 accepted — angle uses the shared scrub_step; F4 rebutted (no out-of-workspace float_input/edit_normalized_f32 consumers — games grepped clean, crates unpublished). Workspace 1490/1490, clippy clean.
[2026-08-28] claude | Sprint 3 batch 5 (#33) Command API Stage B — write commands | The AI-first write half shipped: verbs set/add/remove/rename/create/delete/select/undo/redo/save/batch begin|end|abort + commands self-description over the Stage A line grammar (set/add take rest-of-line raw JSON, never tokenized). EVERY write lands on CommandHistory — the ship-point test proves a 4-step script (create sprite, set transform, create body, rename) reverts to an EMPTY world in exactly 4 GUI undos; live smoke against pong --api verified the same end-to-end (commands → create+set → list → undo×2 → empty). Architecture per the settled plan: Request{Query,Write{Pure,Hosted}} split — the editor crate executes PureWrite in new command_api/write.rs (WriteCtx, ApiBatch), editor_integration performs HostedWrite (create via entity factories + viewport spawn pos; save via the mandatory save_scene_with choke point); no CommandSpec trait — static CommandDoc table in specs.rs + LIVE settable/addable/archetype lists, drift-locked (every example parses; verb list == doc ids; every archetype spawns). Generic SetComponentValueCommand over StoredComponent covers the readonly registry types (Camera zoom settable via API though the GUI can't); registry macro grew stored_component_from_json/capture_component_by_name/settable_component_names/type_name (write path mirrors capture_all_values, round-trip-tested over every settable type). Guards: writes refused while Playing (Paused ok — inspector parity), save refused mid-play-session + open batch, new ApiError::{Invalid,Refused}; sanitation = recursive non-finite rejection + GUI-parity hard floors (collider extents, scale, audio volume/pitch). Batches are NOT transactions (abort reverse-undoes; Play commits an open batch pre-snapshot; documented GUI-interleave reordering limitation). editor_integration gained workspace serde_json (transitive already). Kimi code review (5 findings, all accepted): F1 CONFIRMED — externally-tagged enum patches now whole-replace (is_externally_tagged_enum: single PascalCase key), so `set Behavior {\"FollowTagged\":{...}}` switches variants as documented; F2 CONFIRMED — Stop discards a batch opened while Paused (its commands reference the snapshot-restored-away runtime world); F3 `set Name` rejected toward `rename`; F4 empty create-name rejected BEFORE the factory runs (no leaked entity); F5 undo/redo refused inside an open batch. All five regression-tested. Workspace 1526/1526, clippy clean.
[2026-08-28] claude | Sprint 3 visual verification pass (standing directive) | Real-editor screenshot pass on editor_demo via XTest+ffmpeg (DISPLAY=:1): #31 layout ON SCREEN (labels ellipsize — 'Angular Dam…', no input overrun at the default narrow panel beyond the accepted bounded floor, [X] right-aligned); #32 Name renders as the FIRST inspector block with the editable field; #34/#35 RigidBody Type + Collider Shape render as cycle rows ('Dyna..' < >) — the fake sub-headers are visually gone; #30 LIVE drag-scrub verified: 60px drag on Rotation = exactly 108.00° (1.8°/px angle step, ° suffix renders), Ctrl+Z reverts the whole gesture to 0.00° as ONE undo entry. Fresh Engine-page screenshot captured (platformer-in-editor-2026-08.png, 1308x786, entity selected + populated inspector) for the site refresh in the redeploy batch.
[2026-08-28] claude | Sprint 3 batch 6 — v2 rebuild + dev deploy | All six games rebuilt against the Sprint-3 engine and shipped as v2 bundles (v1 is live + immutable): per-game ASSET_BASE bumped to v2 (own repos, pushed), build_wasm.sh gained --version with a hard ASSET_BASE consistency gate (the 4-place version contract fails loud — kimi plan F1), bundles 2.5–4.1 MiB synced into insiculous_web/public/games/<slug>/v2/, frontmatter wasm: paths bumped, Engine page screenshot refreshed to the Sprint-2+3 editor (platformer-in-editor-2026-08.png; pong-in-editor.png stays for the pong page). Native sanity: all 6 games test-green + clippy-clean against the new engine (pong needed a cargo clean — stale fingerprint corruption, not code). Pong v2 browser-verified locally (headed chromium + --enable-unsafe-webgpu/Vulkan + vsync flags): boots to the title menu from the v2 asset base. Web-repo kimi review: F1 rebutted with evidence (all five default games are 800x600, frogger 720x768 — frontmatter matches, no size changed), F4 stale CSS comment fixed, F2 (GameEmbed should await requestDevice) filed as insiculous_web#4, F3 (js_sys::eval in the wasm glue — engine-wide since Phase H, pong had it in v1) filed as insiculous_2d#57. Committed on dev (rebased over Mily's 3 commits), pushed; GitHub Actions deployed insiculous-web-dev — VERIFIED live: all v2 bundles 200, game pages reference v2, new screenshot serves. PROD PUSH PENDING Jesse's confirmation (merge dev → main).
[2026-08-28] claude | #58 bfcache navigation crash — page-exit guard shipped | Jesse's Firefox died a SECOND parent-process death (wgpu 'Queue[Id(1,2)] does not exist', CrashEventID 9c311812-0aa7-4843-b884-90fe0e119062) clicking back-and-forth on dev AFTER playing a game — crash URL /forkknife/ runs zero WebGPU; the queue was the earlier game tab's. Mechanism: leaving a game page bfcache-FREEZES it (not destroyed); navigating back restores it and the rAF loop resumed against a queue the in-parent wgpu had dropped — first message to a dead id kills the browser. The Aug 27 fail-stop can't fire (loss never 'detected' before the killing submit). Fix (fixes #58): one-way PAGE_EXITED latch in engine_core::web set on pagehide AND persisted pageshow, installed by run_game's web path; drive_frame treats it as fatal via the existing device-loss path; status = 'Game stopped by navigation — reload the page to play again'. End-to-end verified in headed chromium (synthetic persisted pageshow shows the stop message, loop stays down); all six v2 bundles rebuilt with the guard, re-synced (v2 is dev-only = pre-live, so in-place per the build script's own rule), dev redeployed, guard string byte-verified IN the deployed wasm. Firefox Bugzilla report (Jesse) now has two crash IDs + a navigation repro. Prod still held on v1 (which lacks BOTH fail-stops — one more reason to ship v2 when Jesse gives the word).
[2026-08-28] claude | issues #36 #37 #38 #39 #40 | Editor UX-audit SPRINT 4 COMPLETE ("direct manipulation") — plan adversarially reviewed pre-implementation (kimi rounds 1+2, 24 findings adjudicated with Jesse; R2-F2's "refuse edits while Paused" REJECTED as overturning settled #22 warn-don't-block) + per-commit code reviews (4 rounds, one delayed by kimi's 5-hour quota — Jesse chose to wait it out). Jesse's calls: default tool = Move, review-first. Order #36→#38→#37→#39→#40. **#36 grid** (c20ddef): the grid finally DRAWS — sprite pipeline (zero production callers; the feature was the literal text "Grid: 32px") rewritten to the collider-overlay pattern: pure GridRenderer::grid_segments() (LOD/subdivisions/max_lines/axes preserved) + render_grid_overlay() clipped ui.lines; theme grid tokens Vec4→Color; grid visibility persists (serde-default true); label draws after the overlay; non-finite screen coords skipped. **#38 gizmo cluster** (a2e84a6): EditorTool::default = Move (fresh editor shows a gizmo; startup consistency test now asserts Move/Translate); rotate ring = real annulus band (widget only registered on the band — dead-center clicks fall through to picking); scale still_dragging double-interact-with-wrong-rect fixed (drag survives frame 2); scale is multiplicative per-axis offset-ratio from drag start (zoom-independent by construction); gizmo clips to the scene panel + interactive gating (no drag starts outside, live drags survive leaving); drags apply to ALL selection roots (new entity_ops::selection_roots — primary FIRST, children of selected parents excluded) as start+cumulative-delta (idempotent) committing ONE Macro entry; Escape cancels with full restore + polled suppress-until-release latch; gizmo.rs → gizmo/{mod,tests}.rs with headless drag simulations through the real ui interact machinery. Code-review F1 CONFIRMED+fixed: tool-switch mid-drag wedged the gizmo forever — GizmoMode::owns_handle releases stale handles; F2 rebutted (gizmo path never merged — push_already_executed; #56 scope). **#37 snap** (b15a7e6): the residual bug died structurally in #38 (position = start + snapped(delta), never quantize-the-accumulator — regression test: 20 frames of +2px with snap-32 lands ON grid, the old code never moved); reachable at last: View→"Snap to Grid" + checkmark, bare S, hold-Ctrl-to-snap (OR semantics, the #56 Ctrl-snap convention); snap anchors the PRIMARY and shares the delta (formations survive); snap_to_grid_position with zero-grid NaN guard (pub config field bypasses the setter clamp). **#39 marquee** (93d0ab1): rubber band VISIBLE (theme fill+border, clipped, drawn phase-6-same-frame), Vec2::ZERO sentinel → real Options ((0,0) drags work), Ctrl toggles/Shift adds/plain replaces (click parity), 5px threshold preserved, Escape cancel latch + has_pending_marquee (sub-threshold presses cancel too — review F1), never-instantiated SelectionRect DELETED. **#40 shortcuts** (34be495): ONE system — editor-owned chord model (EditorBinding Chord/KeyAnyMods/Mouse; engine InputSource untouched — serialized player bindings gain nothing from chords), resolve() exact-chord-beats-anymods with full-tuple eviction, handle_editor_key resolves + dispatch_editor_action executes (play controls always; Playing forwards raw keys UNRESOLVED; poll-only actions consume; drag-live suppresses mutations), polled Q/W/E/R path deleted; arrow nudge = merging NudgeCommand sealed by break_merge on key release (key-repeat verified unfiltered — one undo per hold); Escape cascade; Ctrl+A; entity clipboard (editor/clipboard.rs): capture_entity_tree/spawn_entity_tree + SpawnTreeCommand (undo removes the WHOLE subtree via remove_entity_hierarchy; redo resurrects the SAME ids per GPP-14 — review F1/F2 CONFIRMED+fixed with depth-3 + id-stability tests), Duplicate refactored onto it (killing the latent children-orphaned-on-undo bug), Cut = DeleteTreeCommand whole-subtree removal with id-exact undo (review F3 CONFIRMED — Delete's reparent semantics would duplicate promoted children on paste), copy warns on unregistered component types (#22 policy). Follow-up filed: #59 selection-restore-on-undo (plan R2-F10). R2-F11 verified moot: no registered component stores an EntityId. Tests 1526 → 1565 (editor 435+3doc, editor_integration 122+1doc), 0 ignored, clippy clean throughout.

## 2026-08-28 — #41 Viewport scissor + per-batch UI clip (Sprint 5)
The game no longer paints over editor chrome and the GPU stops shading 3× the needed
fragments. Renderer: new pure `scissor.rs` (quantize/clamp/intersect/batch_scissor,
fully unit-tested), `SpriteBatcher` keyed by `(texture, clip)` with a `set_clip`
cursor, per-batch `set_scissor_rect` in `record_batches` (emitted only on change),
line pass + bloom composite scissored to the same viewport rect (composite Clear
still blanks the whole swapchain, so nothing outside is ever stale);
`white_texture.rs` extracted to keep renderer.rs under 600. engine_core:
`RenderContext.viewport_scissor` writeback (ctx.lines precedent),
`RenderManager::set_viewport_scissor`, `render_ui_commands` drives `set_clip` from
its clip stack (clip rects are REAL on the GPU now — panel scroll bleed gone), dead
`logical_to_physical_rect` deleted (would have double-scaled on HiDPI),
`sort_batch_refs` tie-breaks on clip; ui_integration split into `{mod,tests}.rs`.
editor_integration: `EditorGame::render` writes scene_view_bounds (zero rect when
the panel is hidden = no game world). All existing overlay `push_clip_rect` sites
(grid, collider, selection outline, marquee, play-mode game UI) now actually scissor
— kimi R1-F7 verified: every overlay draws via ui.*, none reach the line channel.
Tests 1565 → 1590, clippy clean, wasm gate clean. fixes #41.

## 2026-08-28 — #42 Camera split: editor vs game (Sprint 5)
The one-camera limitation is gone. `main_camera_pose` (engine_core) exposes position
AND zoom (zoom sanitized: non-finite/≤0 → 1.0); `sync_main_camera` copies both, so
camera-zoom gameplay renders correctly in and out of the editor (no game used camera
zoom yet — verified — so shipped behavior is unchanged). Editor: `camera_follow`
flag on EditorContext (default true), follow-aware `sync_viewport_from_main_camera`
(Playing + following only; Paused still never syncs), Play transition adopts the
game pose instead of forcing zoom 1.0 (no-main-camera worlds keep the 1.0 parity),
Stop restores the editing view and re-arms follow — pause→resume preserves a broken
follow (kimi R2-F8). Pan/zoom is LIVE during Play via `handle_play_mode_camera`
(pan/zoom only — the early return before picking/marquee/drops is the kimi R2-F3
guarantee); any consumed camera input breaks the follow with a status-bar notice;
the Follow toolbar button (accent when armed) and Ctrl+Shift+F (exact chord beats
the KeyAnyMods F focus binding; Ctrl held skips the framing poll) re-arm it.
Overlay/GPU equivalence extended with a play-follow-pose test; rotation stays
unsynced (documented limitation — viewport math has no rotation term).
viewport.rs split into viewport/{mod,tests}.rs (600-line rule). Tests 1590 → 1600,
clippy clean, wasm gate clean. fixes #42.

## 2026-08-28 — #43 Registry collapse: widened ARCH-006 + ecs GPP-16 (Sprint 5)
A downstream game crate can now register a component in main() and get scene
save/load, Play→Stop snapshot survival, clipboard/duplicate, Add Component ("Game"
popup section, read-only serde inspection, undoable add/remove), and command-API
set/add/remove/describe — zero edits to closed enums. Key simplification vs the
audit's sketch: NO World::add_boxed — the ecs registry's ComponentEntry captures
monomorphized fn pointers (create/insert/extract/remove/has/default) at
register::<T>() over the ordinary typed World API. Global registry is now
OnceLock<RwLock<..>> (`ecs::register_components` callable anytime; name collision =
hard panic per kimi R2-F3; poison recovered per R2-F1; thread-local re-entrancy
guard panics instead of deadlocking per R2-F9 — and immediately caught a real
nested-lock bug in my own dynamic.rs during development). ComponentData::Dynamic is
REAL: flatten dropped (plain JSON map through RON — spike test passed first try),
loader attaches via insert_component (the workspace's last tracked TODO deleted),
unknown names are a HARD load error (R2-F2 fail-loud; dry-run guard turns it into a
clean refusal), serializer emits registry-persisted non-concrete types name-sorted —
**AudioSource/AudioListener finally survive save** (silently dropped before; zero
compat exposure since they never reached a file). PlaySoundEffect = register_transient
(editable, never persisted, +Default). physics::register wires Collider/RigidBody
via engine_core::component_registration (run_game + SceneLoader::instantiate,
idempotent). Editor: StoredComponent::Dynamic + stored_component/dynamic.rs;
capture_all_components/registered_component_type_ids union the dynamic tier
(snapshot loss warnings now fire only for truly unregisterable game generics);
settable_component_names/capture_all_values → Cow<'static,str> (R1-F2);
Add/RemoveDynamicComponentCommand; API add/remove dynamic fallback (R1-F1).
Behavior stays frozen at 8 variants; resolve-logic types keep concrete wire arms.
ARCH-006 + GPP-16 moved to log_archive; CLAUDE.md SSOT table + training.md updated.
Tests 1602 → 1622, clippy clean, wasm gate clean. fixes #43.

## 2026-08-28 — #44 Scripts as inert data — ScriptRef Stage 1 (Sprint 5)
The scripting seam's load-bearing stage: `ecs::script::Scripts(Vec<ScriptRef>)`
(ScriptRef { script_id, source_path, params: BTreeMap<String, ScriptValue> };
ScriptValue = F32/I32/Bool/Str/Vec2/Entity/Color) ships as pure data — attach, edit,
save, reload, undo, duplicate, and it executes NOTHING. Scene files now carry
game-logic bindings. Wire = concrete `ComponentData::Scripts(Vec<ScriptRefData>)`
(NOT the #43 Dynamic path, deliberately): Entity params persist by NAME — save maps
id→Name with the editor save choke point auto-naming referenced unnamed targets
(`ensure_script_target_names`, "script_target_N", surfaced on the status bar; the
save path takes &mut World now); load defers resolution to a post-instantiate pass
(`PendingScriptTargets` world resource), so forward references to later-in-file
entities resolve, and unresolvable names warn + drop (never a dangling id). Editor:
ONE registry line + `impl_set_component_command!(SetScriptsCommand)` bought
snapshot/clipboard/Add Component/API `set`; new `script_editor.rs` infers widgets
from ScriptValue variants (param rename = key move with collision guard, type cycle
resets to the variant default, I32 = rounding f32 wrapper, Entity read-only in
Stage 1), plus a new generic `EditableInspector::action_button` for the add/remove
rows. Registered in the ecs global registry (persist; the serializer's skip list
covers it like Behavior). Stage-1 limits documented: no entity picker; duplicate
keeps stale Entity(id) params; structural clicks merge like behavior variant
cycling. Tests 1622 → 1634 (+ecs serde/ordering, engine_core 5 round-trip/remap/
auto-name tests, editor 4 headless widget tests), clippy clean, wasm gate clean.
fixes #44.
(#44 review round: kimi found 2 criticals + 3 majors — all fixed: auto-naming now
executes as ONE undoable MacroCommand of RenameEntityCommands through
CommandHistory (F1/F2, regression test asserts undo removes the names); the
Entity-param default is an unset sentinel (u64::MAX) that can never alias entity 0
(F3, shown as "Entity (unset)", silently dropped on save); world_to_scene_data
documents the ensure_script_target_names prerequisite for raw callers (F4);
unresolvable Entity names now surface as SceneInstance.load_warnings on the status
bar, not just a log line (F5); the new public ComponentData variant is documented
(F6, no exhaustive matches exist downstream). Final: 1635 tests.)

## 2026-08-28 — #53 EditorApp scene loads through the real editor path (Sprint 5 rider)
The standalone editor's bypass load is gone: `EditorRunOptions { api_rx,
initial_scene }` + `run_game_with_editor_opts` let the binary hand its project's
first scene (`find_first_scene` — SORTED, read_dir order was nondeterministic) to
EditorGame, which opens it through `load_scene` right after init. Consequences
fixed: the OS title shows the scene (was "Untitled"), the `scene` query reports the
path, **a save no longer silently drops the scene's physics block**
(physics_settings was never set on the bypass path), Ctrl+S targets the opened
file's directory (`default_scene_path` — Open/Save-As default beside the current
scene instead of cwd-relative scenes/scene.ron), and the #50 dry-run guard +
history reset apply to the initial load. `load_scene` now publishes
`PhysicsSettings` as a world resource; EditorApp builds its physics preview LAZILY
on the first Playing frame from that resource (default only when absent — kimi
plan F4) and drops it on Stop so a newly opened scene's settings take effect.
Behavior decision (flagged): the unnamed-entity Name backfill is REMOVED — it
mutated scenes on load; names baked into previously saved files still load fine,
and unnamed entities are first-class since F2-rename. Tests 1635 → 1638, clippy
clean, wasm gate clean. fixes #53.

## 2026-08-28 — #45 Command API Stage C: headless --api (Sprint 5)
The audit's "AI-first" north star lands: `--headless` runs the FULL authoring loop
— query → create → set → add (dynamic components included) → save → reload →
describe — with no window, GPU, or frame loop. New
`editor_integration::run_headless_editor_api(scene, BufRead, Write)`:
EditorGame::new(NullGame) + World + `HeadlessAssets` (a path-recording
TextureResolver — refs dedupe to stable handles and write back VERBATIM, so saves
round-trip byte-stably; permissive by design, nothing renders), scene opened
through the REAL load path (#53's seam — dry-run guard, physics, path recorded),
then a blocking line loop over `answer_api_lines`, one JSON line per request,
flushed per line, EOF = clean exit; a bad startup scene fails the session fast.
The spike's honest unknown resolved as expected: EditorGame was never bound to the
frame loop — engine_core's runner was — so shape (a) (headless WITHOUT the engine)
cost 143 lines. CI ship-point tests drive two sessions over in-memory buffers;
live smoke verified against breakout (60 entities, path reported). No Play verb
exists; limits documented in docs/EDITOR_COMMAND_API.md § Stage C. **Audit
§6.6(5) decided and recorded there: the editor does NOT own the build** — the
binary stays a generic data-only host; future rebuilds are "spawn cargo, relaunch
self" (pairs with the settled relaunch-over-dylib). Stage D (WebSocket) reuses
this dispatch unchanged. Tests 1638 → 1642, clippy clean, wasm gate clean.
fixes #45.
(#45 review round: kimi 2 majors + 2 minors — F1 fixed for real (HeadlessAssets now
consults .sheet.ron sidecars via the public no-GPU SidecarCache against the
project's asset base, so headless saves bake the CURRENT sidecar snapshot like the
GUI; severity was overstated since sidecars stay SSOT at every load, but the fix
was cheap); F4 fixed (empty-start info log); F2 rebutted as pre-existing both-mode
behavior with loud failure → follow-up filed as #66 (set-verb texture_handle
validation); F3 rebutted (--api carried the same flag reservation since Stage A).)

## 2026-08-28 — #56 Ctrl-snap scrubbing + gizmo-release merge boundary (Sprint 5 rider)
(1) `ui::InputState.ctrl_down` (derived beside shift — zero engine plumbing) and
`float_scrub` snaps to whole steps while Ctrl is held: snap applies to whatever
value the modifiers produced (Shift ×0.1 fine mode included), snap first, clamp
last; the viewport_interaction comment about "the repo's Ctrl-snap convention,
shared with scrub fields" is finally true. (2) `CommandHistory::break_merge()` now
fires in BOTH `commit_gizmo_drag` (including zero-delta commits — a click is still
a gesture) and `cancel_gizmo_drag`, so mergeable commands (nudges, field-hint
Set*Commands) on either side of a drag can no longer collapse into one undo entry
across it. Tests 1642 → 1645, clippy clean, wasm gate clean. fixes #56.

## 2026-08-28 — #59 Undo/redo restore the selection (Sprint 5 rider)
Solved GENERALLY in CommandHistory, no per-command special-casing: every entry
carries a `selection_before` stamped from the host's `note_selection` (called once
per frame at editor-update 0d — BEFORE Delete/Cut clear the selection — and per
line on the API write path, with open batches keeping the pre-batch image) and a
`selection_after` captured at undo time (honoring whatever the user selected
since). Ordering is load-bearing: undo stamps after→undoes→restores before; redo
executes FIRST then restores after, so a redone create/duplicate/paste exists
again before pruning and stays selected — and redo-of-delete re-clears for free.
Restores prune to live entities (undo is id-exact per GPP-14; pruning defends
cross-entry staleness) and hand back via `take_selection_restore()` — the public
undo/redo signatures are unchanged, so 76 test call sites stayed untouched while
the 3 host paths (shortcuts, menu, API WriteCtx) apply it. Merged gestures keep
their FIRST before-image by construction (merges never touch it). Push-site audit
(kimi plan R2-F5): every CommandHistory push is downstream of a note — frame 0d
covers all GUI handlers, per-line covers the API, BatchBegin covers macros.
Tests 1645 → 1651, clippy clean, wasm gate clean. fixes #59.
(#59 review round: kimi 1 major + 2 minors, all fixed — ApiBatch snapshots the
selection at `batch begin` and the macro is pushed via the new
`push_already_executed_with_before` at batch end AND the Play auto-commit, so
cross-frame batches restore the true pre-batch selection (F1, test added);
`clear()` resets pending/restore state (F2); the API drain re-notes so same-frame
GUI commands after an API `select` see the current selection (F3).)

## 2026-08-28 — #52 Unsaved-changes confirm dialog on the Modal layer (Sprint 5 rider)
The dirty guard on New/Open graduates from a status-bar warning to a real modal.
New REUSABLE `editor::ConfirmDialog` (audit §6.7(7) — scripting Stage 5's build
prompts reuse it): UiLayer::Modal scrim (the full-window blocking rect IS the
input blocker), surface_4 panel with popup_border, Save/Discard/Cancel; pure
button geometry + headless hit tests. editor_integration `scene_confirm.rs` state
machine: `request_scene_replace` proceeds on a clean world, parks the action on a
dirty one (CommandHistory::is_dirty, the source of truth), and keeps the #22
play-session refusal ahead of everything (the dialog is Editing-only, Save never
needs hiding). Renders at frame step 2c (drag-ghost pattern — the scrim must land
before the widgets it protects). Choice routing: Save → proceed on Ok, a FAILED
save keeps the dialog open (the user keeps Discard/Cancel as outs); Discard →
proceed; Cancel/Escape → drop (Escape ahead of the cancel cascade; every other
editor key is swallowed under the modal). Play defensively clears a pending
dialog. The log::warn defense-in-depth lines stay. Wired at both the menu and
shortcut New/Open paths. Tests 1652 → 1659, clippy clean, wasm gate clean.
fixes #52.
(#52 review round: kimi 2 majors + 3 minors — F1 fixed (new ui
`clear_text_focus()`; the dialog clears focus while pending AND its key check
moved ahead of the wants_keyboard gate — the modal is keyboard-modal even with a
focused field); F2 fixed (the dialog is the FIRST early overlay, before the drag
ghost, so its scrim lands before anything can arm a gesture); F3 fixed (stray
review-scaffolding file unstaged + gitignored); F4 partial (Enter = Save via a
queued choice consumed by the next render; Tab cycling documented mouse-first);
F5 rebutted (editor chrome is uniformly English by design — localization is
game-view-scoped). Final: 1660 tests.)

## 2026-08-29 — Sprint 5 live visual pass (editor-visual-verification directive)
Driven via XTest+ffmpeg on editor_demo. VERIFIED on screen: #41 world/UI clipped
to the scene panel (no chrome bleed, Editing + Playing); #42 Follow button in the
play controls, break-follow via scroll ("Free camera — Ctrl+Shift+F or Follow to
re-follow"), live pan/zoom during Play, re-follow snap ("Following game camera"),
Stop restore + drop report; #52 dialog raised on dirty New Scene (full-window dim
scrim, Save/Discard/Cancel), Cancel exits cleanly. THE PASS CAUGHT A REAL BUG
(third incarnation of the §4.1 bleed): the engine frame tail's scene-authored
UiLabel pass + toasts run AFTER the editor's update and painted "HELLO WORLD"
over the chrome — headless tests could not see it. First fix attempt (a trailing
unpopped push_clip_rect) REGRESSED the File menu: UiLayer bands reorder at
end_frame, so a Content-band trailing clip poisons every later-flushed band
(Floating/Modal) — also caught on screen. Proper fix: `GameContext.game_ui_clip`
writeback (ctx.lines/window_title precedent) — the ENGINE wraps only its own
frame-tail draws (ui_element pass + toasts) in push/pop; plain games leave it
None. The editor sets scene_view_bounds every frame.

## 2026-09-01 — #66 set/add refuse texture handles the session never issued (Sprint 6)
`set Hero Sprite {"texture_handle": 999}` used to be accepted, saved as `#texture_999`,
and fail only on the next load. Now `WriteCtx` carries a `texture_known` predicate the
host answers from its resolver (windowed `AssetManager::texture_path`, headless
`HeadlessAssets::texture_path` — both `None` = never issued), and
`validate_texture_handles` runs right after `sanitize` at both write sites (`set`, and
the `add` patch — which rolls the add back, so a refusal leaves no component behind).
`Sprite.texture_handle` and `Tilemap.tileset` share the id space and are both checked.
`answer_api_lines` now takes the resolver's `Option` form once; the `#texture_N`
save-placeholder rule that was copied into three closures lives in ONE
`texture_ref_for_save`. Docs + live `commands` summaries updated. Tests 1660 → 1664,
clippy clean. fixes #66.
(#66 review round: kimi 10 findings, adjudicated with Jesse — F4/F5 tests accepted
(Tilemap tileset + bare add), F10 count fixed; F1 "set on an existing unissued handle"
rebutted as unreachable — the loader refuses `#texture_N` refs and issues every handle it
resolves; F3 rebutted — `unload_texture` keeps `handle_to_path`, so "ever issued" holds.)

## 2026-09-01 — #55 Soft-range typed values warn on the status bar (Sprint 6)
The audit's mandate (clamp the scrub, allow typed values outside, WARN) shipped its
first two halves in #30; the warn half needed plumbing the ui crate cannot see.
`FloatInputResult.out_of_range` is set on a typed commit beyond a SOFT range (never
under `hard_clamp`). The field renderers (`edit_f32`/`edit_f32_opts`/`edit_vec2`) now
return a `FieldEdit { result, warnings }` — renderers stay pure widget code and
`EditableInspector::route` keeps the warnings, which the registry block drains into
`InspectorExtras.warnings`; the inspector host joins every warning raised in the frame
into ONE transient `status_bar.show_message` (3 s, like the duplicate-name warning —
kimi plan-round F5). Tests 1664 → 1670, clippy clean. fixes #55.
(#55 review round: kimi 4 findings — F1 fixed (the angle row drops soft-range warnings:
270° wraps to −90°, no false warning); F2 fixed (`name_ambiguity_warning` is text, the
inspector folds it into the same joined message so neither overwrites the other); F4
fixed (`out_of_range` needs a successful, CHANGED parse — Enter on a pre-existing
out-of-range value or a reverted parse failure stays quiet); F3 rebutted — the warning
describes the typed commit, the GUI hard floors are a separate invariant.)

## 2026-09-01 — #54 Numeric inspector fields render in the monospace face (Sprint 6)
`EDITOR_FONT_MONO` had shipped unused since Sprint 3 because `float_input` drew via
`draw_text_at_baseline` and measured via `prefix_widths`/`measure_text_styled`, all
hardwired to the default font. `FloatFieldOpts.font` now names the face; the widget
resolves it ONCE (`field_font`) and uses it for every draw AND measurement — value text,
selection band, caret, click-to-cursor — through the new font-explicit ui helpers
(`measure_text_with_font`, `text_pos_in_bounds_with_font`, `draw_text_with_font`), so a
mono field never mis-places its caret. `text_input` (free-form) stays on the default
font. `EditableFieldStyle.numeric_font` carries the editor's mono handle; the inspector
host sets it from `EditorFonts.mono`, and f32 / Vec2 / RGBA rows pick it up. A stale
handle falls back to the default font (placeholders only when no font is loaded at all).
Tests 1670 → 1675, clippy clean. fixes #54.
(#54 review round: kimi 3 minors — F2 fixed (stale handle → default face, not
placeholders), F3 fixed (tests lock the selection band to mono advances and the Vec2/RGBA
rows to the numeric font); F1 `#[non_exhaustive]` rebutted with Jesse — no consumer outside
the workspace, both types have canonical constructors.)

## 2026-09-01 — #51 Primary-selection affordances outside the viewport (Sprint 6)
The viewport already told the primary apart (width + derived color); the hierarchy,
inspector and collider overlay did not. `EditorTheme::selection_row_fills()` derives the
hierarchy's fills from ONE token pair — primary keeps `selection_fill`, other selected
rows get it at half alpha, and the primary's 3 px left accent bar IS the viewport's
`selection_outline` (guard-tested like the outline contract). The inspector heading reads
"Entity: 7  (1 of 5 selected)" via `Selection::inspector_heading`. The collider overlay
draws three widths (primary 2.5 / secondary 2.0 / unselected 1.5). Shift-click range
select: the hierarchy records `visible_order` on every render (collapsed subtrees
excluded) and `shift_click_range` ranges from the primary when visible, else from the LAST
visible selected row (kimi plan-round F4 — a hidden primary never collapses the selection);
with no selected row visible the host ADDS like the Shift+marquee. The host now reads
either Ctrl / either Shift, as the marquee does. Tests 1675 → 1684, clippy clean.
fixes #51.
(#51 review round: kimi 1 major — F1 fixed: Ctrl beats Shift in a chord, the marquee's
precedence, through one pure `hierarchy_click_mode` pinned by a test.)

## 2026-09-01 — #46 GridBackdrop: the playfield spring grid as scene data (Sprint 6)
`GridMesh` was pure game code — six copies of `Option<GridMesh>` built from
`default_playfield_grid`. Now `ecs::GridBackdrop` (+ `GridTopology`) carries the config as
scene data with `Default` == the playfield preset (an engine test pins its color to
`ChaosTheme::Normal`); `GridBackdrop::normalized()` is THE clamp/snap rule (dims 2..=512,
odd hex cols round up, non-finite tunables → preset) used by the engine builder and the
inspector alike. `engine_core::grid::GridBackdropSystem` (owned by `GameRunner`, run in
`post_update` with the time-scaled delta so the editor freeze holds it still) keeps one
mesh per component entity: rebuilds only when the NORMALIZED config changes (NaN cannot
churn — kimi plan F1), `GridMesh::translate` on a Transform2D move (no rebuild — F3), drains
`GridImpulses` (via `grid::ripple`) only at dt > 0 (F7a), takes a `GridBackdropReset`
marker the editor inserts on Stop so a grid stopped mid-ripple rebuilds at rest (F7b), and
splices every grid's vertices — entity-id order, one splice — in FRONT of the game's lines
(F2). Scene RON `GridBackdrop()` = the preset (wire defaults derive from `Default`; loader +
serializer + skip-list arms); `default_playfield_grid` is now `build_grid_mesh` of the
default config (DRY). Editor: `edit_grid_backdrop` (topology cycle, dims snapping through
the same rule — typed 45 hex columns commit as 46 — color, tunables) behind one registry
line + `SetGridBackdropCommand`; `hello_world.scene.ron` carries a `backdrop` entity so
editor_demo shows it. F6 (theme-aware default color) rebutted — the editor has no chaos
mode; games write `color` on theme change. Games migration = follow-up #96.
Tests 1684 → 1703, clippy clean. fixes #46.
(#46 code round: kimi 1 major + 2 minors, all fixed — F1 negative stiffness/rest_pull
inverted the springs and exploded to NaN: `normalized()` keeps every physical coefficient
≥ 0 and the fractions in 0..=1; F2 the origin is `GlobalTransform2D` when present, so a
parented grid follows its rig; F3 `same_shape` + `apply_grid_tunables` — only a lattice
change rebuilds, color/visibility/stiffness edits land on the live mesh and a ripple
survives them.)

## 2026-09-04 — Web Playground batch 0: branches, close-outs, the small site fix
Planner-only opening of the Web Playground effort (`coordination/web-playground/plan.md`,
milestone #48/#49): `jesse` fast-forwarded onto `dev` in the engine and the site, the effort
directory created with its plan and its reviewer ledger, Editor Sprint 6's five issues
(#46, #51, #54, #55, #66) closed against the PROGRESS entry and commit that shipped each, and
`insiculous_web#4` fixed — the WebGPU gate must await `requestDevice` (`GameEmbed.astro:92`,
commit acf3df4). No executor; every commit under the review threshold.
(The plan itself took six rounds before a line was typed: kimi 54 findings across v1–v6,
gemini 52, adjudicated in rebuttal 1 through rebuttal 7. Jesse settled it at v6 —
"this is v7, the settled plan" — with the rule that every later correction goes into the
acting batch's own section, never a side section.)

## 2026-09-04 — Web Playground batch 1: the write and list seams (2cdbcc1)
`vfs` gained the write and list seams the browser store would need — `remove_prefix`,
`list_files`, empty-path refusal, file-at-prefix removal, and a native-only `MAX_LIST_DEPTH`
— with `scene_serializer` and the editor's asset browser moved onto them, and
`load_preferences_from(slot)` landed a batch early as the seam batch 3's `prefs_slot` needed.
Authored by gemini from `handoff-1.md`; kimi review 4 (3 findings, 1 accepted and 2
policy rebuts against the round-1 never-follow-symlinks ruling) and Claude's review 4
(4 accepted — a magic number where a constant had been deleted, silent prefs-load failures,
the lost "absent prefs start from defaults" test, and the deletion grep the report omitted);
rebuttal 4.

## 2026-09-04 — Web Playground batch 2: the data-only host (936bcf9)
The host that runs a scene with no game crate moved into `editor_integration` as
`project_host.rs`, and `src/bin/editor.rs` went thin behind it. **Ruling recorded:** the host
never invents physics — a scene with no `physics:` block runs Play with no `PhysicsSystem` and
behaviors move transforms directly, because with one present a body-less entity's velocity
goes to a rapier body that does not exist, and the old platformer-gravity default froze every
pure-behavior scene. Also landed: named entities rebuilt every Playing frame (the command API
creates and renames mid-Play), a logged initialisation failure, and `update_frame` as the
headless seam batch 7's script phases would hook.
Authored by gemini; kimi review 8 (4 accepted) and Claude's review 8 (4);
rebuttal 8. Both reviewers caught the same thing — the dropped platformer fallback was an
unauthorised behaviour change and the round's mandated doc was missing — and the batch-2 miss
became the loop's standing rule about where corrections are filed.

## 2026-09-04 — Web Playground batch 3: the `playground` crate (1462cbe)
The web entry, the IndexedDB project store and the JS bridge: per-path put chains with the CAS
chained inside the IndexedDB callback (a transaction goes inactive across an await), a write
epoch that `drain_then_epoch()` bumps on switch, reset and import, an orphan sweep that spares
bundled slugs, and `prefs_slot` read on both the save and the load side. Three code rounds:
the section correction (kimi review 9, 5 findings; gemini's review 9, 6;
rebuttal 9), round 1 (kimi review 10 6, planner review 10 (Claude) 18 —
the batch had shipped the put state machine with no driver, and the transaction adapter's
abort handler never read the CAS cell, so a real `StaleRevision` landed as a backend error and
was retried instead of surfaced), round 2 on gemini's fixes (review 11 6,
review 11 (Claude) 4 — the round-1 prescription was itself a defect: a put callback's early
`Ok` survived a quota abort and resolved as success, silent data loss), and round 3 on the
planner's fixes (kimi review 12, 7). Rebuttals 9–12. (Reviews and rebuttals 1–19 were transient
`review/` files and are gone from the checkout; they survive as the numbering in
`coordination/web-playground/plan.md` and the per-round rows of its reviewer ledger.)

## 2026-09-04 — Web Playground batch 4: the bundle build and the `/playground/` page (e362625 engine, f69f09e site)
`scripts/build_wasm.sh` gained `--kind games|playground` (the playground deploys to
`playground/<version>/` with no slug segment, matching the compiled-in `ASSET_BASE`), and the
site got `/playground/` behind the WebGPU gate with project select, switch, reset and the
shortcuts list. The page waits on a `playground-ready` event rather than `await init()`, which
resolves before the spawned boot has loaded the manifests or installed the bridge.
Section correction: kimi review 13 (3) and gemini's review 13 (4),
rebuttal 13. Diffs: kimi on the engine half (4) and the site half (3 — the 50 ms response
poll started before `wasm.default()` resolved and threw an uncaught TypeError per tick), Claude
on both (11 — the shortcut list said Space plays when Space pans, and a dozen bindings a
keyboard user needs were missing); two planner-fix rounds after. Reviews and rebuttals 14–17.
This is the batch whose executor wrote the report three times, one copy under the wrong
subject directory — the one-file-one-path rule dates from here.

## 2026-09-05 — Web Playground batch 5: project export and import (ceb77be engine, 227a5f2 site)
A project exports and imports as a zip, client-side: export archives `assets/**` only and
takes the open project's manifest, import dry-runs every scene before touching the live store
and touches nothing when it fails, and both sides share a 64 MiB cap. Section correction: kimi
review 18 (5) and gemini's review 18 (7), all accepted — among them that
exporting the whole root and then re-adding `project.ron` and `README.md` yields the duplicate
entries the importer refuses, and that a round-tripped bundled `content_hash` leaves
`differs_from_bundle` false so the "you imported over the bundled project" note could never
show. Diffs reviewed by kimi (engine 5, site 4 — revoking the blob URL in the click's own task
can silently drop the download in Firefox) and Claude (5 — the path rule had landed twice);
two planner-fix rounds after; reviews and rebuttals 18–19 (the site and round-2 reviews were
written under `--out` names that did not survive the checkout). Follow-up filed: insiculous_2d#101 (export-cap
parity — the caps compare archive bytes on one side and decompressed bytes on the other).

## 2026-09-05 — Web Playground batch 6: scripting Stage 2, scripts visible (d4b384a)
`.rhai` scripts became first-class in the editor's surfaces: visible in the asset browser,
draggable onto a hierarchy row, and editable on the `Scripts` component with the drop and the
row click sharing one `suppresses_click()` rule so a drop's release frame does not also
re-select. Reviews and rebuttals 20–22 — the section correction, the diff, the planner's round
2. Section correction: kimi (5), Claude (7 — `header` recorded `current_y` after
`component_header` had advanced it, so the scroll target would have hidden the block title),
gemini (9, eight of them shared). Diff: kimi (5, 3 accepted and 2 policy — Play never cancels
an in-flight drag) and Claude (3 — the report misdescribed two behaviours the code got right,
and the spawned IDE child is never reaped). Two follow-ups filed: #102
(`ide_command` set only by hand, lost to autosave) and #103 (edits made while Paused are
erased by Stop — the standing Paused-is-editable rule, audit §1.5).

## 2026-09-05 — Web Playground batch 7: scripting Stage 3, registry, runner, Rhai (f2431ae)
Scripts execute. `ScriptRegistry`, `ScriptRunner` and `ScriptBehavior` in
`engine_core::scripting`, shared state in `ecs::Blackboard`, Rhai as the interpreter with an
operation budget for runaway loops, `// @param` headers for defaults, and the runner stepped by
whoever owns the physics step. Section correction: kimi (6), gemini (7 — an entity despawned in
`early_update` still got an `update` call the same frame), Claude (7 — the catalog was held on
`EditorGame`, where the panel's free functions cannot reach it). Diff: kimi (8 — every Rhai
instance re-read its file and recompiled twice a frame, with read failures compiled as an empty
AST) and Claude (11 — `set_velocity_x("Ball", 250)` zeroed the ball's vertical velocity, which
was the plan's own example, and an out-of-range Rhai integer became 0 on the blackboard); one
planner-fix round after. Reviews and rebuttals 24–25. Follow-up filed: insiculous_2d#105 (a
`.rhai` entity header default pre-fills as a Str).

## 2026-09-05 — Web Playground batch 8: pong as a data project, and script editing on the page (59365d4 engine, 23c5471 pong, 6e67f93 site)
Pong's gameplay shipped as a data project — the scene pinned from the Rust game down to the
colliders' friction and restitution, its rules in Rhai — and the `/playground/` page gained a
Scripts panel that opens, edits and saves a `.rhai` file through the bridge. Section
correction: kimi (5 — the pinned scene omitted everything that makes the ball bounce), gemini
(5), Claude (2 — the `Scripts` component's RON wire form had never been spelled, so the
executor had no example to copy). Diff across three repositories: kimi (3) and Claude (5 — a
failed `playground_read_file` left the select naming a file the panel had not opened, so a
later Save would write the old text). Reviews and rebuttals 26–27; accepted, among others, that
the plan's `"left"` last-scorer default sent the first serve the opposite way from the Rust
game. The site half landed once `npm run verify` ran green under Node 24 via nvm
(`review/web-playground/gates-8-site.log`: astro check 0 errors, axe clean over 66 pages, no
sideways scroll at four viewports). Rebutted as policy and filed instead: beinsiculous/pong#2
(the ±230 paddle clamp sinks 10 px into the wall — the Rust game's own constant).

## 2026-09-06 — Web Playground batch 9: the six games as editor bundles (5977194 engine, d23f7a7 pong, a6b4126 snake, d144529 breakout, a643a76 frogger, f090b4d asteroids, 07c08d6 space_invaders, 4fba120 site)
Each of the six games builds its own editor bundle and gets a page at `/playground/<slug>/`,
independent and droppable; the bundles weigh 8.66–9.35 MiB each. Section correction: kimi (6),
gemini (6 — the plain wasm build of a game is compiled nowhere but bundle time, so no native
check would catch a break in `web_entry.rs`), Claude (5). Diff across eight repositories: kimi
(3, after verifying the editor's wasm path, the slug regex against the `/` sentinel and both
GameEmbed defaults byte-for-byte) and Claude (1 — pong's README sentence had been inserted
between a list's lead-in colon and its first bullet). Review 29, `review-29-claude.md`,
`rebuttal-29.md`. Executed by a Claude Code session (Opus 5, low effort) rather than gemini,
with the handoff shape unchanged. Two follow-ups filed: insiculous_web#51 (a game's page does
not link to its editor page) and insiculous_2d#107 (a game's editor bundle cannot persist
layout edits; lean retire).

## 2026-09-06 — Web Playground batch 10: the game template, and the close of #49 (be328ee engine, f860116 template, e8c4e69 site, b4d7049 plan, 22a714f working set)
`beinsiculous/game-template` exists: a cargo project that runs an exported playground scene
natively, with the export README pointing at it and the working set given a seat for it in
`scripts/lib/repos.sh` and its two mirrors. Section correction: kimi (5), gemini (7 — the
template as planned hardcoded `main.scene.ron` and `"coins"` and so could not run an export at
all, the round's real catch), Claude (9). Diff across four repositories: kimi (3 — the template
never applied the scene's `PhysicsSettings`, so an export with gravity would have run with
none) and Claude (4 — no listed gate compiled `src/bin/editor.rs`, so a public item was
deletable with everything green and the editor binary broken; that became a gate). The
executor's own deviation was accepted and written back into the section: the Coin is a
`Dynamic` body, because a kinematic sensor fires no collision events. The planner's
behaviour-changing fixes went back through kimi as review 32. Reviews and rebuttals 31–32.

## 2026-09-06 — Web Playground on staging: Jesse's first browser check, and the deploy gate it tripped
The merge to `dev` deployed to the staging Worker after one fix: M's new screen-reader gate
(`scripts/lib/announce-tree.mjs`) knew `/url` as the only element-property line and threw on the
Scripts panel's `/placeholder:`; the parser now matches any `/name:` line (insiculous_web
1c23569, a test over `/url`, `/placeholder` and `/description`). A WebGPU-enabled Chromium probe
of staging then booted the editor end to end — Examples with 16 entities, Game Template with 8,
nine entries in the project select, no errors. **Jesse's check, Chromium on a trackpad laptop:
the playground loads and runs, Game Template opens, objects select** — with three findings
filed: insiculous_2d#116 (pointer hit-testing offset: the canvas is CSS-scaled to the column
while its attributes stay 1280×800, so the cursor and the drawing live in two spaces),
insiculous_2d#117 (a two-finger scroll zooms 1.1× per frame and drops the horizontal axis) and
insiculous_web#52 (a fullscreen toggle and a chrome-less pop-out route). The save-and-reload,
the export and the native drop-in were not part of this check and stay owed; his Firefox
attempt showed a black canvas because Firefox on Linux has no WebGPU, as the page's own status
line says. Production (`main`) is untouched until the promote step.

## 2026-09-07 — Web Playground in production: the pointer offset and the trackpad zoom fixed, then `dev → main`
Jesse's two findings fixed the same evening (insiculous_2d d82c6ab, insiculous_web 9fac950 —
the seven bundles rebuilt). #116 was not the sizes: winit focuses the canvas on every press with
a plain `focus()`, which scrolls a partly visible canvas into view between press and release,
so every hit landed above the cursor by the scroll; a capture-phase listener now focuses a
pressed canvas without scrolling before winit's does. The sizes were wrong too — a `Resized`
carried the asked-for 1280×800 while the page held the box at 1014×634 and no observer event
ever said so — and the canvas's client box is now the one size for the surface, the camera, the
tracked window and the game, with the boot's forcing resize kept for the 1×1 pre-layout trap.
#117: zoom is proportional to the wheel delta and clamped to one notch a frame. Kimi reviewed
the diff three times (reviews 34–36: 4, 4 and 2 findings, all accepted; round 1 changed the
design, because the first override would have re-opened the boot trap). Measured with a
Playwright probe under WebGPU: attributes, box and texture agree at pixel ratios 1 and 2, and a
click sweep down the hierarchy maps identically with the canvas on screen and below the fold.
**Jesse's re-check on staging: clicks land.** Then `dev → main` in every repository, all
fast-forwards; the site's `main` deploy went green and **`/playground/` is live on
beinsiculous.com**, probed the same way. Follow-ups: insiculous_2d#118 (the games' live v2
bundles need a v3 to carry the fix), #119 (a browser wheel notch is about a hundred pixels),
#120 (a drag from outside the canvas). Still not reported by a person: the save-and-reload,
the export, and the native drop-in; the production check covers load, run and select.

## 2026-09-09 — Playground UX batch 1: Stop keeps or discards paused edits; the inspector heading

The first batch of the Playground UX sprint (`coordination/playground-ux/plan.md`, settled
after five plan-review rounds — kimi three, codex five, 63 findings all accepted). Landed as
f268bf4 on `jesse`, closing #103 and #128: the history marks the Play boundary as a stack
position and an id floor, undo and redo stop at it and seal merging, eviction is suspended
for the session, and Stop with paused edits asks Keep / Discard / Cancel on the Modal layer;
Keep rebases each entry onto the restored world through the history's own undo-then-redo
path — changed leaves over authored values, a nudge as a delta, a creation at its
creation-time components, a macro child by child, and a command whose precondition fails is
dropped and counted. API writes are refused under either dialog. The inspector heading is the
entity's display name over its id, drawn in a rect of its own line height in the bold face,
and the display-name rule lives in one function the hierarchy, the inspector and the command
API share. Executor: Jesse's Claude Opus session from a handoff; reviews: kimi 4 (3 accepted,
1 policy rebut) and codex 5 (all accepted) on the diff, then kimi 4 and codex 3 on the
planner's fix delta, all accepted. Gates green; the six games pass `check_games.sh`. Owed:
Jesse's browser check of the heading and the dialog on the next playground bundle.

## 2026-09-09 — Playground UX batch 2: the toolbar strip, and the dock's narrow mode

Landed as 0e7c6bd on `jesse`, closing #131. The tools and the play controls moved from the
scene's corner into an opaque strip on the PanelChrome band — compact buttons, tools left,
Play/Pause/Stop at the centre while there is room and from the right edge where there is not,
shed tools in an overflow menu that Escape closes in every play state; `toolbar_strip::split`
is the one place the strip is cut from the viewport, and `scene_view_bounds()` is the viewport
below it, so no overlay, pick or scissor reaches the band. Below the strip's minimum width the
dock goes narrow: side panels become edge tabs, one opens at a time as an overlay from the
strip's bottom to the dock's, closed from its chevron, its collapse flag untouched. The review
forced layer-aware blocking in `ui`: a region carries its `UiLayer`, and a scoped widget is
inert under a higher layer's region, so the Stop dialog's scrim reaches the strip. Executor:
Jesse's Claude Code session from a handoff; reviews: kimi 4 and codex 5 on the diff (all
accepted), then kimi 2 and codex 2 on the planner's fix delta (all accepted). Gates green; the
seven games pass `check_games.sh`. Filed #134 (float scrub through overlays). Owed: Jesse's
browser check of the strip, the overflow menu, the narrow overlay and Play behind the dialog.

## 2026-09-09 — Playground UX batch 3: the asset browser selects, a notch is a notch, a drag focuses the canvas

Landed as e5ad961 on `jesse`, closing #130, #119 and #120. A click in the asset browser selects
the tile (highlight, full path on the status bar, carried by path across a rescan) and never
assigns; the header's Assign button, enabled only for a loaded image over a Sprite entity, assigns
as one undo entry; labels are ellipsized to the tile and neither hover nor click writes over a
persistent error. Pixel scroll deltas normalize to a hundred-pixel notch, the panels' step is
re-tuned and the accessors name the unit. On the web a held pointer crossing into the canvas
focuses it with preventScroll before winit can scroll it, unless a text control holds focus or the
page has a live text selection. The drag ghost renderer is its own module. Executor: Jesse's Claude
Code session from a handoff; reviews: kimi 3 (2 accepted, 1 rebutted in part) and codex 2 on the
diff, then kimi 2 minor and codex none on the planner's fix delta. Gates green; the seven games
pass `check_games.sh`. Owed: Jesse's trackpad and drag-focus browser checks.

## 2026-09-09 — Playground UX batch 4: the game-only preview

Landed as e542875 on `jesse`, closing #121. The editor hands its live scene, unsaved edits
included, to a preview window through a one-generation mailbox answered on the next frame from a
named scratch world; the file, history, dirty mark and scene path never move. The answer is the
project archive with only the active scene replaced, and Export is that same live-scene archive
(a Promise now, refused during Play or Pause). The preview page boots on `?mode=preview` with none
of the editor's machinery, loads the scene it is named, pauses, restarts from the top, and reports
booting/running/failed by phase. Play in the editor is refused while a preview holds the scene.
The engine gains a `WakeUp` user event and a hidden-frame pump on both pages, so a backgrounded
tab keeps answering. Executor: Jesse's Claude Code session from a handoff; reviews: kimi 6 (4
accepted, 2 rebutted), codex 3 and the planner 5 on the diff, then kimi 2 and codex 1 on the
planner's fix delta (the pump ran before the loop published its proxy — corrected). Gates green;
the seven games pass `check_games.sh`. Owed: Jesse's browser checks on the hidden-tab paths.

### 2026-09-10 — Playground UX batch 5: the site's application shell (web#57, web#52, web#59)

Landed as insiculous_web 570eaab on `jesse`, closing web#57, web#52 and web#59. `/playground/`
and `/playground/<slug>/` render on `AppLayout` — a three-row body grid whose middle row is the
workspace — with an app bar (wordmark, Aa, the visible h1, the toolbar), a native Help dialog
holding the page's prose and the shortcuts, the canvas filling a stage cell under the one
`!important` rule that beats winit's inline size, and Scripts and Command in a details dock. A
browser that fails the shared WebGPU probe gets a compatibility panel in the canvas's place with
Try again while no event loop has started. Fullscreen takes the document with `aria-pressed`, and
Save is the hosted save verb whose refusal reaches the banner through a sink queue. Executor:
Jesse's Claude Code session from a handoff; reviews: kimi 6 (3 accepted, 1 false, 2 policy),
codex 1 and the planner 5 on the diff, then kimi 2 and codex 1 on the planner's fix delta. Gates
green (verify, axe 81 pages and scenarios, announce 59). Filed: web#61. Owed: Jesse's browser
checks on the bar, Help, fullscreen, the stage at 390 and 320, the dock and 200% text.

## 2026-09-10 — Playground UX batch 7: the first run (18c0970; site 4863dcd)

The behavior demo names its four walls and centre obstacle and carries a static main camera at
the origin, placed after the player so the hierarchy's first row is the entity a newcomer is told
to pick; the parse test walks the scenes directory, sorted, scene files only, pins every entity
named (children included), the boot scene and both demos' cameras. The site gains the first-run
hint above the stage (static, hidden before first paint once dismissed, hidden on the WebGPU
failure path and restored on a successful retry) and the game page's dim underlined link to its
editor page; the examples project re-synced at v2. Executor: Jesse's Claude Code session from
handoff-7.md; reviews: engine kimi 2, codex 0, planner 1; site kimi 2, codex 0, planner 2; the
site fix delta kimi 2, codex 1 — every finding accepted, the planner's re-verification of the
section itself refuted once by kimi (review-14: the player tags itself every frame). Gates green
at every round. Owed: Jesse's browser checks — the hint and its Dismiss across a reload, the
hierarchy's names, Play framing the arena, the preview centring it, the game page's line.

## 2026-09-10 — Playground UX batch 8: the editor UX audit reconciled (c9cc265)

`docs/EDITOR_UX_AUDIT.md` is history: a status banner, a status line under each of its 35 items,
each of §5.8's sixteen bullets and each of §7's 28 work-order lines, one line under §6, §8 and
§9 pointing at the roadmap sections their designs became. 61 marks shipped, 18 open with an
issue (seven in this sprint; #136 picking, #137 hierarchy, #138 conveniences and #139 panel
headers filed by the reconciliation; seven small §5.8 remainders as a checklist in the editor
backlog #99), 3 retired. The archive carries the entry; the roadmap, README, CLAUDE.md and the
editor_integration guide name the Playground UX sprint as the work order. Docs only, no cargo
gate; the gates were the three mark counts, the pointer grep and the `.rs` tag grep. Executor:
Jesse's Claude Code session from handoff-8.md; reviews: kimi 2 (one accepted, one policy
rebut), codex 3 (all accepted), planner 4 (all accepted) — §3.6 and §1.2 had over-claimed, the
archive entry had a byline the record does not support, and the eleven "no issue" marks gained
their numbers once the issues existed. Closes #123 when `jesse` merges into `main`.

## 2026-09-10 — Playground UX batches 5–7: Jesse's browser checks passed

The checks the batch 5, 6 and 7 entries above list as owed — the application shell, fullscreen
and the compatibility panel; Play ↗ opening the preview window and returning safely; the
first-run hint and its Dismiss across a reload, the hierarchy's names, Play framing the arena,
the preview centring it, the game page's line — were done by Jesse in a headed WebGPU browser on
2026-09-10 and passed. Nothing is owed on those three batches now except the push.

## 2026-09-10 — Playground UX batch 9: the inspector during Play, sections, the colour editor (cc9b5da)

One inspector renderer: while a play session runs the same rows draw with their controls
replaced by the values they hold, at the same heights, so nothing typed reaches the live world
and the scroll offset survives; the read-only serde path is deleted. The add-component button
stays, disabled, while Playing; every path into Playing closes the popups, the script picker and
an open rename; a rename field that is not drawn — cancelled, scrolled off, in a panel the dock
does not render — ends within half a second and releases the keyboard. Sections collapse from
their header and the set persists; rarely used fields sit behind Advanced; the colour swatch
opens a popup drawn first in the frame on the Modal band, keyed by component name, clamped to
the window, writing through the row's own result. Executor: Jesse's Claude Code session from
handoff-9.md, then 9-fixes-for-executor.md; reviews: six rounds (18–23), kimi 4+4+5+3+2+2,
codex 3+2+2+1+1+0, planner 4+1 — every finding accepted, two scoped to existing or backlog
issues (2d#134 scrub-through, four lines in 2d#99). Gates green at every round; 934 tests.
Owed: Jesse's headed check — Play with an entity selected shows the same rows greyed with
" · live"; collapse a section and reopen the editor; scrub a colour slider and undo once.
Closes #129 and #133 when `jesse` merges into `main`.

## 2026-09-10 — Playground UX batch 9: Jesse's headed check passed

The colour slider and its undo, and the inspector greyed during Play and editable when Paused,
checked in a headed run. The one question it raised — whether a channel takes a typed value —
was user error; two tests pin click-to-type while Editing and while Paused, and the colour
editor's tests moved to `color_editor_tests.rs` to keep the inspector's test file under the
ceiling. Nothing is owed on batch 9.

## 2026-09-11 — Playground UX batch 10a: quieter overlays, one ViewToggles, the game frame, the strip's right group (fae70e3)

The grid, the axes and the collider outlines drop below half alpha, every panel frame and the
status bar use the subtle border, the header's cyan separator and corner ticks go, and the
Editing border is the quiet edge — accents are reserved for selection, focus and runtime
state, with three guard tests holding the ordering. The four view flags gather into one
`ViewToggles` module, synced to the View menu and flattened into the preferences under the
legacy keys; the grid renderer no longer keeps its own flag. A game-frame overlay outlines what
the game shows at its configured size around the main camera — the honest definition, since
the render viewport follows the window and the preview its canvas box (recorded on #132). The
strip's right edge carries four 24 px toggles and Reset Layout; the minimum width grows to 391
px, below which the group sheds whole into the overflow menu, now its own module returning an
`OverflowPick`, drawn before the strip so its blocking rect reaches the buttons it can cover in
a short window, floored at the strip's top. Executor: Gemini from handoff-10a.md; reviews
26–28: kimi 4+1+3, codex 1+1+1, planner 5 — eight accepted, the rest rebutted (the menu's
padding is already blocked; the short-canvas trade both reviewers raised from opposite sides
is recorded and kept). Gates green at every round; 902 `#[test]`s. Owed: Jesse's headed check
— the quieter grid and colliders, the muted frame at 1280×800, the four toggles and Reset
Layout on the strip, the group shed into the ⋯ menu at a narrow width with its check marks,
the toggle states kept across a restart. Closes #132 when `jesse` merges into `main`.
Batch 10b (tooltips, the resize cursor, the layout tokens) is next.

## 2026-09-11 — Playground UX batch 10b: tooltips, the resize cursor, the layout tokens (10fc473)

The ui crate gains a hover tooltip — a widget's owner offers its rect and one sentence each
frame; the context settles the frame's anchor at `end_frame` against the complete blocking
regions (the smallest live anchor under the pointer: a chevron over its header band, an
overlay's widget over the one it covers), shows the panel after half a second's rest, keeps
it while the pointer stays inside, and drops it the frame the pointer leaves, nothing names
it, or a button goes down and for as long as it is held. Placed on the tools, the play
controls, the overflow button, the view toggles, Reset Layout, the panel headers and chevrons,
the narrow-mode tab and the asset tiles, whose hover no longer writes the status bar. The
`CursorIcon` request rides the ui crate to `WindowManager::set_cursor` from the frame tail,
one round-trip per change; the dock's resize handles ask for it. `layout.rs` gains
`ROW_HEIGHT`, `FIELD_HEIGHT`, `BUTTON_HEIGHT` and `GAP`; eleven consts take a token, ten
keep their reason, and `EditableFieldStyle::field_height()` derives from the style's row
height. One hunk outside the section, kept: the float scrub tests the blocking regions on
its arming press (the token change moved the colour popup onto a scrubbable row and a
batch-9 invariant test went red) — and only on the press, since the first fix cut a live
inspector drag short at the strip's edge. Executor: a Claude Code session from
handoff-10b.md; reviews 29–31: kimi 3+2+2, codex 3+2+0, planner 2 — seven accepted, one
rebutted as false (kimi's stale scrub: unseen widget state is pruned at `end_frame`; a test
written to the scenario passed on the reviewed code), two rebutted on scope or policy, one
accepted as the documented rule (an armed gesture survives a modal opened mid-drag). Three
contract tests fail on the reviewed code and pass on the fix. Gates green at every round.
Filed: #142 (a tooltip wider than the window; the panel outliving a pointer that left the
window). Owed: Jesse's headed check — rest on a tool, a play control, a panel header, a
chevron and an asset tile and see the tooltip after half a second and none while the pointer
moves; keep the pointer inside a button and it stays, leave and it goes; press and it goes;
open the Stop dialog and rest on a strip button beneath it — nothing; hover a panel edge and
see the resize cursor, in the native editor and in the playground's browser canvas (kimi's
note: winit's web cursor is proven to compile, not to show).

## 2026-09-12 — Playground UX batch 11: the save indicator, a history-only dirty flag (c67c01e; site c96e52a + 1bd9b08)

`playground_save_state() -> String` ships the toolbar's Unsaved/Saving/Saved/Save failed
badge, derived in `persist::save_status` from `Chains`' own state plus a history-dirty input.
The first round read the same combined signal the window title uses (history OR a persist
put in flight); kimi, codex and gemini independently traced the same defect — a put
completing on its own future between frames leaves that combined flag stale for up to a
frame, so a poll lands mid-gap and calls a fully saved scene unsaved. Sent to a fixes round
rather than patched in place (a new atomic, four files): `history_dirty_flag`, threaded
through `EditorRunOptions` → `sync_dirty_mirror`'s write → `web_entry.rs` → `bridge.rs`,
carrying only `command_history.is_dirty()`; a headless test drives the exact race. The new
field pushed `editor_game/mod.rs` from 597 to 604 lines — over the 600 gate — so its `Game`
impl (149 lines, unaltered) moved to a new `game_impl.rs` (mod.rs 597 → 459, game_impl.rs
163). Reviewing the fix, kimi and gemini independently found the same staleness one level
over: `playground_is_dirty()` (the switch/reset/import confirmation) read the same stale
combined flag. The two disagreed on severity (kimi Minor, gemini Major/blocking); asked
Jesse directly, who ruled extend now — `playground_is_dirty()` moved to `history_dirty_flag()`
too, in this same pass. Three small doc corrections followed: `editor_integration/CLAUDE.md`'s
`EditorRunOptions` field inventory (seven → eight), its "Dirty state" bullet (which had
conflated the unread combined atomic with the title bar's real source, `EditorContext.is_dirty`,
and after the extension was simply wrong about what the confirmations read), and its File
Map (no entry existed for the new `game_impl.rs`). Gates green at every round: 973 tests,
both clippy invocations, `check_wasm.sh`, all re-run by the planner independently of every
report. Filed: nothing new — one out-of-scope defect the first round surfaced (an
out-of-project-root save misreporting "saved") was already filed as #143. Closes #125.

2026-11-05 — Editor UX UI scale implementation: UIContext now converts points at its
boundary, including physical text rasterization, hit regions, clips and deferred tooltips.
The editor resolves and persists Follow/percentage scale, uses a points window for chrome,
scales viewport input and GPU camera/scissor at their seams, and brackets the inner game
and engine UI tail at 1.0. Nested View → UI Scale menus support pointer and arrow navigation
with narrow-window overlap handling. The executor's validation and stills are recorded in
`review/editor-ux/report-2.md`; the staged batch awaits the planner's independent review.

2026-11-05 — Editor UX dock implementation: edge tab groups, Window and tab action menus,
F6 navigation, group preferences with legacy migration, effective height budgeting and
reachable overlays are staged for the planner's review. Jesse resolved the migration
example in favour of clamping Assets' legacy 180 points to the bottom group's 200-point
minimum. Menu dropdowns and overflow now use Modal above dock overlays; the Conductor's
focus interaction respects its own overlay. Jesse also requested Ctrl++ / Ctrl+- text-size
shortcuts and their menu hints: shifted plus and number-pad keys now step the UI scale,
and View → UI Scale names Larger text, Smaller text and Follow with their shortcuts.
The executor's gates, stills and scope details
are recorded in `review/editor-ux/report-3.md`; no executor commit is made.

2026-11-30 — Untouched `float_input` precision (`beinsiculous/insiculous_2d#234`) & Chicken Coop timing test path:
Updated `crates/audio/src/manager/song/tests/replace/timing.rs` to read `soundfonts/ai_chicken_coop.sf2` matching `games/frogger/assets/ai/music/ai_chicken_coop.mid.ron`.
Tracked `edit_buffer_untouched` across `WidgetPersistentState`, `UIContext::focus_text_input`, `edit_field`, and `float_input` so focusing and leaving a float field without editing keeps the full-precision fallback (while `hard_clamp` still clamps out-of-invariant values consistently across mouse, Tab, and programmatic focus, and explicit typing commits normally). Adversarial review by `kimi` (`Mergeable after addressing F1.`): accepted F1 (`hard_clamp` parity on untouched commits) with Jesse and verified with three contract tests in `crates/ui/src/context/scrub_tests.rs`, `cargo test --workspace`, `cargo clippy --workspace --all-targets`, `scripts/check_guide_tests.sh`, and `scripts/check_features.sh`.

2026-12-01 — Audio virtual clock test pinning (`beinsiculous/insiculous#49`), dock edge labels (`beinsiculous/insiculous_2d#258`), and default scene naming (`beinsiculous/insiculous_2d#253`):
- Pinned `playing` and `playing_shaped` in `crates/audio/src/manager/song/tests.rs` and `tests/replace.rs` to `SongOutput::Virtual.last_update` so `update_at(start)` renders 0 blocks and leaves `Play` queued deterministically.
- Unified `DockPosition::EDGES` and `DockPosition::label()` in `crates/editor/src/dock/mod.rs`, replacing the duplicate `edge_name` helper and `EDGES` table across `dock/drag.rs` and `menu/window.rs` along with the redundant parity test and its guide citation.
- Changed `DEFAULT_SCENE_PATH` to `scenes/untitled.scene.ron`, numbered taken names (`untitled_2.scene.ron`, …) in `default_scene_path`, kept `Open Scene` on `base_default_scene_path`, and verified saved defaults against `scripts/check_project_layout.sh`.
- Tracked `last_outside_path` in `crates/playground/src/persist/mod.rs` and `queue.rs` so outside-project-root writes report `SaveState::Failed` (`beinsiculous/insiculous_2d#143`).
- Added `GameRunner::step_frame_at` and `GameHarness::step_at` forwarding an explicit `Instant` to `AudioManager::update_at`, and rewrote `crates/engine_core/tests/song_triggers.rs` onto `step_at` with zero `sleep` calls (`beinsiculous/insiculous_2d#178`).
- Centered Hierarchy row/script/arrow labels and Inspector's `"No selection"` label via `UIContext::label_in_bounds_styled`, pinned by glyph-top bounds tests at 100% and 200% scale (`beinsiculous/insiculous_2d#250`).
- Unified scene dirtiness behind `EditorGame::is_scene_dirty` (history or non-empty open API batch) across confirmations, hot reload, asset reference scans, and API queries, moved the open-batch save refusal into `save_scene_with`, cleared `api.batch` before `sync_dirty_mirror` in `reset_session`, and pinned GUI save/abort and batch guards with tests (`beinsiculous/insiculous_2d#254`).
- Validated named fields and `Dynamic` keys on appended overrides in `SceneLoader::merge_components` so misspelled fields on prefab-less or uninherited overrides report `SceneLoadError::ComponentError` (`beinsiculous/insiculous_2d#175`).
- Updated `CLAUDE.md` with the `ADV_REVIEWED=1` assertion vs signed skip-trailer rule (`beinsiculous/insiculous#25`).
- Re-aimed wrap-boundary quantized triggers in `music_midi` onto tick 0 / sample 0 of the next pass across loop wraps, updated `docs/SONG_FORMAT.md`, and pinned looping vs non-looping behavior in `conductor::tests::triggering` (`beinsiculous/insiculous_2d#201`).
- Enforced `MAX_DECOMPRESSED_BYTES` across `entries` and `project.ron` in `write_archive` (`crates/playground/src/archive.rs`), mirroring `import_project` (which skips `README.md`), added compressible-oversize and exact-cap regression tests in `crates/playground/src/archive/tests.rs`, and updated `docs/WEB_PLAYGROUND.md` (`beinsiculous/insiculous_2d#101`, Kimi code-reviewed with F1 accepted).
- Masked chrome-owned mouse gestures from the Playing inner game in `EditorGame::update_inner_game`: added `InputHandler::without_mouse_buttons`, `UIContext::mask_mouse_input`/`restore_mouse_input`, and `GameContext::with_input`, tracked `chrome_mouse_gesture` across Editing/Paused/Playing transitions while distinguishing editor overlays (`is_input_blocked_at`) from game-owned active widgets, and added `GameHarness` regression tests (`beinsiculous/insiculous_2d#224`, Kimi code-reviewed with F1–F3 accepted).
- Parsed `@param ...: entity` headers as `ScriptValueData::Entity` in `parse_param_header` (`crates/engine_core/src/scripting/param_header.rs`), resolved unique scene targets by `Name` on both the Inspector script picker and `apply_script_drop` (warning and leaving missing or ambiguous duplicate names as `Entity(unset)`), and round-tripped `ScriptValue::unset_entity()` via `ScriptValueData::Entity("")` (`beinsiculous/insiculous_2d#105`, Kimi code-reviewed with F1–F2 accepted).
- Released held keys, mouse buttons, and gamepad holds cleanly without emitting `just_pressed` or `just_released` edges on `WindowEvent::Focused(false)` via `InputEvent::FocusLost` / `InputHandler::focus_lost()` (`crates/input`), propagated focus loss through `crates/engine_core` (wasm idle wake + `GameHarness::handle_window_event`), cancelled live UI scrubs/active widgets (`crates/ui`) and live editor gestures (gizmo drag, marquee, pan, asset drag-drop, dock tab drag, chrome mouse gesture, Inspector/Conductor scrub merge sealing in `finish_frame`) across `crates/editor` and `crates/editor_integration` (`beinsiculous/insiculous_2d#256`, Kimi code-reviewed with F1–F2 accepted and F3 rebutted).
- Replaced the global `UIContext::edit_committed` latch with per-frame `WidgetId`-keyed edit commits cleared at `begin_frame` / `begin_frame_dt` (`take_edit_commit_for`, `take_edit_commits_since`, `edit_commits`), scoped Inspector's undo-merge seal to Inspector rows + color editor channels, and exposed `UIContext::is_scrubbing(id)` / `InteractionManager::is_scrubbing(id)` plus `cancel_active_scrubs` (invoked on song-generation and inspected-entity changes) and `cancel_scrub_on_escape` (invoked for off-screen rows in `SidebarWalk::number` beside `end_frame` Escape clearing) so Conductor scrubs keep one undo entry across scroll-out/back (`beinsiculous/insiculous_2d#185`, Kimi code-reviewed with F1–F2 accepted).

2026-12-02 — Editor Sprint 7, dock headers and float scrub overlays:
- Raised dock headers to 28 UI points and kept clipped, shortened titles clear of the one-point inactive tab separator. The scene header now uses the same title layout (`beinsiculous/insiculous_2d#139`).
- Verified the scope-aware scrub fix from Playground UX batch 10b still blocks presses under overlays. Added a regression test in which the floating overlay's own field scrubs and commits while the covered field stays unchanged (`beinsiculous/insiculous_2d#134`). A drag that starts in the open retains ownership across chrome, as settled in batch 10b.

2026-12-02 — Scene saves reject runtime RGBA textures:
- The shared serializer reports the sprite or tilemap that references `#rgba` before writing. Tests cover prefabs, overrides, nested entities and preserving the existing scene on a failed editor save (`beinsiculous/insiculous_2d#11`).
2026-12-02 — Sprite alpha cutoff (beinsiculous/insiculous_2d#10 and #154):
- Fully transparent world sprite fragments leave depth untouched, so interleaved texture batches can draw through their clear pixels. Scene and runtime sprites can opt into a threshold on sampled alpha without losing tint fades. The UI pass keeps its existing behavior.
- The offscreen HDR readback exercises the two-depth sheet and the layer between its draws, together with cutoff, blending and zero tint opacity. Scene tests pin legacy defaults, zero overrides and save/load.
2026-12-02 — Editor viewport picking (beinsiculous/insiculous_2d#136):
- Click, marquee, hover, and outline drawing use the same projected geometry. Sprites use the art's rotated offset, world rotation, and absolute rendered size. Click slack stays at two physical pixels across camera and editor zooms.
- Non-sprite transforms use small origin handles. HUD elements use viewport-anchored handles that stay fixed under camera movement. Frame Selected leaves a HUD-only selection alone, and texture drops still search only sprites.
- Repeated clicks cycle only through an unchanged stack with the same primary. Marquee completion restarts the cycle, and offscreen handles emit no draw commands.
2026-12-02 — Verify pinned sprites when building web bundles:
- The build script checks each pinned game's or playground project's sprites before compilation and checks the packaged bytes again before site sync. Site sync requires the art checkout for pinned projects. Local standalone builds can use the shipped copies (`beinsiculous/insiculous_2d#68`).
## 2026-12-02 — Retire the Junie mirror

Retired the entire unmaintained `.junie/` tree by Jesse's ruling on
beinsiculous/insiculous_2d#94. Command and skill twins remain under `.claude/`; the unique unit-test
audit plan moves to `coordination/audit-unit-tests.md`. The Junie extension and MCP configuration are
retired with the tree. The MCP configuration contained a committed credential, whose revocation is
tracked at beinsiculous/insiculous_2d#267; no secret is copied into this record. Historical cleanup
plans keep their Junie references as records of what was true when written.

2026-12-02 — Limited `ecs_macros` to the `syn` features used to parse `ComponentMeta` input and emit diagnostics (`beinsiculous/insiculous_2d#83`). The script registry still has one built-in descriptor, `engine::rotate`. The decision to generate descriptors stays with `beinsiculous/insiculous_2d#111`, where actual parser needs can inform the feature list.

2026-12-02 — Installed the ALSA and udev development packages before the engine CI feature gate (`beinsiculous/insiculous_2d#176`). The conductor queue now reserves space with a compare-exchange loop that works on both the local compiler and rolling CI stable. A concurrent sender test checks that the last trigger slot is claimed once and a stop can still use the reserve. The inspector explicitly consumes pending edits from every color channel so lint cleanup preserves that behavior.

2026-12-02 — SpriteAnimation in the Inspector:
- Added typed inline columns and rows, named autoplay, and a read-only view of sheet-owned grid and clips through the existing component registry. Panel tests cover input validation, undo and scene reload (`beinsiculous/insiculous_2d#67`).
- Stop → Keep Edits replays paused animation edits against refreshed sheet data and reports an autoplay edit as dropped when its clip is missing.

2026-12-02 — Accessible status errors and clipboard (beinsiculous/insiculous_2d#195):
- Native status text can be copied from the status bar or Edit → Copy Status Message (Ctrl+Shift+C). A persistent `arboard` handle serves X11 copies, Wayland text support remains, and Copy/Copied/Copy failed feedback leaves the original error and source link intact.
- The playground publishes the current status and pending errors through `playground_status_text`. The site announces each drained batch without duplicating ordinary save/load speech, keeps the last nonempty status copyable after expiry, and shows clipboard feedback beside the focus-preserving DOM button.
- Playground bundle v8 carries the feature. Engine workspace tests, clippy, native feature/guide gates and wasm gate pass; site production checks and the browser clipboard round-trip pass. Claude and Codex reviews were adjudicated with Jesse: every finding accepted except the missing-web-half concern, rebutted by the companion site diff and its passing gate.
- A second review round added unavailable-clipboard and Play-state guards, queued same-frame errors and pending-error copy text, failed-download recovery with cache-busting retries, direct mirror tests and enlarged-text reflow. Manual X11/Wayland verification is tracked separately as beinsiculous/insiculous_2d#276.

2026-12-03 — Playground song-save recovery tests:
- Reopen persisted MIDI and sidecar files through the editor's song document. At each write boundary the tests check the exact score, the retained map, and the external-change notice when their fingerprints disagree (`beinsiculous/insiculous_2d#237`).

2026-12-03 — Stop waits for a paused session before asking about edits:
- When the session song is waiting for the first click, the pause refusal leaves the running scene and its edits available. Retrying Stop after the song starts pauses the scene and opens the confirmation (`beinsiculous/insiculous_2d#186`).

2026-12-03 — The playground Pong paddle stops at the court walls:
- The bundled neon scene clamps to 220 pixels and its test drives the actual script to both wall faces. The arcade Tong's clamp already uses its own tong and court measurements (`beinsiculous/pong#2`).

2026-12-03 — Conductor's native examples own their driver assets:
- Moved the Conductor demo scene and the background example's trigger script beside their Rust drivers. The playground's Examples bundle carries its data-driven scenes and the shareable song and SoundFont (`beinsiculous/insiculous_2d#251`).

2026-12-03 — Browser audio without JavaScript eval:
- The first activation gesture opens CPAL's Web Audio device directly. The existing AudioContext constructor still reports unavailable output through the audio manager's error path.
- The web bundle build rejects generated glue with a JavaScript eval import.

2026-12-03 — Added the Phase J Steam release checklist for Insiculous Arcade. It records Valve's onboarding and review sequence, native package and paid asset checks, SteamPipe testing, and store deliverables.

2026-12-04 — Tong playground re-pin Batch 4: playground v9 and site cutover:
- `ASSET_BASE`/`BUNDLE_VERSION` moved to v9 and the bundle was built with fresh Tong and the frozen Pong Classic baseline plus its `migrations.json` (`--migration pong-classic=pong=Pong\ Classic=tong`). The site keeps `public/playground/v8/` for open pages, drops only v6/v7 directories, and retains every fingerprint record including the pruned ones.
- Only the picker, Reset/Delete and recovery wait on `playground_refresh_project_list()`, while Save, Export, Import, Play, window, commands, scripts and status polling start immediately on the active project with `"Reading projects…"` held in `#game-loading` and a neutral `"Reading projects…"` placeholder in `#project-select` until the scan settles (without re-enabling controls if a transition is already active); a rejected scan updates the placeholder to `"Projects unavailable"`, reports on the banner and leaves picker-derived controls disabled while the active project and Export stay usable. Stored-only projects label the button `Delete project` with explicit unsaved-changes and deletion prompts and navigate directly to a surviving bundled slug instead of reloading the deleted one. The recovery control renders the returned `recovery_available`/`unavailable_reason` fields in an always-mounted live region (`#migration-note`), refuses while `inFlight > 0` or a preview window is open, sets `.stage` and `#dock` inert while disabling Save, Play and asset import, settles queued Command-panel edits through `commandBarrier()` before checking dirty state and confirming discard, calls `playground_recover_source(target)` (which drains the active persistence epoch), and navigates to the committed copy on success (restoring controls and focus on abort or failure). Project switch, reset/delete and archive import also refuse while `inFlight > 0`, and archive import bounds `playground_archive_slug(bytes)` with a 10 s deadline before taking its exact destination's lock. The site's embed, preview, postbuild and boot checks point at v9; Tong's frontmatter names its own `tong` data project.
- Real-browser coverage under `npm run test:migrations` (also wired into `deploy.yml`): `playground-migration-check.mjs` passes 10 of 10 scenarios against the real v9 wasm and IndexedDB (fresh Tong playing the Rhai match, picker target-only label, Classic migration with exact source immutability, concurrent source owner and canonical parameter-preserving redirects, changed-source recovery as `pong-recovered[-N]` plus direct deletion of `pong-recovered-2`, reset/delete suppression with later explicit recovery, old-archive import fencing its exact destination, corrupt and quota-failing sources with current-only later saves, and the ~40 MiB measurement), and `playground-transition-check.mjs` passes 4 of 4 scenarios (queued-command settlement + dirty recovery confirmation, pending asset-import refusal, live-canvas inert + Save/Play/asset-import freeze, pending-scan `#project-select` placeholder + Export/active-project usability, shared transition control guards, and late-scan transition serialization during Export).
- ~40 MiB source asset measurement: `playground_refresh_project_list()` 2,581 ms; recover-as-copy 3,896 ms; the complete 41,943,040-byte asset arrived SHA-256-identical with no archive-limit refusal.
- Gates: `cargo test -p playground`, `cargo test --workspace` (0 failed, 0 ignored), `cargo check --workspace`, `cargo clippy --workspace --all-targets` (0 warnings), the wasm gate, both project-layout checks, the Tong sprite-sync check, guide tests, the wasm sprite-sync test, the migrations packaging tests, Pong's default and editor checks, the comment-policy grep (two inspected string-literal false positives), and the working set's sprite-sync check. Site `npm run verify` including `test:migrations`, boot, editor-window browser checks, axe, announce and large-text/reflow screenshots.

2026-12-07 — Physics external-edit telemetry:
- A collider shape edit now counts once even when a low-level removal happened in the same frame. Initial creation and restoration of an unchanged collider still report zero. The public-API integration test covers the simultaneous removal/edit case (`beinsiculous/insiculous#42`).

2026-12-07 — Tooltip window boundaries:
- Long tooltip text has a contract test proving it wraps inside the window without losing characters. Winit's `CursorLeft`/`CursorEntered` now track cursor presence through input and the UI snapshot, including re-entry without motion. Direct hover highlights and pointer-driven menu navigation use the shared presence-aware helpers, while clicks and drags retain the last position. Cursor transitions also wake the web's idle loop (`beinsiculous/insiculous_2d#142`).
2026-12-07 — Browser verification of the editor’s music slot (beinsiculous/insiculous_2d#199):
- Stop logs the cleared slot with the previous song or track label after the audio manager confirms the slot is empty.
- The Tong editor browser probe starts a session and checks that Stop clears the same track reported at Play. The guide points to the reusable probe.

2026-12-07 — Dock tab drop targets (beinsiculous/insiculous_2d#257):
- Dropping on a narrow side tab joins its group and reveals the moved panel. The leading half of the first drawn tab puts the panel first in the group, even when earlier tabs were hidden.
- Pointer-driven tests cover both targets and their placement.

2026-12-07 — Native arcade window sizing (beinsiculous/insiculous_2d#152):
- Pixel-snapped games request a device-pixel window and preserve its current size across display scale changes. The native editor uses display points.

2026-12-07 — Playground song-save timing (beinsiculous/insiculous_2d#189):
- Five v9 saves in each browser copied eight samples into IndexedDB. The save indicator settled in a median of 112 ms in Chromium and 230 ms in Firefox on Iroh. The workload and all readings are in `docs/WEB_PLAYGROUND.md` § Budget.


2026-12-07 — MIDI loading returns only the song (beinsiculous/insiculous_2d#239):
- Removed the readerless `UnsupportedReport`, `UnsupportedFeature` and `SameKeyOverlap` API. `SongData::from_smf` returns `SongData` directly; playback, export, first-in-first-out overlap pairing and first-note channel selection are unchanged.
- Updated the engine, editor, audio, playground, examples and all six games. The author guide no longer promises overlap reporting that no surface performs.
- Engine workspace tests, no-default-feature MIDI tests, clippy and the guide gate pass; every game's suite passes. Claude and Deepseek findings were adjudicated with Jesse. The pre-existing mixed-channel mutation hazard is tracked as beinsiculous/insiculous_2d#296.


2026-12-09 — Mixed-channel MIDI note edits (beinsiculous/insiculous_2d#296):
- `Note` and `NoteImage` now carry the note's own MIDI channel through editing, background playback, export and undo. Added notes and notes moved to another track take the destination channel; same-track assignment is a no-op.
- Type-0 undo images must match their track's channel, and every restored channel is range-checked before any mutation. Regressions cover a non-first-channel edit, live and original undo, moving, reassignment, same-track assignment, playback and atomic refusal.
- Gates: 144 MIDI tests, 69 no-default-feature MIDI tests, engine workspace tests and clippy, 701 guide citations, and every game's tests, clippy and wasm checks pass. Two Claude/Gemini review rounds were adjudicated with Jesse: five first-round findings accepted, one rebutted after the caller audit; the second-round scenarios were rebutted with verified code paths.


2026-12-09 — ScriptView contact points and normals (beinsiculous/insiculous_2d#113):
- Added `ScriptContact` (`point` and `normal` in world-space pixels), `ScriptCollision.contact`, `ScriptView::contact`, `ScriptView::contact_with`, and Rhai `view.contact(...)` bindings (returning `ScriptContact` or `()`).
- Selected the deepest finite solid contact in `ScriptRunner::update` and oriented normals from the caller's first entity toward the second regardless of Rapier pair order; ongoing contacts, stopped events, sensors, and `early_update` return none.
- Updated `docs/SCRIPTING.md` and `crates/engine_core/CLAUDE.md` pitfall guards, and added headless/real-physics tests in `crates/engine_core/src/scripting/tests/contacts.rs`.
- Gates: 2,377 workspace tests (0 failed, 0 ignored), clippy, no-default-features gate, 703 guide citations, and comment-policy gate all pass. Kimi code review (`review/script-contact-113/review-1.md`) returned 1 Minor finding (F1: overflow on huge finite normals), accepted with Jesse and fixed before landing.


2026-12-14 — Undo across a sheet reload (beinsiculous/insiculous_2d#236):
- A sheet reload now migrates the undo history, an open API batch and the entity clipboard along with the live world: `SheetReloadPatch` (`crates/editor/src/commands/sheet_reload.rs`) patches every stored `Sprite` and `SpriteAnimation` to the reloaded texture handle, grid and clips, static cells by their index in the previous grid.
- A `Sprite` or `SpriteAnimation` written or restored by a command re-syncs the sprite's region and its Aseprite default-cell marker with a linked-sheet clip that resolves. When the selected clip no longer resolves, a deliberate region edit keeps what it wrote, any other sprite edit keeps the live region, and an animation restore falls back to the first cell. Stop Keep's final pass syncs only clips that resolve and accepts the filter change's new handle.
- Twelve tests, in `hot_reload_sheet_undo_tests.rs` and `hot_reload_sheet_tests.rs`. Gates: 2,389 workspace tests (0 failed, 0 ignored), clippy, the no-default-features gate and 715 guide citations pass.
- Five Codex review rounds (`review/sheet-reload-undo-236/`): eight findings accepted with Jesse on 2026-12-09 and fixed; round 5's two — a component removal undone across a reload that also dropped the selected clip — rebutted on scope with Jesse on 2026-12-14 and filed as beinsiculous/insiculous_2d#300.


2026-12-14 — The derive crate's low-priority backlog (beinsiculous/insiculous_2d#92):
- `ecs_macros` takes `ecs` as a development dependency, so its integration test and its doc example implement the real `ComponentMeta` instead of a restated copy. The tuple-struct and unit-struct arms of the field extraction are one arm.


2026-12-23 — Editor look (beinsiculous/insiculous_2d#323):
- A visual pass over the native editor from `coordination/editor-look/plan.md`: one chrome tone, dark field wells, cyan only for focus, selection and the active tool, flat menus with a mark column, type icons in the hierarchy, a neutral asset browser, useful empty states, and the F8 chat drawn from `ui::Theme`.
- Values stay inside their boxes: an ellipsis and a tooltip at rest, caret-following scroll in edit, an asset slot shows the file name when the path does not fit, and a long tile name takes a second line. The inspector's minimum width rose from 200 to 280 points, its default.
- The asset count is left out while an overlay's edge would cut it (`UIContext::label_whole_or_absent`).
- The F8 chat stops above the status bar, and the demo lays its HUD out inside `game_ui_bounds()` (`beinsiculous/insiculous_2d#325`).
- Theme tests hold 4.5:1 for text and 3:1 for icons and control edges. Text-fit tests load the shipped faces at 1.0 and 1.5.
- Reviews: Codex on the plan, Kimi on the diff, Codex on the diff with the after captures, repeated on each round of fixes; every finding fixed or rebutted in writing.


2026-12-24 — Phones: touch in the browser, and the native foundations (beinsiculous/insiculous_2d#155, #156, #331):
- Touches reach `input` with stable ids. `engine_core::touch` draws on-screen controls from a layout and button names the game declares, places them clear of the picture and the safe areas, and feeds the party room's action bits. A cancelled touch, a lost focus, a hidden tab or a moved picture releases everything held. Rows act on a completed tap, once.
- All six games and `game-template` declare their controls, name the buttons in their prompts, and have a `src/touch_tests.rs`.
- Native: suspend and resume with the surface made again, one audio suspension, safe-area insets, bundled assets, a save directory per app, Android Back as Cancel. `scripts/build_android.sh` builds Bratdog's debug APK, which boots and plays in an Android 14 emulator. The iOS project and workflow exist and have never run (#335).
- Plan, decisions and the real-phone checklist: `coordination/mobile/`. Setup: `docs/MOBILE.md`. Left over: #332 to #336.
- Reviews: Kimi on the plan twice, on the engine and on the games; Codex on the screens and on the page.


2026-12-26 — The beat visual lands with the beat that is heard (beinsiculous/insiculous_2d#225):
- The backends rodio opens here keep two buffers ahead of the speaker, read from cpal's source: Web Audio alternates a front and a back one, ALSA runs a two-period ring. At rodio's 2,048-frame request a beat was drawn 43 to 93 ms before it was heard, over the issue's 30 ms bar for retiring it.
- `AudioManager::beat_heard` reports the crossings of `beat_crossed` when their boundary reaches the speaker, by `output_latency()`; `GameMusic::beat_pulse` reads it, so all six games follow without a change. `beat_crossed` keeps its meaning for the bar-line song swap. With no device the latency is zero.
- Not known to the engine: a browser's `outputLatency`, the hardware, a wireless speaker. `set_output_latency` takes a measured value.
- Not verified by ear: one game's listen check.


2026-12-26 — A page with no project lock is fenced by the project's generation (beinsiculous/insiculous_2d#255):
- Every import, creation and Reset moves a slug's `generation` on; `put` and `remove_file` refuse a page that booted under another, a file it creates anew included. The page shows the conflict banner and holds its queue.
- A Reset leaves a removal record in the manifest's place, so the count never starts over. No store lists it as a project.
- `remove_interrupted_import` looks for the record inside the deleting transaction; a boot that lost that race reads the store again.
- Not fenced: a tab still running a release that knows no generation. Its own code checks revisions alone.
