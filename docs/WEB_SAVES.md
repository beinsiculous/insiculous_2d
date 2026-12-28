# Web Saves — the localStorage contract

The engine and the website (`beinsiculous.com`, repo `insiculous_web`) share
one origin, so **localStorage is the integration surface** for player
progress. This document is the contract; the site's readers
(`insiculous_web/src/lib/games-achievements.js` and `games-scores.js`), its
versioned backup writer (`games-backup.js`) and the engine's save-store seam
(`crates/engine_core/src/save_store/mod.rs`) conform to it. Settled on
beinsiculous/insiculous_2d#17.

## Keys

One key per game and per document type. `<slug>` is the site's
`public/games/<slug>` directory name:

| Game repo | Slug | Former slug |
|---|---|---|
| pong | `tong` | `pong` |
| breakout | `food-pyramid` | `breakout` |
| space_invaders | `toast-busters` | `invaders` |
| snake | `bratdog` | `snake` |
| asteroids | `meatieroids` | `asteroids` |
| frogger | `chicken-coop` | `frogger` |

| Key | Contents |
|---|---|
| `beinsiculous.games.<slug>.achievements` | Achievement unlocks |
| `beinsiculous.games.<slug>.scores` | High scores (Pong writes none — versus play has no single score) |
| `beinsiculous.games.<slug>.input` | Player input bindings |
| `beinsiculous.games.settings` | Studio-wide audio, visual/accessibility, and preferred-locale settings |
| `beinsiculous.games.<slug>.settings` | Optional per-game sparse A/V overrides and custom gameplay preferences |
| `beinsiculous.games.<slug>.players` | Optional local roster and seat choices |
| `beinsiculous.games.<slug>.progress` | Optional per-game tier/level unlock progress (currently `food-pyramid`) |

Keys are deliberately separate per game and per document type (the site's
`myfort-store.js` precedent: sharing a key lets one document migrate into
another when either changes shape).

### Former keys — a renamed game

When a game's slug changes, its players' progress sits under the **former**
slug's keys. The game names them with `GameConfig`'s former paths
(`with_former_achievement_save_path`, `with_former_score_save_path`,
`with_former_input_settings_path`), and the engine reads them at boot:

- **achievements and scores** — the former document is unioned into the new
  key's with the same merge a save uses (earliest `unlocked_at` per id; scores
  deduplicated, ranked and kept ten per mode). The first save writes the union
  to the new key.
- **input bindings** — read only when the new key is absent, and then written
  to it at that boot. A present new key wins even when it does not parse or is
  at another version — it gives the defaults, as it always has.

**The engine never writes a former key**, so a tab still running the old
bundle keeps working against it, and whatever it saves there is folded in at
the next boot of the new one. The site reads both keys for display. A renamed
game's editor bundle keeps its preferences under its former slug
(`beinsiculous.playground.<former slug>.editor_prefs`) until that bundle is
next shipped; the key moves with the bundle.

The Web Playground (`/playground/`) stores editor UI preferences under the
`beinsiculous.playground.editor_prefs` key via the same `SaveStore` contract
— the same JSON `EditorPreferences` document the native `editor_prefs.json`
holds, written on the editor's settle rule. The project files themselves live in
IndexedDB, not in `SaveStore`; `docs/WEB_PLAYGROUND.md` is that contract.

A Rust game opened in the editor at `/playground/<slug>/` keeps its own editor
preferences under `beinsiculous.playground.<slug>.editor_prefs` — one key per
game, because the preferences carry the camera. That session writes nothing
else: none of the `beinsiculous.games.<slug>.*` keys above are set, so no board
on the site records an editor session.

## Values — byte-identical to the native save files

Every value is exactly the pretty-printed JSON the engine writes natively
(`saves/<game>_achievements.json` etc.). There is no web-specific format and
no migration: the engine's save/load code runs unchanged on both targets, and
`GameConfig`'s save-path strings double as the localStorage keys on wasm.

### `.achievements` — `SaveFile` (`crates/engine_core/src/achievements/mod.rs`)

```json
{ "unlocks": { "<achievement id>": { "unlocked_at": 1724700000 } } }
```

`unlocked_at` is unix **seconds**. The save carries ids only; the site
prettifies ids for display.

### `.scores` — `ScoresFile` (`crates/engine_core/src/scores.rs`)

```json
{ "modes": { "<mode>": [ { "score": 123, "at": 1724700000 } ] } }
```

Per mode: at most 10 entries, sorted score-descending, ties oldest-first.
Mode strings are game-defined (lowercase, stable — e.g. `"single"`,
`"coop"`, `"versus"`). `at` is unix seconds.

### `.input` — `SettingsFile` v2 (migrates v1 on read) (`crates/engine_core/src/input_settings_io.rs`)

```json
{ "version": 2, "players": [ { "pad": 0, "bindings": [ { "action": "...", "sources": [ ... ] } ] } ] }
```

The site does not read this key; it exists so bindings survive a reload. A
renamed game's engine reads its former key when the new one is absent. Legacy
v1 files (where left-stick movement was implicit in `move_x`/`move_y`) preserve
that analog fallback separately from digital action bindings, and save as v2 so
older v1 writers refuse to overwrite explicit axis removals.

### `.settings` — `StudioSettingsFile` / `GameSettingsFile` v1 (`crates/engine_core/src/user_settings/`)

`beinsiculous.games.settings` stores studio-wide audio/visual/locale preferences
shared across every game on the origin (`master_volume`, `music_volume`,
`sfx_volume`, `muted`, `bloom_enabled`, `bloom_intensity`, `screen_shake`,
`preferred_locale`, plus forward-compatible `extra` fields). Optional per-game
`beinsiculous.games.<slug>.settings` holds sparse A/V overrides and raw JSON
`custom` gameplay entries. Both sit under the `beinsiculous.games.` prefix so
they inherit `fenceGameSaves()`, stay outside `/profile/`'s progress backup,
preserve unknown `v1` keys, refuse to overwrite newer/corrupt schemas unless
explicitly replaced, and perform field-level read-validate-merge-write (flushed
synchronously on `pagehide` when backoff-pending; native uses non-blocking
advisory locks, while browser `localStorage` has the same simultaneous-instant
multi-tab caveat as achievements and scores).

### Local rosters (`.players`, version 1)

A game opens `engine_core::players::Roster::for_game(slug)` once. Native
files live beside game settings as `<slug>.players.json`. Guest outfits stay
in memory. Site profile, bindings, device scores, achievements and progress
backups stay independent. A profile ID only means something inside its roster.

```json
{"version":1,"next_id":2,"profiles":[{"id":1,"name":"Jo","outfit":{"base":"grape","accessory":"gingham"}}],"seats":[1,null]}
```

A profile may also have a `code` (1–3 characters) and a `color` (an id from `PlayerColor`), which a
native game asks for before that player's first match. Files from before they existed load without them,
and an engine from before them reads a file that has them as damaged. A game in a browser never writes
them: there they belong to the website's profiles, below.

An outfit may also have `body`, `neck` and `head`, one piece of gear each, for a game whose gear is worn
in several places. An engine from before them reads a file that has them as damaged, too, and leaves it as it
is. `accessory` is for a game with one piece at a time.
A missing or null piece means bare there, or whatever that game's characters wear by default.

A null seat is Guest. A null accessory means bare. The two seats cannot
reference the same ID. The next ID increases across removals. Up to 16
names of 1–16 characters use the shared picker repertoire. The game checks
the complete outfit against its available assets at display time.

Apply borrows the draft and updates play immediately. Keep the menu in
Saving and ask players to wait for Saved before leaving. Closing a tab or
navigating away before the lock callback runs can abandon the edit. A
synchronous pagehide write would bypass the lock. Missing or denied Web
Locks leave changes in memory with Unavailable status. Native writers use
the slot lock. Browser writers request an exclusive Web Lock named after
the roster key with `ifAvailable`, independent of the page's progress lock.
Under the lock compare against the loaded bytes, write and check readback.
Saved means the backend returned those bytes, with no power-loss guarantee.
A failed write or busy lock leaves the draft active in memory for explicit
retry. A conflict requires a confirmed reload to discard session changes.

Unreadable, oversized (over 32 KiB) and unsupported saves stay untouched.
For damaged data the user can confirm replacement only after an exact
backup in the same slot name plus `.damaged`. Further incidents use suffixes
`.damaged.2` through `.damaged.8`, reusing identical backups. If all eight
are occupied by different data, BackupsFull leaves the original intact. Opening a game alone creates no profile or document.

### The website's profiles (`beinsiculous.player`, version 1, read only)

The site owns this document: it mirrors the profiles it keeps in its own settings, and rebuilds the
mirror from them. The engine reads it through `engine_core::players::SiteProfiles::for_game(slug)` and
never writes it. The key stands outside the `beinsiculous.games.` prefix, where a page drops writes that
are not a game's own. The shape is `crates/engine_core/fixtures/player-identity-v1/player.json`.

- `id` is the profile's three-word name. `active` names the one the site is switched to.
- `code` is one to three characters of `NAME_CHARACTERS`, no space, uppercase. Uppercase it first and
  check it after, since `ß` becomes two letters. `codes.json` beside the shape holds the cases.
- `color` is one of `green`, `gold`, `sky`, `pink`, `violet`, `orange`, `mint` and `lemon`.
- `looks` maps a slug to that game's outfit: `base`, `accessory`, and any of `body`, `neck` and `head`. A
  profile with none has not played it yet.

Any of the last three can be missing. A bad value is dropped alone. A damaged document, or one of
another version, reads as no profiles.

A game opens `Roster::for_player_profiles(slug)` to play as these profiles. They stand in for the roster
above only when the page has called the bundle's `set_profile_saver(saver)`, which it does as soon as
`init` resolves. Otherwise, and natively, the game gets its own roster, and in a browser it then asks
nobody for a code or a color.

`saver` takes one JSON request and returns a promise of one JSON answer. It must always resolve.

```json
{"profile":"brave-little-toaster","color":"sky","look":{"base":"grape","accessory":null}}
{"profile":"brave-little-toaster"}
{"error":"Another tab is saving. Try again."}
```

- A request holds `code`, `color` and `look` only where they changed. The look is for this game.
- A null `profile` asks for a new one, and the answer names it. The game calls it that from then on.
- An error means nothing was saved. The game plays on with the choice and offers Retry save.
- A profile is named by the request, never taken as the active one: another tab may have switched.

The active profile plays first. The site does not say who is second, so a second local player is asked
at each visit. The game's own roster is never written here. Its players are offered as looks to start from.
A profile's name stays out of the match, where the code stands for the player.

### Level unlock progress (`.progress`, version 1)

Currently used by The Food Pyramid (`beinsiculous.games.food-pyramid.progress` on
the web, `saves/food-pyramid_progress.json` natively; omitted in editor builds).

```json
{ "version": 1, "cleared": ["fruits", "veggies"] }
```

Opening the game never writes the slot. Clears perform read-union-write under a
non-blocking native slot lock (retrying with bounded backoff and a bounded-lock
shutdown flush on contention or transient I/O errors; read I/O errors abort the
write rather than overwriting unseen disk progress, and unsupported/future schema
versions fence writes read-only). On `wasm32`, `.progress` inherits the same
`beinsiculous.games.` `fenceGameSaves()` guard and single-threaded `localStorage`
read-union-write contract (including the same-instant multi-tab caveat) as
`.achievements` and `.scores`, and stays outside `/profile/`'s backup writer.

## The site's progress display and backup writer

The game page and `/profile/` read achievements and scores from both current and
former keys. `insiculous-save` is their immediate same-tab refresh path; polling
is only a compatibility fallback for older bundles.

`/profile/` also exports a versioned game-progress backup and restores it by
merging into the same native documents. Restore and game-progress deletion use
the origin-wide `beinsiculous.games.progress-writers` Web Lock exclusively;
playable game pages hold it shared while their engine runs. The engine's
`pagehide` guard stops the frame loop permanently and its key-handler gate refuses
pre-frame events, so a back/forward-cache entry does not resume as a stale writer.
The site reacquires the shared lock when such a page is restored. A game that had
to boot without a lock because storage was unavailable keeps its game writes fenced
for that document's life.

The site writes only nonnegative JavaScript-safe integers, well-formed Unicode
ids/modes, and the exact native shapes above. Valid bidirectional fixtures in
`crates/engine_core/fixtures/game-progress-v1/` are deserialized by these Rust
types and accepted by the JavaScript reader. Invalid numeric-token and Unicode
fixtures are rejected by both sides, before JavaScript can round them into a
different value. Both repositories pin the same fixture-directory digest and the
working set compares the copies byte for byte.
An unreadable destination is skipped, never treated as empty. Import stages
writes and rolls back original bytes/key absence on failure.

One deliberate display/merge distinction: the site's reader treats zero and
out-of-display-range timestamps as undated, and its backup merge prefers a
displayable date over an undated record. The engine's native achievement merge
uses numeric `min`, so zero wins there: if a former key holds zero for an id and
the current key holds a real date, the next native fold and save permanently
replaces that current date with zero. Restore refuses both sides of such a
current/former conflict and names the skipped pair rather than claiming or
accelerating that loss.

## The save event

Same-tab localStorage writes never fire the browser's `storage` event, so
after **every successful localStorage persist** the engine dispatches a
`CustomEvent` on `window`:

- **name:** `insiculous-save`
- **`event.detail`:** the localStorage key that was written (a string)

It fires synchronously mid-frame — listeners must be cheap (note the key,
schedule a re-read). This is how a game page updates its achievements panel
live while the game runs.

## Degrade rules

- **Storage unavailable** (private browsing, storage blocked): the engine
  warns once on boot and keeps saves in memory for the session — no keys are
  written and no events fire.
- **Write failures** (e.g. quota) are logged, never fatal. Saves are
  write-through full-document rewrites, so a later successful save
  self-heals earlier failures.
- **Multi-tab:** achievements and scores **merge on save** (a tab unions the
  stored document into its own before writing — unlocks keep the earliest
  timestamp, scores dedup + re-rank). This protects the common case of tabs
  saving at different times; the read-merge-write is not atomic, so two tabs
  persisting in the same instant can still race, in which case the losing
  tab's entry is restored by that tab's *next* save (its in-memory state
  still holds it). Input bindings are last-writer-wins by design (they are a
  preference, not accumulated progress).
- **Quota is per-origin** and shared by every game on the site. All payloads
  are KB-scale by design (score lists are capped at 10 per mode).
- **Corrupt documents** are warned about and treated as empty; the next save
  replaces them.

## The manifest

Each game exports an `achievements.json` manifest beside its wasm bundle:
`public/games/<slug>/<version>/achievements.json`.

The file is a pretty-printed JSON array containing the serde form of `Achievement`
in registration order:

```json
[
  {
    "id": "beat_cpu_easy",
    "name": "Training Wheels",
    "description": "Beat the CPU on Easy.",
    "hidden": false
  }
]
```

- **How it is produced:** The native game binary is run with `--achievements-manifest <path>`,
  which registers achievements through `Game::register_achievements()`, writes the JSON, and
  returns before any window, GPU or event loop exists; it opens no save slot, and its names are
  always the fallback locale (`en`), whatever default the game's config carries. The audio and
  gamepad backends are still probed on the way (they degrade to disabled). `scripts/build_wasm.sh`
  runs this host build on every bundle build and refuses an empty manifest.
- **Who reads it:** The site (`insiculous_web`) reads each game's manifest at build time.
  `/profile/` lists every achievement (locked and unlocked) with full titles and descriptions;
  `/games/` and the game pages take real names from the manifest.

### The wardrobe

`--wardrobe-manifest <path>` writes what the game's players can wear, from `Game::list_wardrobe`, the same
list its own wardrobe loads. `scripts/build_wasm.sh` asks for it for every game that implements that. It can be given with `--achievements-manifest` in one run. Beside the file goes a
`wardrobe/` folder with one PNG per look and per piece of gear: the whole cell of the first frame of the clip
the game names, so the pictures line up. A character built from several cells, such as Bratdog, has them put
together in one picture. Labels are in the fallback locale. A game that lists nothing, a
missing sheet, a sheet laid out unlike the first look's and a repeated id each fail the export, and so does a
game built without the `player-menu` feature.

```json
{"version":1,"looks":[{"id":"grape","label":"Grape","picture":"wardrobe/grape.png",
  "gear":[{"id":"gingham","label":"Gingham","picture":"wardrobe/grape.gingham.png"}]}]}
```

A game whose gear is worn in several places lists them. `slots` names the places, in the order a menu shows
them. Whatever that order is, lay pieces over the body as `body`, `neck`, then `head`. Each piece then says its `slot` and has a `layer`, a picture of the piece alone, to lay over the
look's `body`, the character with nothing on. `usual` lists what a slot shows until a piece is worn there, such as a chicken's crest. `picture` is still each look or piece shown by itself. `clashes`
lists pairs of ids that cannot be worn together. A reader that knows none of these still has a correct picture
of every piece on its own.

```json
{"version":1,"slots":[{"id":"neck","label":"Lid"},{"id":"head","label":"Topping"}],
  "looks":[{"id":"grape","label":"Grape","picture":"wardrobe/grape.png","body":"wardrobe/grape.only.body.png",
    "gear":[{"id":"gold","label":"Gold lid","picture":"wardrobe/grape.gold.png","slot":"neck",
      "layer":"wardrobe/grape.gold.layer.png"}]}]}
```
