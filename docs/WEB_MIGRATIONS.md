# Web Playground — migrations, preserved projects and recovery

This is the detailed contract for the playground's bundled compatibility relationship. The
main guide is [`WEB_PLAYGROUND.md`](WEB_PLAYGROUND.md); this page owns the migration, recovery
and archive rules so neither guide grows past its line ceiling.

## Descriptors and the build

A playground bundle may declare a relationship between a bundled source project and a fresh
one. The build flag is repeatable:

```sh
scripts/build_wasm.sh crates/playground playground --kind playground --version v9 \
    --project examples=Examples=examples \
    --project pong=Pong=crates/playground/assets/projects/pong \
    --project tong=Tong=crates/playground/assets/projects/tong \
    --project game-template="Game Template"=../games/game-template \
    --migration 'pong-classic=pong=Pong Classic=tong'
```

Each descriptor is `target=source=title=fresh` with at most four `=`-separated fields, so a
title may contain spaces. `scripts/build_migrations.py` validates every descriptor **before
compilation and copying**, then writes `assets/migrations.json` beside `projects.json` after
the projects are staged:

```json
[
  {
    "target": "pong-classic",
    "source": "pong",
    "title": "Pong Classic",
    "fresh": "tong",
    "entry_scene": "assets/scenes/pong.scene.ron",
    "files": ["assets/scenes/pong.scene.ron", "assets/scripts/…"]
  }
]
```

It refuses a target that is not a valid slug or names a bundled project, a source or fresh
slug that is not a declared `--project`, a duplicate target or source, a source with no
`assets/` tree or no scene, and a malformed spec. The entry scene is the source's actual
sorted-first direct-child `assets/scenes/*.scene.ron`; `files` is every source file,
project-relative and sorted. A build without `--migration` carries no `migrations.json`. The full bundle manifest
still lists every copied source file and `migrations.json` itself.

## The product rule

Tong (`?project=tong`) is independent: it never migrates or reads the old Pong project and
works while Pong is corrupt, locked, missing its assets or over quota. A saved source project
becomes the stored-only **Pong Classic** exactly once, when the visitor opens its old URL or
the Classic's picker entry. Later source writes are never merged: they announce a copy and
**Recover as a copy** creates `pong-recovered`, then `pong-recovered-2`, and so on. Ordinary
migration, recovery and reset never write the source's records.

**v9 carries this relationship live.** Pong Classic is the preserved project, not a rollback
target: v9 is forward-fix-only for project data, and the site keeps the v8 bundle deployed only
for pages opened before the cutover. Only the `pong` source's records can be recovered as a copy;
no earlier state of Pong Classic and no unrelated project has a recovery path. The migration,
recovery and reset rules below leave that source's records in place.

## Boot decisions

`migrations.json` is parsed after `preload_assets` succeeds. A boot builds migration state
only when the requested slug is a descriptor's source or target; fresh Tong and every
unrelated project perform **no** legacy `source_snapshot` call and **no** baseline file read.
The initial project listing uses descriptor-only placeholder states (no store or baseline
read); `playground_refresh_project_list()` reads the real states when the picker opens.

The boot reads the target first. Then:

- **No saved source manifest or no source file/tombstone record** — the old source URL
  redirects to the fresh slug, and no Classic is created.
- **A requested target with a decoded, unsuppressed manifest** — opens ordinarily, even when
  the source is unreadable. It never redirects to itself.
- **A target whose snapshot read fails** — is not absent. The boot stops with an error before
  any write, whether the source or the target URL was requested; conditional creation is
  never attempted over it and the broken target is never the redirect.
- **Saved source, no target** — the source records are laid over the complete bundled
  baseline, the selected legacy `images/` aliases are materialized, and
  `create_project_if_absent` installs the complete self-contained Classic on the merged
  project's sorted-first direct-child `.scene.ron`; other `.ron` scenes use the old loader fallback;
  the page reloads onto
  `?project=pong-classic`.
- **Concurrent migrators** — the loser meets `AlreadyExists`, changes nothing and opens the
  winner; a save between the two attempts is never lost. A winner committed after an initially
  absent, readable target may cause the reload onto it.
- **An existing target** — never overwritten. Comparing the current source stamp with the
  Classic's `consumed` and `recovered` stamps says unchanged (open normally) or changed (open
  the Classic and expose the recovery action).
- **A requested target that is available but file-only** — keeps its records and redirects to
  fresh Tong; it is never opened or overwritten.
- **An explicit Classic reset** — `replace_project` writes an empty manifest carrying
  `suppressed`, in one transaction, so the source never auto-migrates again and later saves
  keep the marker.
- **An unreadable source or an incomplete baseline** — the source's bytes stay, automatic
  migration/recovery reports unavailable in the picker's structured status, an existing
  Classic still opens, and fresh Tong always works.

A source stamp is the sorted `(path, revision, deleted)` records, not file bytes or a hash:
store mutations advance revisions, so equality is the exact source-change test and a
manifest-schema addition cannot cause false divergence.

## Self-containment and entry scenes

`self_contained` and `entry_scene` are portable; `compatibility` (source slug, `consumed`,
`recovered`, `suppressed`) is local and stripped from archives. A stored-only project is
always treated as self-contained — its bundled root is removed from the VFS before its
snapshot is laid — even when a v8 writer dropped the metadata; an imported archive is whole
even when it kept a bundled slug. Only an ordinary bundled project's saved edits are laid as
an overlay.

Migration and recovery record the merged copy's sorted-first direct-child `.scene.ron`;
subfolders do not participate, and plain or uppercase `.ron` scenes use the unchanged
`SceneLoader::first_scene_in` fallback. A stored entry is usable only when it is a safe
project-relative path under `assets/scenes/` ending in `.scene.ron`. Absolute paths, backslashes,
`..` components, drive prefixes and other roots are never trusted input: an archive carrying one
is refused as an invalid manifest, and a stored unsafe value is ignored at boot in favour of the
sorted first live scene. A safe entry that is absent or tombstoned keeps that same fallback.

## Recovery

`playground_recover_source(target)` names the descriptor's `target` slug. Before draining,
the export validates the target and the active project's eligibility:

- active Classic — recover its descriptor and clear its own notice;
- active fresh project — allow the descriptor's explicit action, including after a reset
  suppression, and update the target/suppression marker whose status the fresh row carries;
- active `<source>-recovered[-N]` — allow its descriptor and clear that active copy's own
  notice;
- an unrelated active project or an unknown target — refused before the drain, without a
  store write.

The copy is built from the latest complete source snapshot over the bundled baseline, laid
onto the first free `<source>-recovered[-N]` by `create_project_if_absent` (atomic, no
archive-size limit), and returned to the page as the exact new slug for navigation.
`record_recovered` then writes only the notice-bearing manifest:

- an existing `compatibility` keeps its `consumed` and `suppressed` and gets
  `recovered = current stamp`;
- a manifest that lost its compatibility record (an import, or a v8 writer) gains one with
  the descriptor's `source_slug` and `recovered = current stamp`; `consumed` may stay `None`;
- the source and the Classic's files keep their bytes and revisions.

The recovery's manifest write is compare-and-swap against the record just read, in one
transaction. A concurrent reset or removal makes that recovery retry against the latest manifest
or stop when none remains; a stale recovery cannot restore an old suppression state or resurrect
a removed project. Three failed swaps leave the current record intact and log the conflict.

Every stored recovery copy of a descriptor gets its own picker row, compared with its own
`consumed`/`recovered` metadata, so a copy's later notice clears after the next copy. Fresh
Tong continues to carry the target's status for the suppressed explicit action; source rows
stay hidden.

## Reset, drain and failure cleanup

Resetting the Classic writes the empty suppression marker atomically; resetting an ordinary
project removes it. Both validate their argument before draining. Every error after a
successful `drain_then_epoch` calls `restore_epoch` and `drive_started_operations` before
rejecting, so the active project keeps saving; success keeps the drain in place for the
page's navigation. An error leaves source and target files unchanged. The import path uses
the same cleanup.

## Archives

An export strips the local `compatibility` record and keeps `self_contained` and
`entry_scene`. An import of an old source archive is canonicalized to the first destination
with no bundled manifest, stored manifest or file/tombstone record — `pong-classic`, then
`pong-recovered`, `pong-recovered-2`, … — and created only if that destination is absent; it
never lands on fresh Tong or overwrites an existing Classic. A manifest-less Classic or
recovery occupant is taken, not selected again after every reload. Exhaustion returns an
error, never an already-taken fallback slug.

The fence and the importer use the same asynchronous selection over `source_snapshot`, so a
read or decode error cannot prove a candidate free and is returned. `playground_archive_slug`
is therefore a `Promise` the page awaits; `playground_import_zip` retains conditional
creation for races, answering an `AlreadyExists` race by asking for a reload rather than
overwriting. Ordinary non-source archives keep their own slug and replacement behavior.

Old archives materialize only the legacy aliases their live `.ron`/`.rhai` entries name,
using the same selection as boot; an archive's own old-key file wins. The materialized
aliases count against the same 64 MiB decompressed budget as the archive's entries.

## Redirects

A migration redirect replaces only the `project` query parameter. `move=1`, its
position-independent encoding, and every unrelated parameter survive; a duplicate `project`
key is dropped rather than duplicated.

## Bridge changes for the site (Batch 4)

- `playground_recover_source(target)` — see Recovery. The page passes the descriptor's
  `target` slug from the picker status.
- `playground_archive_slug(bytes)` returns `Promise<string>`; await it before taking the
  destination's Web Lock.
- `playground_refresh_project_list()` returns `Promise<ProjectEntry[]>`; call it when the
  picker opens, not during fresh Tong boot. The synchronous `playground_list_projects()`
  keeps returning the latest stash.

## Export and import

`playground_export_zip()` is a Promise, and the scene it carries is the live world, not
the file on disk: the acceptance test is "exports their work", and the saved scene would
drop the very edit the visitor previewed. The song open in the Conductor panel travels the same
way: its MIDI file and sidecar as the document holds them, at the song's own path or the
default a never-saved song would take, over the saved ones; every other file travels as it
is. For the same reason it is refused during Play or
Pause — stop first. Projects export and import as standard zip
archives (`<slug>.zip`). This is the layout
[the template repo](https://github.com/beinsiculous/game-template) conforms to, and it goes
both ways: an export drops on a clone of the template with
`rm -rf assets/scenes assets/scripts && unzip -o <slug>.zip -x README.md -d .`
(the `rm` is load-bearing — the template's own `main.scene.ron` would otherwise sort ahead of the
export's scene and be the one loaded; the `-x` too — every export carries a `README.md` and
`unzip -o` would replace the clone's own), and a clone goes back to the browser with `zip -r <slug>.zip project.ron assets`
followed by Import project on `/playground/`.

```
<slug>.zip
├── project.ron     # the ProjectManifest
├── README.md       # generated: the title and the docs URL
└── assets/         # scenes, .sheet.ron sidecars, scripts, images, sounds, fonts, locales
```

**A score is edited outside the browser.** The playground cannot start another program, so
it has no MIDI Evil to hand a song to: a song's score is edited by the file round trip.
Export project, open the song's `.mid` from the archive in MIDI Evil, export it there, and
bring the exported `.mid` back with "Import a song, sample or SoundFont", replacing the file
of the same name. The song follows the new score with its map kept — at its next open, or at
once when it is the Conductor panel's open song — and the track diff's lines name every part the
new score no longer plays as written. The desktop editor hands a song to MIDI Evil itself
([`EXTERNAL_TOOLS.md`](EXTERNAL_TOOLS.md#midi-evil-the-contract-across-the-crossing)).

**Migrated archives.** An export strips the local `compatibility` record and keeps
`self_contained` and `entry_scene`. Old source archives are canonicalized to the first
destination with no manifest or file record and created only if free; the alias, budget and
fence rules are in [`WEB_MIGRATIONS.md`](WEB_MIGRATIONS.md).

### Validation

On import, the archive is validated in order before touching any persistence store:
1. Archive file size is capped at 64 MiB and refused before parsing.
2. Entry names are normalized: `\` becomes `/` and a leading `./` is stripped.
3. Directory entries are skipped.
4. Traversal is refused (any `..` component, leading `/` or `\`, or drive prefix).
5. The name is made canonical — `.` segments and repeated `/` dropped — so `assets/./x` is stored as `assets/x`, the key a scene uses.
6. `README.md` at the root is skipped.
7. A canonical name that repeats is refused.
8. Every other entry must be `project.ron` or lie under `assets/`; any other root entry is refused naming the entry.
9. Cumulative decompressed bytes across entries are capped at 64 MiB as entries are read (`Read::take` at the remaining budget; exceeding the budget refuses).
10. `project.ron` is required, parsed as `ProjectManifest`, and its `slug` must pass slug validation (`^[a-z0-9_-]{1,32}$`).
11. Every `*.sheet.ron` runs through `engine_core::sheet_file::parse_sheet_file`.
12. Every `*.scene.ron` runs through `SceneLoader::parse` followed by dry-run instantiation via `SceneLoader::instantiate(&data, &mut World::new(), &mut HeadlessAssets::new())`.
13. Every `*.rhai` runs through `engine_core::scripting::check_source` for param header and Rhai syntax validation.
14. Every final `*.mid.ron` parses as a song sidecar (`music_midi::parse_song_file`) and has its `.mid` beside it in the archive, and every final `*.mid` opens with `MThd`; either failing refuses the archive (`ArchiveError::InvalidSong`). A `.new` an older project's save left beside its song is no song's file, and travels as any other.

### Failure contract

A refused archive touches nothing; a failed `replace_project` restores the epoch and the current project keeps saving — a save attempted during its drain window was refused, as on switch and reset, and is re-issued by saving again.
