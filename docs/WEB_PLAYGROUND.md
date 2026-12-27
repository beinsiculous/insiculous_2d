# Web Playground — the editor in the browser

The Web Playground (`/playground/`) runs the editor on wasm32 + WebGPU over a project kept
in the browser's IndexedDB. The crate is `crates/playground`; the engine side of the
contract is `docs/EDITOR_COMMAND_API.md` (Stage D is the bridge below) and
`docs/WEB_SAVES.md` (the preferences key).

## The bundle

The bundle layout is:
```
playground/<version>/
├── game.js
├── game_bg.wasm
└── assets/
    ├── manifest.json
    ├── projects.json
    ├── migrations.json      # only when the build passed --migration
    └── projects/
        ├── examples/
        │   └── assets/
        ├── pong/
        │   └── assets/
        ├── tong/
        │   └── assets/
        └── game-template/
            └── assets/
```

Invocation of record, run from the engine root:
```sh
scripts/build_wasm.sh crates/playground playground --kind playground --version v11 \
    --project examples=Examples=examples \
    --project pong=Pong=crates/playground/assets/projects/pong \
    --project tong=Tong=crates/playground/assets/projects/tong \
    --project game-template="Game Template"=../games/game-template \
    --migration pong-classic=pong="Pong Classic"=tong \
    --sync ../insiculous_web/public
```

The third project is the template repository's own tree, so the bundle needs it cloned
beside the engine — `scripts/lib/repos.sh` in the working set puts it at `../games/game-template`.

`assets/projects.json` is the bundled project manifest list (a JSON array of `ProjectManifest`).
Each entry carries:
```json
{
  "slug": "examples",
  "title": "Examples",
  "bundle_version": "v11",
  "content_hash": "<sha256-hex>",
  "origin": "bundled"
}
```
`content_hash` is computed as sha256 (hex) over the sorted relative file list and bytes of
the project's `<dir>/assets`.

## The bundle contract

`ASSET_BASE = "/playground/v11/assets"` and `BUNDLE_VERSION = "v11"` (`web_entry.rs`). The
version token appears in five places, listed in that file's header: the deployed directory
`public/playground/v11/`, the asset URLs the engine fetches, `projects.json`'s
`bundle_version`, the build script's output directory, and every `StoredFile`'s
`bundle_version`. Bumping it is a coordinated change across all five.

A project's root is computed, never stored: `{ASSET_BASE}/projects/<slug>` on the web,
`<dir>/projects/<slug>` natively; its asset base is `{root}/assets`. Every file the engine
reads or writes is keyed by that base-joined string (`common::vfs`'s canonical key), e.g.
`/playground/v11/assets/projects/examples/assets/scenes/behavior_demo.scene.ron`. A relative
key never resolves; relative paths given to the editor or the API are joined to the open
project's asset base first.

**One embed per page, and one runtime: a page is the editor or, with `?mode=preview`, the
preview.** The VFS, the store, the bridge channels and the persistence chains are
module-level singletons; a second `playground_*` module on the same page would share
them. winit allows one event loop per page, which is the other half of the same rule. The page provides two elements by id: `game-loading` (boot status text, from
`engine_core::web::set_boot_status`) and `playground-banner` (persistence warnings, written
by `persist::set_dom_banner`; an absent element is a silent no-op). The entry dispatches the
`playground-ready` event on `window` immediately after the bridge is set up, signaling that
bridge channels are ready and manifests are loaded.

## The game bundles

The six Rust games each ship a SECOND bundle: the same game crate compiled with its
`editor` feature, so the game runs inside the scene editor in the browser. It is a game
bundle, not a playground one — the game's own `assets/` tree, no `projects.json`, no
project store, no `achievements.json`.

Layout, deployed and built:

```
public/playground/<slug>/<version>/{game.js, game_bg.wasm, assets/...}
```

`EDITOR_ASSET_BASE = "/playground/<slug>/<version>/assets"` in the game's `web_entry.rs` is
the compiled-in base. Its version is a FOUR-place contract — that constant, the build
script's output directory, the site's `src/content/games/<slug>.md` `editor:` path, and the
deployed directory — and is INDEPENDENT of the game's own `wasm:` version: the two bundles
deploy separately.

The invocations of record, from the engine root:

```sh
scripts/build_wasm.sh ../games/pong pong --kind editor --version v2 --sync ../insiculous_web/public
scripts/build_wasm.sh ../games/snake snake --kind editor --version v2 --sync ../insiculous_web/public
scripts/build_wasm.sh ../games/breakout breakout --kind editor --version v2 --sync ../insiculous_web/public
scripts/build_wasm.sh ../games/frogger frogger --kind editor --version v2 --sync ../insiculous_web/public
scripts/build_wasm.sh ../games/asteroids asteroids --kind editor --version v2 --sync ../insiculous_web/public
scripts/build_wasm.sh ../games/space_invaders invaders --kind editor --version v2 --sync ../insiculous_web/public
```

(The site slug for `space_invaders` is `invaders`, as it is for its game bundle.)

**What persists: only the editor's own preferences.** The session passes no save paths, so
an editor session writes none of the game's `beinsiculous.games.<slug>.*` keys — no
achievement the site's board would show, no high score, no rebound key — and takes the
engine's default input bindings. Scene edits live in the in-memory VFS: a save inside the
editor has nowhere to go, because a game bundle carries no project store, and a reload
brings the game's own layout back. The one thing that survives is the editor's camera and
panel layout, in the per-game preferences key (`docs/WEB_SAVES.md` § Keys).

## Migrations and the preserved projects

A bundle may declare a compatibility relationship between a bundled source project and a
fresh one (`--migration target=source=title=fresh`). The detailed descriptor, boot, recovery,
reset, archive and bridge contracts are in [`WEB_MIGRATIONS.md`](WEB_MIGRATIONS.md). The
short version: `?project=tong` is independent and reads no legacy state; a saved source
becomes the stored-only **Pong Classic** once, then later writes recover as
`pong-recovered[-N]` copies. Only a source or target request reads the legacy records; the
picker's real state is fetched lazily by `playground_refresh_project_list()`.

## Tong's source project

The fresh bundled project is `tong`, sourced from
`crates/playground/assets/projects/tong/`: the measured 800x600 court, the seven synced
tong, meatball, grill and court sheets under `sprites/` (its `sync.list` pins the
`deion_assets` commit), the entry scene `assets/scenes/tong.scene.ron`, and the four rule
scripts `assets/scripts/{tong,ball,goal,scoreboard}.rhai`. It is the normal single-player,
medium-CPU core match — serving, the animated jaws, goals and the first-to-seven restart.
The title, difficulty, chaos, power-up, achievement, music and localization shell is out of
its scope, as are the detached goal fire, particles and grid ripples. The v9 bundle serves
it, beside the frozen `pong` baseline, which exists only as Pong Classic's compatibility
source: a saved `pong` project migrates into the stored-only `pong-classic` once, and later
source writes are recovered as `pong-recovered[-N]` copies. v9 is forward-fix-only for
project data; v8 stays deployed for pages opened before the cutover and is not a rollback
path.


## The store

Database `beinsiculous.playground`, version 1, two object stores:

| store | key | record |
|---|---|---|
| `files` | `[project, path]` | `StoredFile { project, path (project-relative), bytes, revision, bundle_version, deleted }` — `deleted` (default false) marks a tombstone |
| `projects` | `slug` | `ProjectManifest { slug, title, bundle_version, content_hash, origin: bundled \| saved \| imported, self_contained, entry_scene?, compatibility?, generation, removed }` — every field added after v8 is serde-defaulted, and `compatibility` is local (`source_slug`, `consumed`, `recovered`, `suppressed`) |

`ProjectStore` (`store.rs`) has three implementations: `IndexedDbStore` (the web),
`MemoryStore` (the fallback when IndexedDB will not open — private browsing, a sandboxed
frame — with the banner "Storage unavailable"), and `DirectoryStore` (native, the test
double; a lock file per project keeps its compare-and-swap honest).

**Migration reads and atomic creation.** `source_snapshot`, `create_project_if_absent` and
compare-and-swap `update_manifest` are the strict, atomic operations the migration contract
needs; the full contract is in [`WEB_MIGRATIONS.md`](WEB_MIGRATIONS.md). `sweep_orphans(known,
protected_prefixes)` keeps the descriptors' exact source/target/fresh slugs and every
recovery prefix (`pong-recovered…`), so no migration or recovery state is ever swept.

**`put` is a compare-and-swap.** Inside one `readwrite` transaction it reads the stored
revision, refuses with `StaleRevision { stored, base }` unless it equals the caller's
`base_revision` (an absent record accepts only 0), else writes `base_revision + 1` and
returns it. A get-then-put across two transactions is forbidden: another tab can commit
between them, and the second write would silently overwrite it. `put` also upserts the
slug's manifest when the store has none (origin `saved`). `remove_file` is the same
compare-and-swap and writes a tombstone — the record kept, `deleted`, empty bytes, one
revision up — so a put that recreates the file names that revision; an absent record at
base 0 gets its tombstone too, at revision 1 with the manifest upserted as `put` does, so
deleting a file only the bundle holds survives a reload (§ Persistence). A stored record
`put` or `remove_file` cannot decode is refused, never read as revision 0 and written over.
`replace_project` and `remove_project` are one transaction each across both stores, the
manifest written last as the commit marker.

**A save is fenced by the project's generation.** Every import, creation at a slug and Reset
moves the slug's `generation` one on, inside its own transaction. A page saves with the
generation its boot read, and `put` and `remove_file` refuse any other with
`StaleGeneration { stored, held }` before they look at a path: a file the page creates anew has
no record, so no revision, to conflict with. A Reset must not start the count over, so
`remove_project` leaves a **removal record** — a manifest at the slug marked `removed`, which
`manifests()` answers apart in `ManifestList::removed` and nothing lists as a project. A page
that boots after the Reset saves at the removal record's generation, and its first save turns
the record back into a manifest. An archive never carries a generation. A manifest whose other
fields will not decode still gives its generation up, so an import can replace that project
and a Reset remove it.

**`replace_project` never moves a revision
backwards**: it stamps every file one above the highest revision any record of the project
held, tombstones included, whatever revision the file carries. An import stamps every file
1, so without this a page still holding the project at revision 1 — a tab from a release
that knows no generation — would save over the import with no conflict; now its
next save is `StaleRevision`, and a path the import dropped is absent, which no non-zero base
matches. A project with a record that will not decode refuses the replacement.
`sweep_orphans(known, protected_prefixes)` at boot removes the files of every slug not in
`known` (the bundled slugs and decoded manifests'), not under a protected prefix (every
`<source>-recovered…` migration copy), and with no manifest record at the moment of the
sweep, decodable or not (an interrupted import); IndexedDB reads those keys in the sweep's
own transaction, so an import another tab committed after this boot read its manifests is
never taken for an orphan. The open project's own manifest-less files are removed at boot
too, and the bundled files load instead: `remove_interrupted_import` looks for the record in
the transaction that deletes, and when another page's first save put one there since this
boot read the manifests, nothing is removed and the boot starts its reads over. Files beside
a removal record are kept and opened, an imported project's at its own URL as well as
a bundled one's — only a page of a release that knows no generation
writes them.

**A boot that cannot read the store stops; it never deletes and never substitutes.** After
a move to a window (§ The editor window) the source's copy is gone and the destination's
boot is the only reader, so every read it makes is strict (`store/boot.rs`, its tests in
`store/boot_tests.rs`). `manifests()` answers `Result<ManifestList>` — the manifests that
decoded and the keys of the records that did not — and a failed read is an `Err`, never an
empty list; `load_project` is an `Err` on any record of that project that will not read or
decode, never a file left out. The boot reads the manifests first and stops with the
"Startup failed: …" status, before the sweep, the unknown-project redirect, the
interrupted-import removal or any write, on: a failed manifest read; a failed or
undecodable record of the opened project; a requested slug that is neither bundled nor
decoded while a manifest would not decode (it may be that one); stored files for the opened
slug with no manifest while a manifest would not decode. One bad record does not lock a
visitor out of the others: another project still opens, and the sweep simply does not run
while anything is undecodable. The sweep's own failure stops the boot too. A boot whose URL
carries `move=1` — a hand-off's destination — does not fall back to the memory store when
IndexedDB will not open: it stops before project selection with "This window could not open
your saved project. Close it and choose "Bring the editor back here" on the page.", and the
saved project is untouched. There is no recovery card: the status is the answer.

`IdbTransactionFuture` (`store/idb_transaction.rs`) turns a transaction's
`complete`/`error`/`abort` events into a future. Every dependent request is issued
synchronously inside the previous request's `onsuccess` — never after an `await`, when the
transaction is already inactive.

### Old paths

The project layout (`docs/PROJECT_LAYOUT.md`) renamed five bundled files from the v5 bundle
on. A visitor's store keeps what it held, and a stored scene or script made before the rename
still names the old paths, so boot lays the bundle's file in memory under each old key such a
file names (`legacy_paths.rs`):

| project | old key (project-relative) | the bundle's file |
|---|---|---|
| `examples` | `assets/images/wood_texture.png` | `assets/sprites/wood_texture.png` |
| `examples` | `assets/sounds/snd_jump.wav` | `assets/sounds/jump.wav` |
| `pong` | `assets/images/ball_8px.png` | `assets/sprites/ball_8px.png` |
| `pong` | `assets/images/paddle_16px.png` | `assets/sprites/paddle_16px.png` |
| `game-template` | `assets/images/ball_8px.png` | `assets/sprites/ball_8px.png` |

The table is exact files, not a prefix, and never grows with the bundle; the new sidecars
have no row.

**The rule.** A row is laid when a live stored record of its project — not a tombstone —
whose path ends in `.ron` or `.rhai`, in any case, contains the row's old key less its
`assets/` (`images/paddle_16px.png`, as a scene spells it) as a plain substring. Nothing
else is read: not the manifest, not its `bundle_version`, since a tab left open across a
deploy saves its old scene after a newer tab has stamped the manifest. A plain substring
over-selects on purpose — a spare key costs nothing, a missed one is a scene that will not
load. A project with no stored files, or whose files are dropped as an interrupted import,
lays nothing.

**The order.** At boot, after the bundle's preload and before the stored records are
laid down: the bundle's bytes go under the old key when the bundle's file is readable and the
old key is absent. Then the records are laid as always, so a stored record at an old key
replaces its alias and a stored tombstone there removes it. The write and remove observers
are installed after, so an alias queues nothing, seeds no chain and is never a stored record:
a later save over an aliased path is the ordinary first put of a bundled-only file, and a
delete of one is a bundled-only tombstone. Nothing is written to the store.

**The cost, stated.** One direction only: nothing puts a visitor's old-key file under the new
key — two keys for one file is a second store invented at boot. A visitor who changed one of
the five files under v4 without saving a scene sees the stock file in the bundle's new scene;
their file is still theirs, at its old key in the `images/` folder, and pointing the scene at
it is one assignment. A file they deleted under its old name is back under its new one. A
pre-rename project shows an `images/` folder beside `sprites/`, and its export carries both
copies. A stored `hello_world` scene's `assets/…` paths are not helped: they never resolved
on the web.

## Persistence: one queue, in write order

`persist::Chains` is target-agnostic and owns no executor. Natively the tests hand-poll its
head; on wasm the layer around it spawns the started operation and feeds the result back,
and the result issues the next. The vfs write observer (`common::vfs::set_write_observer`,
wasm-only) fires once per `vfs::write`; the boot-phase `vfs::insert` never fires it, so
seeding is not a save. Its twin, `set_remove_observer`, fires once for every key
`vfs::remove_prefix` or `remove_file` drops (on wasm only; natively the
filesystem is the only copy), so removed assets, temporary files and pruned samples leave
the store too. Rename reports every destination write and every source removal through
those same observers; the page's file-change drain includes both ends.

**One operation at a time, in write order** (`persist/queue.rs`). Every write is a put and
every removal a tombstone, each its own entry in one FIFO; nothing coalesces, and the next
issues only when the one before it completes. So whatever the store holds when any
operation lands is a prefix of the write sequence — the states a native crash leaves, which
the song's open-time rules (`SONG_FORMAT.md` § How the Conductor panel saves) settle: a save's
final lands whole before the removal of the temporary file it was written from, a Save As's
`.mid` before its sidecar, and a removal after every put written ahead of it. The base
revision is read when an operation issues, never when it is queued. A write behind its own
path's removal waits for it, queued or issued, and lands one revision above the tombstone —
a removal cancelled would leave the store out of write order. A save makes one store round
trip per file, in sequence.

**Rename puts every destination before removing any source**, including across a folder.
If persistence stops between those boundaries, a reload may show a duplicate: that visible
duplicate is the recovery, and neither source is silently lost. A failed head prevents all
later removals; a successful retry finishes the queue. File mutations have no journal and
no undo command.

**Removals are tombstones.** `remove_file(slug, path, base_revision, manifest)` writes a
record marked `deleted` with empty bytes, at the returned next revision, so revisions stay
monotonic across a delete and a recreate. A bundled-only path gets a chain at base zero
and a revision-one tombstone carrying the current bundle version. Each store upserts its
manifest in the same transaction, just as `put` does: the boot would otherwise discard a
tombstone-only project as an interrupted import, and the project picker would miss its
modified state. `load_project` returns tombstones, `seed` records their revisions, and the
boot puts no tombstone's bytes in MemFs and drops its path, the bundled copy with it. A
recreate in the same tab uses revision one without a reseed. A removal that finds a newer
revision — another tab rewrote the file — is dropped with a log line and the queue moves
on, the other tab's write winning, never a conflict. Tombstones grow only with distinct removed names (a song's two temporary paths
are reused by every save).

Path states: **idle** · **in flight** (this path's operation is the one running) · **queued**
(more of this path's operations wait, behind its own or another path's) · **stranded** (its
operation failed with `Backend`/`Unavailable`; the banner "not saved to this browser —
export your project" stands) · **conflicted** (a put met `StaleRevision`, or any save `StaleGeneration`: another tab saved
first; never retried; the banner names the file and says to export before reloading). A
write to a conflicted path issues no put — `MemFs` keeps the bytes for the export.

**Failure is head-of-line.** A stranded or conflicted operation holds the head and nothing
behind it issues, so a save whose final failed never reaches its removals. A stranded head
is retried on `visibilitychange`→hidden and on the next write — a new write is evidence the
tab is alive, which makes the page's Save button the manual retry the failure reason names
("stranded: <path>; press Save to retry").

Two predicates: `is_pending()` is "anything queued, in flight or holding the head" and
feeds the editor's dirty title (through `EditorRunOptions.persist_pending`),
`playground_is_dirty` and the `beforeunload` warning; `has_active()` is "the head is in
flight" and is what a drain awaits. `drain_then_epoch()` retries a stranded head once (the
switch is the visitor acting, as a write is), bumps the write epoch, THEN awaits everything
written before it, bounded at 5 s (a timeout restores the epoch and drives the head again).
A head stranded when the wait ends — the retry failed, or an operation failed under the
drain — refuses the switch naming the path ("… is not saved to this browser — export your
project, then try again"): the page would navigate away from that write and everything
queued behind it. A conflicted head never blocks a switch: its banner asks for the reload.
A write during a drain is refused ("project is being replaced — save again after
the reload") and the message goes on the banner. The page navigates after a replace, and
the boot builds a fresh `Chains`, so no queue survives it.

Listeners: `visibilitychange`→hidden re-issues a stranded head; `beforeunload` sets the
warning while anything is pending. There is no `pagehide` handler: an operation cannot be
issued before the one ahead of it resolves without breaking the write order, and IndexedDB
commits the in-flight transaction on its own.

## The bridge (`bridge.rs`, Stage D)

All paths are project-relative (`assets/scripts/ball.rhai`); the bridge joins the open
project's root and refuses an empty path, a leading `/` or `\`, and any `..` component.
The command channel is a 1024-line FIFO; responses come back in order.
File changes have their own drain, fed by the persistence write and remove observers: a notice never
consumes a command response. The embed polls it and calls the Scripts panel’s registered
hook, which refreshes its list while keeping the selected script and its unsaved buffer.

| export | shape | notes |
|---|---|---|
| `playground_dispatch(line)` | `→ bool` | `false` on a full queue or a whitespace-only line (never dropped, never enqueued) |
| `playground_poll_responses()` | `→ string[]` | drains every response line so far |
| `playground_poll_file_changes()` | `→ string[]` | drains written or removed project-relative paths, both ends of a rename included, each path once; independent of command responses |
| `playground_set_file_mutation_guard(function)` | `(JSON string → string) → void` | registers synchronous file coordination: `{phase: "prepare"/"done"/"failed", removed: string[], renamed: [old, new][]}`; paths project-relative, empty return proceeds and text refuses |
| `playground_is_dirty()` | `→ bool` | command-history dirty — an open API batch holding a command counts, its edits already in the world — OR `is_pending()`; the page confirms before any switch, import or reset, and refuses *Open in a window* |
| `playground_write_file(path, text)` | `→ Result` | through `vfs::write_string`; a `.rhai` write runs the `source_check` hook first, and a refused script is not written |
| `playground_read_file(path)` | `→ Result<string>` | |
| `playground_list_files()` | `→ Result<string[]>` | project-relative |
| `playground_list_projects()` | `→ ProjectEntry[]` | bundled merged with stored; stored wins on a slug clash; `has_stored_files` gates Reset. Each row may carry a structured `migration` (`target`, `fresh`, `needs_migration`, `recovery_available`, `suppressed`, `unavailable_reason`) so the page renders the picker truth table without rederiving store rules. This synchronous call reads the latest stash: the boot's descriptor-only placeholders, or the last `playground_refresh_project_list`. The stored list is a boot snapshot: the first put or removal upserts a manifest the list shows after the next reload |
| `playground_refresh_project_list()` | `→ Promise<ProjectEntry[]>` | the picker's lazy read: reads every migration source/target and baseline **when called**, stashes the states and returns the structured entries. Call it when the picker opens, never during a fresh or unrelated boot |
| `playground_open_project(slug)` | `→ Promise` | drains, then resolves; the PAGE sets `?project=<slug>` and reloads |
| `playground_reset_project(slug)` | `→ Promise` | drains, then resolves; `src/bridge/project_ops.rs` removes an ordinary project, while a migration target is replaced by an empty manifest carrying `suppressed` in one transaction — the source's bytes and the suppression survive later saves. The page reloads |
| `playground_recover_source(target)` | `→ Promise<string>` | `target` names the descriptor from the picker status. Validates the target and the active project (Classic, fresh, or a recovery copy) before draining, then copies the latest complete source state into the first free `pong-recovered[-N]` atomically and with no archive-size limit. It moves only the notice-bearing manifest's `recovered` stamp; the PAGE navigates to the returned slug. A post-drain failure restores the active project's write epoch |
| `playground_export_zip()` | `→ Promise<Uint8Array>` | the open project's `assets/**` plus `project.ron` and a README as zip bytes, with the **live** scene in place of the saved one — the visitor exports the work they are looking at. A snapshot already in flight is joined, not refused, so Export a moment after Play ↗ works. Refused during Play or Pause, like `playground_snapshot`: the live world is the simulation then, and the saved scene would drop the unsaved edits made before Play — stop first. Refuses an archive over 64 MiB compressed or over 64 MiB uncompressed across `project.ron` and `assets/`, mirroring both of the importer's caps |
| `playground_snapshot(generation)` | `→ Promise<{ sceneEntry, bytes }>` | the project archive with the active scene's entry replaced by the live world as RON, every other file kept. Answered on the editor's next frame, 5 s cap, then rejected with "the editor did not answer — is its tab visible?". Refused during Play or Pause, and while another generation is pending. **Reserves the preview as it files**, and clears the reservation if it rejects |
| `playground_set_preview_open(open)` | `→ void` | while true, in-editor Play is refused with "A preview window is open — close it to Play here". The page clears it on `preview-failed`, `preview-closed`, or a window it finds closed — never on silence |
| `playground_import_zip(bytes)` | `→ Promise<string>` | validates and selects the destination (async, over the store), then drains, writes and resolves with the slug; the PAGE sets `?project=<slug>` and reloads — REQUIRED, same slug or not, as for switch and reset. An old source archive lands on the first destination with no manifest or file record and is created with `create_project_if_absent`, never over an existing Classic, fresh Tong or the source; any other archive replaces its own slug. A post-drain failure restores the epoch |
| `playground_archive_slug(bytes)` | `→ Promise<string>` | read-only (`bridge/window.rs`): the exact destination `playground_import_zip` will use, through the importer's validation and the same asynchronous selection. The page **awaits** it, then takes that project's lock before anything is written |
| `playground_storage_persists()` | `→ bool` | read-only (`bridge/window.rs`): whether the store the engine chose at boot keeps edits past the page — `false` for a page that fell back to memory, for the whole life of that page |
| `playground_read_file_bytes(path)` | `→ Result<Uint8Array>` | project-relative binary read through `vfs::read` |
| `playground_aseprite_upload_limit()` | `→ number` | encoded byte limit for Aseprite uploads (64 MiB). The picker uses this export to enable Aseprite uploads and check the size before reading the file |
| `playground_write_file_bytes(name, bytes, replace)` | `→ Result<string>` | validates a song, sample, SoundFont or Aseprite master before writing (`upload.rs`). Returns JSON `{written, kind, destination, referenced_by, sidecar_lost, open_song_replaced}`. Names match `[A-Za-z0-9._-]+`. A song also follows the song path rule in `SONG_FORMAT.md`. For other files, whitespace becomes `_`. Each loader checks its byte limit and validates the contents. MIDI goes in `assets/music/`, samples in `assets/music/imports/`, SoundFonts in `assets/soundfonts/`, and `.aseprite` and `.ase` masters in `assets/sprites/` with lowercase extensions for new files. Replacing a master with an existing exact spelling keeps that path. A taken name returns `written: false` unless `replace` is set. A replaced MIDI file keeps its map in its sidecar (`sidecar_lost` signals a sidecar exists), and the editor updates an open song through its import mailbox (`open_song_replaced`). A successful master import triggers an Assets rescan |
| `playground_sample_references(path)` | `→ Result<string[]>` | every song under `music/` and `ai/music/` whose sidecar names the file at `path`, by its `.mid` |
| `playground_conflicted_paths()` | `→ string[]` | sorted project-relative paths currently in conflicted state |
| `playground_script_errors()` | `→ string[]` | runtime errors recorded by `ScriptRunner` during the current Play session |
| `playground_save_state()` | `→ string` | `{"state": "unsaved" \| "saving" \| "saved" \| "failed", "reason": ""}`: a conflicted or stranded path is `failed` with `reason` naming the first such path in sorted order — **conflicted outranks stranded**, a conflict being terminal while a stranded path retries on `visibilitychange`, on the next write and at a switch — an in-flight or queued put is `saving`, a dirty command history is `unsaved`, and neither is `saved` |

The editor guard receives asset-relative names; `bridge/files.rs` prefixes the project’s asset-directory path before sending JSON, so its `assets/scripts/…` names match `playground_list_files`, file reads/writes and the Scripts panel’s open path.

The file guard is called before the first VFS step, then with `done` or `failed` after the
operation. The Scripts panel refuses a dirty script's deletion and asks to save before its
rename. Once prepared, it blocks saves until the outcome; only `done` changes its save
target, while `failed` keeps the old path. A folder operation lists every affected script.
The guard runs synchronously inside the editor frame, so its rename question uses
`window.confirm`. The page registers it from its `playground-ready` listener, behind a
`typeof` check: every glue export dereferences the module `init()` assigns, so a
registration made before `init()` resolves throws and takes the boot with it.

The engine cannot swap a running project; every switch is a page reload with the query
string naming the slug. An unknown `?project=` redirects to the first bundled project — unless
a stored manifest would not decode, when the boot stops instead (§ The store).

## The preview window

`?mode=preview` on the page URL boots the game-only runtime instead of the editor: no
store, no persistence chains, no write observer, no bridge, no asset preload, and every
save path of its `GameConfig` left `None`, so the preview writes no storage key. It boots
to "Waiting for the editor's snapshot…" and does nothing until the editor's page hands it
an archive.

| export | shape | notes |
|---|---|---|
| `playground_load_preview(bytes, sceneEntry)` | `→ Result` | unpacks the archive through the importer's full validation, keys every file under the project root, and starts the game on `sceneEntry`. Refused when one is already loaded — one runtime per page. `Ok` means **scheduled**, not running |
| `playground_preview_state()` | `→ string` | `"booting"` until the first frame has actually stepped, then `"running"`; `"failed: <text>"` from a scene that would not load or the renderer's boot-status failure |
| `playground_preview_pause()` | `→ bool` | toggles; returns the new paused state |
| `playground_preview_restart()` | `→ Result` | reloads the scene from the top and clears the pause; `Err` when nothing is loaded |

The preview loads the scene entry it is handed and never infers one from the archive.
Stop is the page closing the window; the `pagehide` guard already latches the loop for
good. A hidden document gets no animation frames, so both pages install
`engine_core::web::install_hidden_frame_pump`: while a tab is in the background a 100 ms
timer drives its frames through a user event instead. The editor's page needs it most —
opening the preview window hides the editor's tab before the frame that answers the
snapshot — and on a page that is already hidden the pump starts as soon as there is a loop to
wake.

The same timer drives an **idle** editor. Once half a second passes with no input event
and no mouse button held, an editor in Editing or Paused stops re-arming animation frames
and the pump takes over at its 100 ms cadence; the countdown is cleared by any input, and
the first input after idling wakes the ordinary loop on that frame rather than at the
pump's next tick. Only an editor host asks for this (`GameContext::set_idle_throttle_ok`),
and only while no simulation is running — the engine's own time freeze outside Playing
already means nothing is animating — so a game window and a play session keep their full
frame rate. A `resize` or a `RedrawRequested` is window management, not input, and never
wakes it. The numbers it moves are in § Budget.

## The editor window

A Playground project is open in one page at a time, and moving the editor to a window is a
navigation, not a transfer. The site's half is `playground-project-lock.ts` and
`playground-window.ts`; the engine's is two read-only exports, the strict boot of § The
store, and the dirty flag's open-batch term.

**The lock.** Every Playground editor boot — the page, the window, a reload — asks for the
Web Lock `beinsiculous.playground:<slug>` with `ifAvailable`, in the embed's own script,
before `wasm.default()`: nothing has been read from the store yet. The callback's promise
never settles, so the lock lasts the document's life and the browser releases it when the
page goes, whatever the path. No page ever waits in the lock's queue. The slug is fixed
first: without `?project=` the embed fetches the bundle's `projects.json`, takes its first
slug and writes `?project=` onto the URL, so the engine opens the project the lock names; a
list that fails, takes over 10 s, is empty or will not parse stops the page on "The project
list did not load — Try again". Not granted, the page shows the owner card — "*pong* is open
in another tab or window. Close it, then Try again." — with **Try again** (the same request
once more) and **Close this page** (a window closes itself; a tab goes to the plain parked
card). A grant is kept for the document, so a retried boot never asks twice. A page whose
engine fails to start keeps its lock until it is closed. Where the browser has no Web Locks,
or refuses them, the page boots as before and *Open in a window* is disabled with its reason
in the bar: the one-page guarantee holds among pages that have the API.

**The move.** *Open in a window ↗*, beside Play ↗, is enabled at `playground-ready` when the
page holds its lock and `playground_storage_persists()` is true ("This browser is not
keeping your edits, so the editor cannot move — it would lose them" otherwise). On a click:
1. Synchronously: dirty (the engine's flag, pending persistence, or the Scripts panel's
   buffer) → "Save first — the window opens the saved project"; an import, archive import,
   reset or switch in flight → "Wait for the import to finish"; this page's Play preview open →
   "Close the preview window first — it stays with this page" (its reservation names this
   tab, so the window could not re-take it). Otherwise `window.open(
   'about:blank', '_blank', 'popup,width=1280,height=800')` — always a new, unnamed window;
   a blocked popup shows the static alert with *Try again* and nothing else happens.
2. An inert "Moving the editor to its window…" panel covers the page, and one read-only
   `selection` line goes through `playground_dispatch` with its own place in the response
   queue. The bridge answers in the order it accepted, so its answer means every command
   accepted before the click has run; nothing waits on an animation frame, which a hidden
   tab never gets. Dirty again, the line refused, or no answer in 5 s → the window closes,
   the panel goes, and the bar says which.
3. `playground_open_project(slug)` — the project switch's drain. Rejected → the window
   closes and the banner shows the error, as for a switch.
4. The window closed meanwhile → this page goes to `/playground/?project=<slug>&move=1`.
   Otherwise the window goes to `/playground/window/?project=<slug>&move=1` and this page to
   `/playground/parked/?project=<slug>`. The panel carries **Reload this page** for a visitor
   who stops that navigation: after the drain this page cannot save again.

**A canvas text field mid-edit** — a name typed and not yet committed — is not a dirty
document, and clicking a bar button does not commit it, exactly as with a switch, Export or
a reload: the window opens the saved project.

A boot that arrives with `move=1` may find its source still unloading, so it says "Moving the
editor…" and asks again every 100 ms for at most 5 s — a bounded count of `ifAvailable`
requests, never a queued one — before the owner card. The embed strips `move` at
`playground-ready`, so a reload is an ordinary boot. Such a boot never falls back to memory
(§ The store).

**The window** (`/playground/window/`) is an ordinary editor page in the `windowed` layout:
it takes the lock, boots, edits, saves and switches project. Its bar has no *Open in a
window*; its note says "To move the editor back: close this window, then choose "Bring the
editor back here" on the page."

**Coming back.** The parked page (`/playground/parked/`) listens to nothing and decides
nothing. **Bring the editor back here** goes to `/playground/?project=<slug>&move=1`: with the
window closed the editor starts; with it still open, the boot asks for its 5 s and then shows
the owner card. Nothing is asked of the window and nothing is taken from it.

**The fenced import.** An archive is read for its slug first (`playground_archive_slug`).
When it names a project other than the open one, the page takes that project's lock with
`ifAvailable` and imports inside it — refused with "*X* is open in another tab or window —
close it before importing over it" when another page holds it.

**Without the lock.** A page in a browser with no Web Locks is fenced by the project's
generation (§ The store): after an import or a Reset elsewhere its next save is a conflict.

**Not fenced, stated.** A page of a release that knows no generation runs its own code
until that tab reloads, and that code checks revisions alone: its saves over an import meet
`StaleRevision` for each path the import or the store still holds a record of, a file it
creates anew is accepted, and a Reset or an import with no files between two imports leaves
no revision to stamp above. Such a release also lists a removal record as an empty project,
which matters only if the site is rolled back to one. Nothing
reserves the window's turn either: a second tab whose *Try again* lands between the source
parking and the window asking gets the project, and the window shows the owner card;
everything is saved, and closing that tab and *Try again* in the window finishes the move.

**A Rust game's editor page** stores nothing, so it takes no lock and parks nothing. Its
*Open in a window ↗* opens `/playground/<slug>/window/` — a new window every time — as a
second, independent editor that starts from the game's own scene; the page keeps running.

## Preferences

Editor preferences (camera, grid, panel layout, UI scale) persist through `save_store` under the
localStorage key `beinsiculous.playground.editor_prefs`, the same JSON document the native
`editor_prefs.json` holds. The editor writes on a **settle rule**: once the preferences have
been unchanged for 0.5 s of frame time (a pan writes once, after the hand lifts), plus an
immediate write on the Play transition (with the editing camera, before the game camera
takes the viewport), after Stop, and on exit. Nothing is written during Play or Pause.

The `ui_scale` key is `"follow"` (also the default when absent), or a numeric percentage.
View → UI Scale offers Follow the display and 100, 125, 150, 175 and 200 %. Follow shows
the live display percentage. Larger text and Smaller text show their Ctrl++ / Ctrl+- shortcuts
beside the menu rows; Follow the display shows Ctrl+0. Ctrl+= also increases the scale.
The number pad’s Ctrl+Add and Ctrl+Subtract work too. The browser may take Ctrl++ first, so the menu is the path that always works. Fonts and
layout scale together; a 1024 px window at 200 % uses the dock's narrow layout.

The `current_folder` key saves the asset browser’s folder relative to the asset root;
`""` means the root and is the default for older preferences. A saved folder that no
longer exists falls back to the root.

The `groups` key saves each tab group's `position`, `size`, `collapsed`, ordered `panels`,
`active` panel and `hidden` panel ids. Scene stays outside those groups. Older `panels`
records are read into the default groups: the first visible member in registration order
supplies size, collapse and active tab; size clamps to the group's largest member minimum.
An all-hidden legacy group keeps its default size and primary tab, expanded but hidden.
Unknown ids are skipped; newly registered panels missing from the file join their default
groups with default visibility. New saves write `groups` and omit the old `panels` key.
Window and each tab's context menu offer Move to, Group with and Show or Hide, plus Window's
Reset Layout; browsing a Window row changes nothing. A tab dragged past a few points becomes
a chip under the pointer. Drop on the left half of the first tab to put the panel first,
or use the insertion bar to see which tab it would follow. A narrow side tab accepts the
drop after that group's active panel. Near the dock's edge, a band named Left, Right, Top
or Bottom marks a new group. Escape or releasing outside a target leaves the layout as it
was. The Window menu offers moving and grouping by keyboard. A sample dragged from Assets onto the
Conductor's tab brings the Conductor forward for the drop. F6 reaches the tab strips; arrows walk tabs, Enter activates, Menu/Shift+F10 opens
the actions and Escape leaves the menu, then the strip. Window size pressure changes only
effective allocations; the saved sizes return when the window grows.

## Export and import

The archive layout, the song round trip, import validation and the failure contract are in
[`WEB_MIGRATIONS.md` § Export and import](WEB_MIGRATIONS.md#export-and-import).

## Acceptance

Run these by hand in a real browser against a staged deploy before each playground
release, and record the result in the pull request. The boot gate covers the status mirror
and clipboard round-trip, but not a screen reader's speech; every row still needs a real
keyboard, pointer and audio device, and the editor inside a page is where the engine's
input path can break in ways no headless test sees.
`/playground/` is also the only surface the engine shares with a page that has its own
shortcuts, its own scroll and its own zoom.

| check | what to do, and what passing looks like |
|---|---|
| Browser shortcuts | With the canvas focused, press Ctrl/Cmd+S, Ctrl/Cmd+O, F5 and Ctrl/Cmd+W; then repeat with the focus on the page instead. Record which ones the page swallows — winit suppresses the browser's own default for the keys the canvas handles, and the tab-closing ones cannot be suppressed at all. Either way no work is lost: a reload or a close with anything pending asks first ("Changes you made may not be saved") |
| Focus into the canvas | Click the canvas. The editor's shortcuts work, and typed characters reach the focused field, drawn with the focus ring around it |
| Focus out of the canvas | Click the command input, the project switcher, or any chrome outside the canvas, then press the editor's shortcuts. The keystrokes go to that element and nothing reaches the game or the scene |
| Tab traversal | Click one inspector text field, then Tab and Shift-Tab. Focus moves exactly one field per press, wraps at the last field to the first (and the reverse for Shift-Tab), and the focus ring follows it |
| Audio activation | Load a project with sound and wait: the page starts silent. The first click or key press enables audio, and a preview window's sounds play from then on |
| Resize | Drag the browser window and open and close a panel. The canvas re-lays out, and the pointer still maps to the same world point — click a sprite where it is drawn, not where it was |
| Zoom | Browser page zoom (Ctrl/Cmd with `+`/`-`, and Ctrl/Cmd with the wheel), then the editor's own wheel zoom over the viewport. The canvas stays aligned under the pointer, and a gentle trackpad scroll does not compound into a hard zoom |
| The song preview after the first gesture | Open a project, import a `.mid` with "Import a song, sample or SoundFont" and send `song open music/<its name>` from the command input — the Conductor panel's Songs list opens it too, but that click on the canvas would be the first gesture — and before clicking the canvas send `song play`: the transport says "Playing · waiting for the first click" and nothing sounds. Click the canvas: the song is heard, the playhead moves, and Space (with the Conductor panel focused) stops it. The playhead may lead the sound by the browser's own output buffer, which the engine cannot measure |
| Play hears the saved song | Save the song, play the preview, then press scene Play: the saved song plays as the game's music from the session's first frame. Stop: the music stops, and the transport's Play hears the document again |
| An imported sample travels | Import a `.wav` with "Import a song, sample or SoundFont", Rescan Assets, drop it on the Conductor panel, give it and the song an author and a license, press Trigger while the preview plays, Save, reload the page and reopen the song: the sample plays. Export, import the archive back, and it still plays |
| Status announcement and Copy | Cause the same status-bar error twice, then two errors in one frame. A screen reader announces every full text in order, prefix included, from the error-only live region; ordinary save/load messages stay with their existing page regions. Tab to **Copy editor status** and press Enter: the clipboard holds the latest nonempty status, even after its canvas display expires, and visible feedback confirms the copy without moving keyboard focus. A clipboard refusal is announced and shown rather than reported as success |
| Canvas controls and screen-reader walk | Focus the canvas with a screen reader running. Press Ctrl/Cmd+Shift+M to enter the Conductor, Tab between Transport and Sidebar, walk buttons/fields/Trigger with arrows, and press Enter to edit a text or number field: the hidden DOM twin and polite live region announce the panel, full control name, role, value, and disabled/invalid/section state (and concise value updates while editing). Tab into Inspector fields (including Vec2/Color and invalid input) and verify each field speaks with its component name; click Hierarchy, walk rows with Up/Down, collapse/expand with Left/Right, press F2 to rename, then Escape to return arrow keys to the scene. Tab away from the canvas and back: refocusing the canvas replays the active control without stale speech. Ordinary canvas status-bar confirmations speak once without duplicating `#editor-status` errors or `#save-status-announcement` |
| Typing stays in its field | With a script open in Scripts, and with an inspector text field focused, type Delete, Ctrl/Cmd+Z, letters and spaces. The scene does not change: no entity is deleted, no tool shortcut fires, no undo runs |

## Budget

Four numbers decide whether "lightweight" means anything, all measured on an ordinary
laptop with a cold cache. Only the first is a build artifact and can be read off a
rebuild; the rest need Jesse's browser, and the rows say so until he has run them.
Each is recorded with the measurement it came from so a later regression is visible
rather than felt.

| number | what it covers | recorded |
|---|---|---|
| download size | `game_bg.wasm` of the playground bundle — the `wasm size:` line `scripts/build_wasm.sh` echoes. The only one of the four with a hard gate: `--kind playground` exits non-zero past `PLAYGROUND_SIZE_BUDGET_MIB` at the top of that script | 10.61 MiB (v2, 2026-09-12); 11.11 MiB staged 2026-10-20, when the audio crate's song seam put rustysynth in every bundle (+0.50 MiB); 11.83 MiB at 8929cd6 (2026-10-21, the song document and its JSON derives, +0.54 MiB), when Jesse raised the budget from 12 to 16 MiB for the Conductor panel's two remaining batches |
| time to an editable scene | navigation to the first keystroke an inspector field accepts | pending Jesse's measurement |
| idle CPU | an editor tab left alone in Editing, after the idle throttle has engaged — the number the throttle exists to move | pending Jesse's measurement |
| memory with a preview open | the editor tab plus a `?mode=preview` window on the same project, as one browser-task-manager reading | pending Jesse's measurement |

The idle-CPU number is the one to read twice. An editor with nothing happening stops
asking for animation frames once half a second passes without input, and wakes on the
frame the next input arrives; a reading taken during a drag, a resize or a play session
is a different number from one taken on a still window, and only the still one is the
measurement this row is for.

### The slowest connection a page is built for

**1 Mbit/s**, ruled by Jesse on 2026-12-23. A file's download is given up and
tried again when it takes longer than its size at that speed, and never sooner than 30 seconds. It
is one constant, `SLOWEST_BYTES_PER_SECOND` in `crates/engine_core/src/fetch_retry.rs`. On a slower
connection the largest files fail after three attempts and the page says which.

Every bundle takes this boot when it is next rebuilt. A game also fetches its SoundFont after its
first frame, with "Loading music…" on the status line until it lands.

### Sample-heavy song save

Playground v9's Examples project on Iroh (Ryzen 9 9900X, Linux, 2026-12-07).
Five saves per browser each copied the same MIDI and sidecar to a fresh path
with eight distinct two-second mono PCM WAVs at 44.1 kHz and 16-bit (1.35 MiB
total). Timing started at Enter on the Command panel's `song save <path>`
and ended when `playground_save_state()` returned `saved` after `saving`.
IndexedDB held all eight copied samples at every destination.

| Browser | Five saves (ms) | Median (ms) |
|---|---|---:|
| Chromium 151.0.7922.34 | 394, 82, 112, 104, 122 | 112 |
| Firefox 153.0 | 229, 230, 226, 250, 230 | 230 |

Every save on this desktop finished within one second.
