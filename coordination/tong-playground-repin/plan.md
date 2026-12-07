# Tong on the Web Playground — plan v3

## Context

This Games effort closes `beinsiculous/insiculous_2d#148` and overlapping #146. The standalone
playground is v8; its `pong` data project is still neon Pong, while the playable game is Tong with
animated jaws and frame-dependent compound colliders. The settled fresh-game slug is `tong`.

Two review rounds established that renaming a saved Pong project directly into `tong` creates more
failure modes than the issue can safely absorb: hybrid VFS projects, concurrent migration, old-tab
divergence, archive/import traps, reset races and loss of access to fresh Tong. The product decision
for v3 is therefore **separate projects**:

- **Tong** is always the fresh editable game at `?project=tong`.
- **Pong Classic** is the visitor's preserved neon project, migrated to the stored-only slug
  `pong-classic` and shown under that name.
- Later changes written by an older Pong tab are recoverable as another complete stored project;
  neither Tong nor Pong Classic is overwritten.

This carries saved edits to a current write key while keeping old and new work visible together.
Ordinary migration and recovery never write `pong`; Tong never depends on their success.

## Review disposition

All round-one findings are accepted except the two evidence-based partial rebuttals carried into v2:
native Tong intentionally uses the previously drawn frame's collider, and the orphan sweep retains
valid stored manifests. Round two is dispositioned as follows:

- **Claude F1/F2/F3/F4/F6/F7, Gemini F1/F2/F4/F6, Codex F1/F2/F4 — ACCEPT by replacing same-slug
  migration and export-only recovery with v3.** Tong is independent, Classic is separate, and direct
  recovery creates a new project. No read-only editor, replacement import or archive-size ceiling is
  on the recovery path. Former changes are announced in Classic and the picker.
- **Claude F5, Gemini F3 v8 half — ACCEPT.** Stored-only projects are always self-contained. Archive
  portability never depends on local migration metadata. Missing metadata from a retained v8 writer
  therefore cannot make Classic overlay Tong; it only disables automatic comparisons and leaves a
  recover-as-copy path.
- **Claude F8 — ACCEPT.** Pin the exact started-contact count across N shape changes against native
  Tong; shape comparison ignores runtime collider handles.
- **Claude F9 — ACCEPT.** The v9 Pong baseline is frozen compatibility data. A permanent test loads
  and plays it so later script/scene changes cannot silently strand Classic.
- **Gemini F3 sweep ordering and F5 transaction boundaries — ACCEPT.** Integrity/migration checks
  precede sweeping, aliased source/target slugs are sweep-protected, each source snapshot is read in
  one store transaction, hashing is synchronous afterward, and destination absence checks cover both
  manifests and files in the write transaction.
- **Gemini F7 — ACCEPT.** Verify the preloaded source against the complete bundle-manifest file list,
  not only one scene. Entry scene comes from migration metadata, never a hardcoded Pong filename in
  generic code.
- **Gemini F8 — ACCEPT.** Bound capsule count and validate finite post-conversion coordinates,
  radius, segment length and derived length/AABB ranges within conservative physics-safe limits.
- **Gemini F9 — ACCEPT.** Fingerprint a versioned, length-prefixed projection of source slug and
  sorted file `(path, revision, deleted, bytes)` only. Manifest-schema additions cannot change it.
- **Gemini F10 — ACCEPT.** Carry an explicit entry-scene path in migration/current metadata; fall
  back to sorted scenes only if that entry was deleted.
- **Gemini F3 unknown-field deletion concern — REBUT the speculative premise.** Current
  `ProjectManifest` has no `deny_unknown_fields`; v8 ignores added fields. The v3 stored-only
  self-containment rule also prevents metadata loss from causing VFS mixing.

## Approach

Use four sequential reviewed handoff batches. v9 contains fresh Tong and the old Pong baseline, but
the baseline is hidden as a standalone visitor project. A generated `migrations.json` describes the
compatibility relationship: source `pong`, target `pong-classic`, title `Pong Classic`, fresh project
`tong`, expected entry scene and complete source file list.

A saved source project migrates only when the visitor opens its old Pong URL or chooses its picker
entry. Opening Tong does no migration and cannot be blocked by corrupt, locked or quota-exceeded
Pong data. Migration reads one consistent source snapshot, verifies the complete preloaded baseline,
materializes legacy image aliases, and atomically creates a self-contained `pong-classic` only if
both its manifest and file namespace are absent. A losing migrator opens the existing winner.

The current Classic manifest records a local source fingerprint and entry scene. On later boots:

- unchanged source: open Classic normally;
- changed source: leave Classic untouched and announce **Newer old Pong data — recover as a copy**;
- recovery: atomically create `pong-recovered`, or the first free numeric suffix, from the complete
  latest source snapshot. It is a normal editable self-contained project with no archive limit;
- reset Classic: write an empty durable suppression marker, never delete source data and never
  automatically migrate again. Newer source writes may still offer explicit recover-as-copy;
- corrupt/unreadable source: leave bytes untouched, report that automatic recovery is unavailable,
  and keep Tong and every unrelated project usable.

## Key changes

### Batch 1 — generic animation/collider script seams (engine)

**DONE — `cffd69e`.** Production/docs and tests independently reviewed by Codex; planner review and
all required gates clean. Kimi timed out without verdicts, DeepSeek's configured model was rejected,
and Claude was out of credits; those attempts are recorded as no review, not skipped findings.

Files: `crates/engine_core/src/scripting/{view.rs,commands.rs,rhai_bindings.rs}`,
a focused collider-binding module, scripting tests, `docs/SCRIPTING.md`, and the engine-core guide.

- Add `current_clip_frame` for `me` and named entities. It is clip-relative, zero-based, and present
  exactly when `current_clip` is present, including a finished one-shot's retained final frame;
  `clip_finished` remains the completion query.
- Add `cmd.set_capsule_collider(target, capsules)`, each entry
  `[start: Vec2, end: Vec2, radius: number]`. One entry makes one capsule; multiple entries make a
  flattened compound. Accept Rhai INT/FLOAT numbers, then validate after f32 conversion.
- Reject empty/malformed input, excessive capsule counts, non-finite or overflowing values,
  non-positive radii, coincident endpoints, and any values/derived lengths outside documented
  conservative physics-safe bounds. Errors are ordinary Rhai errors, never physics panics.
- Mutate only `Collider.shape`, preserving friction, restitution, sensor state, offset and other
  authored fields. Compare shapes without runtime handles and skip unchanged writes. A missing
  Collider warns and changes nothing; existing despawn ordering remains authoritative.
- Keep files below 600 lines by placing parsing/registration in a new module.
- Test valid and invalid inputs, material preservation, contact semantics across N replacements,
  physical rebuilding, clip completion, and full ProjectHost/frame-tail timing against native Tong's
  documented one-frame lag, including same-tick transitions and multi-frame delta.

Gate: `cargo test -p engine_core`, then `cargo check --workspace`.

### Batch 2 — separate Classic migration and direct recovery (playground)

**DONE — `c2cd63e`.** Gemini's two executor passes and Kimi's accepted cleanup hunks were reviewed
by Claude and the planner across `review-4` through `review-9`; every finding has a recorded
adjudication. All required gates pass on the committed tree. Batch 4 owns the paired page cutover
and the large-asset browser measurement.

**Pre-handoff corrections, re-verified after Batch 1.** The store entry is `crates/playground/src/store.rs`,
not `store/mod.rs`. Use a sorted, structured `SourceStamp` of `(path, revision, deleted)` records instead
of a hash fingerprint: every store mutation advances revisions, so this is an exact change detector with
no new dependency or hash collision. Source bytes still travel in the full migration/recovery snapshot.
The engine supplies migration/recovery bridge contracts here; the site's pre-Wasm lock routing and picker
controls land with those contracts in Batch 4.

Files: `crates/playground/src/{projects.rs,web_entry.rs,archive.rs,bridge.rs}`,
`crates/playground/src/store.rs`,
`crates/playground/src/store/{boot.rs,boot_tests.rs,memory.rs,directory.rs,indexed_db/mod.rs}`,
focused migration/reset modules and tests, `legacy_paths.rs`, `scripts/build_wasm.sh` and packaging
tests, `docs/WEB_PLAYGROUND.md`, and the playground guide.

- Add a repeatable build flag `--migration target=source=Title=fresh-slug` (with the existing build
  parser's exact escaping settled in the handoff). Generate `migrations.json`; validate that source
  is bundled, target is stored-only, fresh slug is bundled, and source assets are complete. Record
  the source baseline's actual entry scene and full sorted file list. Copied manifests record the
  merged project's sorted-first direct-child `.scene.ron`, with other RON scenes using the loader
  fallback, preserving the old URL's boot behavior. No alias exists
  in intermediate/custom bundles lacking the migration descriptor.
- Add versioned local compatibility metadata to stored manifests: source slug, consumed/recovered
  fingerprints, suppression state and entry scene. Keep self-containment and entry scene portable;
  fingerprints/suppression are local and stripped from archives. Stored-only projects are always
  self-contained regardless of metadata, including after a v8 writer drops unknown fields.
- Add strict single-transaction source snapshot reads and atomic `create_project_if_absent` to every
  store backend. Destination absence covers both manifest and every file record. Hash only after the
  read transaction closes. Protect source/target/recovery slugs from orphan sweeping and perform
  integrity checks before any sweep or interrupted-import removal.
- On old-Pong open with a readable source manifest and at least one file/tombstone record, verify
  every baseline file from `migrations.json` is preloaded and readable. Overlay all source records,
  materialize selected old-image aliases unless overridden/tombstoned, and install the complete
  self-contained Classic with its explicit entry scene. With no saved source records, old Pong URLs
  redirect to fresh Tong. A missing/partial/corrupt source or failed write never blocks Tong.
- When the source fingerprint changes, leave Classic untouched and expose recovery state in its
  session and picker. **Recover as a copy** builds the latest complete source snapshot and creates
  the first available `pong-recovered[-N]`. Record the recovered fingerprint locally so the notice
  clears without pretending Classic merged it. Later source changes create another notice/copy.
- Reset Classic writes an empty suppression marker atomically and preserves source bytes. Suppressed
  source data never auto-migrates; later changes may still be explicitly recovered as a copy. Saves
  after reset preserve suppression metadata. Reset Tong is the ordinary bundle reset.
- Canonicalize old archive imports to the first free Classic/recovery stored slug, never over fresh
  Tong or an existing Classic. Materialize legacy aliases for old archives too. The archive fence
  slug returned to the page is the exact destination slug. Archives larger than the export limit use
  direct recover-as-copy, not multipart archives.
- Define picker behavior with a truth table: bundled source baselines always hidden; no source saves
  means no Classic row; source saves without Classic show migrate-on-open; existing Classic shows
  one editable row; changed source adds a recovery action; suppressed source never auto-migrates;
  Tong remains visible in every state.
- Site locking is resolved before Wasm: old source URLs use `ifAvailable` on the source lock and
  defer migration while a live old editor owns it. Canonical destinations navigate/reload before
  acquiring their write lock. Recovery copy needs no source write lock and navigates only after its
  destination is committed. Preserve unrelated query parameters on redirects.
- Tests cover concurrent migrators with intervening saves, full/partial baseline failures, torn-read
  prevention, exact VFS/entry scene, aliases/tombstones, source immutability, later-source recovery
  copies including over-archive-size projects, reset suppression and later saves/writes, archive
  destinations/fences, v8-dropped metadata, picker truth table, lock behavior and unrelated-project
  availability under every source failure.

Gate: `cargo test -p playground`, packaging tests, then `cargo check --workspace`.

### Batch 3 — Tong data project, synced art and rules tests (playground)

**DONE — `d05b97f`.** Gemini's batch and three accepted-fix passes were reviewed by Claude,
Codex and the planner across `review-10` through `review-13`; every finding has a recorded
adjudication. All required gates pass on the committed tree. Batch 4 still owns the v9/site
cutover, so #146 and #148 remain open.

Files: new `crates/playground/assets/projects/tong/`, Tong rules tests, and updates to
`docs/{SCRIPTING.md,PROJECT_LAYOUT.md,WEB_PLAYGROUND.md}` and `crates/playground/CLAUDE.md`.
Keep the existing `pong` project/tests as frozen compatibility coverage.

**Pre-handoff corrections, re-verified after Batch 2.** The seven-source pin is `de1390b67865d60137c2d43c9ecc09f417f84371`;
the native reference is `../games/pong` at `719905e5c443744de80c40768dca9037bd299f77`. The entry
scene is `assets/scenes/tong.scene.ron`. `ProjectHost::update_frame` remains `pub(crate)`: integration
tests drive its public `Game` implementation through `GameHarness<ProjectHost>`, load the real scene
through `SceneLoader::load_and_instantiate`, and insert `SceneInstance.physics` into the world as the
editor's load path does. Tests that must inspect drained contacts may instead own a `PhysicsSystem`
around the public `ScriptRunner` phases. Do not widen host APIs or add production scripting/physics
seams for tests. Goal reactions are the reviewed tong `scored_on` and grill `score` one-shots;
detached fire, particles and grid ripples stay excluded. `docs/WEB_PLAYGROUND.md` is 575 lines, so
its Tong addition must fit within the same 600-line ceiling rather than append unchecked.

- Sync seven core sheets from Tong's existing pinned `deion_assets` commit: left/right tongs,
  meatball, left/right grills, court tile and court edge. Include sidecars, `ai_` names and a new
  project `assets/sprites/sync.list`; art enters only through `sync_sprites.py`.
- Build the measured 800×600 court, continuous wall colliders, grills, goals, meatball, two tongs,
  camera, tilemap and scoreboard. Use prefabs where needed to keep RON files below 600 lines.
- Reproduce the normal core match in Rhai: serving/speed clamp, first to seven/restart, measured
  movement bounds, sticky human jaw/facing, medium-CPU policy, goal reactions, and five measured
  capsule/compound poses with native timing.
- Test scene/sheet validity, serve/score/restart, sticky input, facing/one-shots, CPU decisions,
  exact poses, physical deflection/contact counts, host timing and empty script-error state.
- Exclude title/difficulty/chaos/achievement menus, power-ups, music/localization and shell features.
  #109 owns menus, power-ups, chaos and achievements; this is the required normal editable match.

Gate: Tong rules tests, `cargo test -p playground`, project-layout and sprite-sync checks.

### Batch 4 — playground v9 and site cutover (engine + insiculous_web)

**DONE — engine `acd1ded`, web `2a48baa`.** Gemini authored Batch 4 and the web review-15..18 fix passes. Engine `review-14` (Claude 1 doc finding accepted, Codex 0, Kimi planner 0) and site `review-14` through `review-18` (Claude + Codex, both Mergeable on `review-18`; final narrow Codex F1 / Claude F3–F4 hunks user-adjudicated and gated by `npm run verify`) are all recorded in `reviewer-comparison.md` and `rebuttal-14.md`..`rebuttal-18.md`. All engine and web gates pass (`npm run verify` including 10/10 migration, 4/4 transition, 14/14 window, 40 MiB refresh `2,581 ms` / recovery `3,896 ms`). Closes `beinsiculous/insiculous_2d#146` and `#148`.

**Pre-handoff corrections, re-verified after Batch 3 (`d05b97f`).** The engine remains on `jesse`;
the web checkout is also on `jesse` at `c1b4362`. The five version lines are
`crates/playground/src/web_entry.rs:5-9` and its constants at `:32`/`:34`. `docs/WEB_PLAYGROUND.md`
is 587 lines and must stay below 600 by replacing its stale v8 invocation/tree/version text rather
than appending; `docs/WEB_MIGRATIONS.md:13-19` already has the correct v9/Tong/migration invocation.
`src/content.config.ts:32` still says Tong's data slug is `pong` and must be corrected with the
frontmatter. Tong's game `wasm: '/games/tong/v9/game.js'` and Rust-editor
`editor: '/playground/pong/v8/game.js'` are independent and do not move in this batch.

The real site version targets are `PlaygroundEmbed.astro:26`, `preview.astro:31`,
`postbuild-check.mjs:53-54`, `boot-check.mjs:51,55`, the new `public/playground/v9/` bundle and its
`bundle-versions.json` reservation. Keep `public/playground/v8/`, delete only v6/v7 directories and
retain all fingerprint records. `tests/bundle-versions.test.mjs` uses v8 as fixture data and is not
a mechanical version-bump target. Record the built bundle with `npm run bundles:record --
playground/v9` rather than editing its digest by hand.

The page currently declares `playground_archive_slug(bytes): string` (`playground-boot.ts:30`) and
calls it synchronously (`playground-project-transitions.ts:238`); both must become the shipped
Promise contract and the lock must be taken only after it resolves. The picker refresh is the
synchronous `refreshProjectList` at `playground-project-transitions.ts:64`, called from
`playground-embed.ts:134`; it must await `playground_refresh_project_list()` before rebuilding any
option, with the structured `migration` fields from `projects.rs:134-146` and the status `target`
passed to `playground_recover_source(target)`. Add the recovery action without changing the
engine. The existing pre-Wasm requested-source lock and engine redirect already provide the
settled lock sequence; prove it in the browser instead of adding a second routing system.

Real-browser coverage must run inside `npm run verify`, using focused scripts/modules rather than
growing `boot-check.mjs` past readability. Cover every Batch 4 scenario, including the ~40 MiB
source-asset picker/recovery measurement, and report measured milliseconds. No site manual-only
or engine-only substitute is accepted for the cutover gate.

Engine: bump `ASSET_BASE`/`BUNDLE_VERSION` to v9, refresh version docs/invocation, document Classic
as the preserved project and v9 as forward-fix-only for data, and append `coordination/PROGRESS.md`.

```sh
scripts/build_wasm.sh crates/playground playground --kind playground --version v9 \
  --project examples=Examples=examples \
  --project pong=Pong=crates/playground/assets/projects/pong \
  --project tong=Tong=crates/playground/assets/projects/tong \
  --project game-template="Game Template"=../games/game-template \
  --migration pong-classic=pong="Pong Classic"=tong \
  --sync ../insiculous_web/public
```

Site work is confined to game/playground files:

- add v9 and retain v8 for already-open pages; retire v6/v7 under the two-version rule;
- update embed, preview, postbuild projects path and boot check to v9;
- set `src/content/games/tong.md` to `playgroundProject: 'tong'`;
- add the picker/recovery actions and pre-Wasm lock/migration routing described above. The pairing is
  a hard cutover gate: await `playground_archive_slug(bytes)` before its Web Lock, pass the status
  target to `playground_recover_source(target)`, and await `playground_refresh_project_list()` before
  presenting the picker so descriptor-only placeholder rows never reach the visitor;
- extend real-browser coverage for fresh Tong despite source failures, migration, concurrent boots,
  changed-source recovery as a copy without archive limits, reset suppression, old archive import,
  exact source immutability, lock routing and subsequent saves to current slugs only. Measure picker
  refresh and recovery with a large (~40 MiB) source asset before declaring that path supported.

Do not touch Fort Knight, keep, slab, MIDI Evil or devlog files.

## Verification

1. `cargo test --workspace` (0 failed, 0 ignored) and
   `cargo clippy --workspace --all-targets` (0 warnings).
2. `scripts/check_wasm.sh`, project layouts, packaging tests, guide tests, comment-policy grep and
   working-set sprite sync.
3. `npm run verify`, including build/postbuild, axe, announce, layout and real-browser boot.
4. End to end: fresh Tong play; Classic migration; losing concurrent migrator; later old-tab changes
   recovered directly as a new full project; reset followed by stale source writes; corrupt/quota
   source failures with Tong still usable; exact source immutability and current-only saves.
5. Reconcile each handoff, independently review each batch, apply adjudicated fixes and commit only
   reviewed bytes. Close #146/#148 and mark their rows Done; leave #108 and later game batches open.

## Assumptions

- “Carry edits over” means preserve them as Pong Classic under a current write slug; it does not
  require them to occupy the fresh Tong slug. This was explicitly selected after round two.
- Recovery never overwrites an existing project. Direct full-project copy is the lossless path for
  divergent source data; archive export remains an optional backup, not the reconciliation mechanism.
- Unreadable source bytes are preserved and reported, but cannot be promised a complete recovery.
  They never block fresh Tong or unrelated projects.
- v9 is forward-fix-only for project data; v8 remains for open pages, not a rollback mechanism.
- Current v8/v9 names supersede the issue's historical v2/v3 paths.
- Normal medium-CPU core-match parity is in scope; full shell and power-up parity is not.
- Work stays on `jesse`; no deployment or production merge is included.
