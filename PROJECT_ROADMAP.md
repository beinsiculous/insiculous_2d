# Insiculous 2D — Project Roadmap

> **Open tasks live on the org Studio Board, not in this file:**
> https://github.com/orgs/beinsiculous/projects/1 (issues on
> `beinsiculous/insiculous_2d`; games in their own org repos). Query with
> `gh issue list -R beinsiculous/insiculous_2d`. This file carries the vision,
> the settled decisions, and the phase map — the *why*, never the open-item
> list. Completed-work detail lives in `log_archive.md`. Technical debt is the
> board's `tech-debt` label. (Task tracking migrated to issues Aug 28 2026.)

## Vision: Deion the Insiculous

**The world of Deion is the project's identity.** Deion the Insiculous — a
SNES-styled hero, a ball of DEIONized water with an icicle mohawk — lives in a
food-coded world. Every game we ship is a window into that world: unique
"Deion Style" pixel-art characters and assets, not stand-in shapes. The
geometry-wars neon look that carried games 1–6 is demoted to an FX/accent
layer; SNES-era sprite art is the primary style.

**The 20 Games Challenge is the vehicle**, not the destination: arcade classics
teach the engine and expose gaps, building toward original Deion titles. The
challenge is **paused at game 7 (Tetris)** while the Deion Pivot (Phases E–I)
lands; it resumes with the new asset style from day one.

**Studio premise (Jesse, Aug 19 2026): Be Insiculous is an AI dev studio**, not
a game dev studio that happens to use AI. AI-assisted development is the primary
workflow and part of the product story — the studio umbrella also covers Mily's
ongoing non-game AI work. Consequences: **free web releases showcase the AI
workflow, AI art included** — and a free store app is a free release; **paid
releases (anything charging money, on any storefront) ship hand-drawn art only**
(tiered AI-asset rule below). The six games go to the stores free first, as
practice; the first paid release is **Insiculous Arcade** (both Phase J).

Engine status, test counts, and per-system capability detail live in
`CLAUDE.md` (kept current) — not here.

## Settled Decisions (decisions of record — don't re-litigate)

- **Art source: Astra in Aseprite** (Sep 8 2026, superseding the Jul 28 "mix"):
  Astra — the roster's lead artist, Codex on `gpt-6-astra` — draws every sheet,
  tile and prop draft in Aseprite as a quarantined `ai_` study; Jesse draws the
  concept files, rules on palette and castings, and does the per-frame cleanup
  pass that carries a sheet across the paid line. Tiles and props are authored
  art, never generated at runtime. All 6 games get full Deion-world theming;
  ChaosTheme neon is the FX/accent layer.
- **Web-first in the CURRENT look** (Jesse, Aug 19 2026): the six games shipped
  to the website as they were (neon look, AI stand-ins); Deion re-skins roll
  out to the site as updates. Free itch.io follows the site; the app stores
  and Steam wait for Phase J.
- **Tiered AI-asset rule** (Jesse, Aug 19 2026 — supersedes "AI art never
  ships"; **music included** Aug 28 2026): the money line is the boundary.
  AI-generated assets (art AND MIDI/SF2/audio) **may ship in free releases**
  (studio website, free itch.io) as part of the AI-workflow showcase; they
  **never ship in paid releases**. **A free store app is a free release**
  (Jesse, Sep 25 2026): free means no price, no in-app purchase and no ads.
  Quarantine mechanics: `ai/` dir
  + `ai_` prefix + `check_no_ai_assets.sh` on paid publish paths. SSOT:
  `../deion_assets/DEION_STYLE.md` §6.
- **No ads and no in-app purchases, in any application** (Jesse, Sep 25
  2026). A release is free or it has a price up front; nothing is sold inside
  it.
- **Web assets fetch-by-default**; **WebGPU-only at launch** (WebGL2 fallback
  revisited at the post-launch review, issue #13); **games stay standalone**.
- **Audio backend: rodio, FINAL** (H1 spike + Jesse's listen test, Jul 30
  2026 — `coordination/H1_SPIKE.md`).
- **Asset metrics**: 16px base cell, nearest filter, 5× integer scale to
  `RENDER_UNIT = 80` — one art cell = one world unit = one collider unit.
  Split: Jesse draws the concept files and signs off palette and castings,
  Astra draws the sheets, agents do the sidecars and tooling
  (`../deion_assets/DEION_STYLE.md` §7). Pixellab, Veo and ComfyUI were
  retired Sep 8 2026; the pixellab lessons stay archived in `log_archive.md`
  § "Roadmap slimmed".
- **Perspective cameras permanently rejected**; isometric works via the
  project-and-y-sort pattern (see memory/log archive).

## Phase Map

| Phase | Theme | Status | Where the detail lives |
|-------|-------|--------|------------------------|
| A | Games 1–5 (pong, breakout, invaders, snake, asteroids) | ☑ Jul 2026 | `log_archive.md` |
| B | Engine gaps (CameraFollow, Lifetime, Tilemap) + game 6 Frogger | ☑ Jul 2026 | `log_archive.md` |
| E | Asset pipeline (filter knob, SheetGrid, named clips, `.sheet.ron` — schema freeze Jul 30 2026) | ☑ core; remainders on board | #10 (E7 alpha-cutoff), #11 (E5 `#rgba` error, gated on #69), #67 (E8 inspector wiring) |
| F | Deion style guide + asset production (parallel art track) | F1 ☑ (DEION_STYLE.md); rest on board | #68–#71 (sync `--check`, gen_tiles, placeholder sheets, first animated Deion) |
| G | Re-skin games 1–6 (Tong, Chicken Coop, Food Pyramid, Bratdog, Toast Busters, Meatieroids — identities settled Aug 9 2026) | On board | #72–#79; castings SSOT DEION_STYLE.md §5; per-game README "Deion Pivot" sections |
| H | WASM port (engine + all 6 games on wasm32/WebGPU) | ☑ COMPLETE Aug 27 2026 | Port recipe + web footguns: `log_archive.md`, crate CLAUDE.mds (renderer/engine_core), memory |
| I | Deployment (site live at beinsiculous.com, all 6 games playable) | I1/I2 ☑ Aug 19 2026; rest on board | #15 (itch.io), #16 (Steam checklist), #80 (paid-path purge gate), #13 (WebGL2 review). Site: `../insiculous_web/` (Mily's repo `milyramic`, Astro 5 on Cloudflare Workers; drop-in convention `public/games/<slug>/v1/`) |
| J | Mobile and the stores — mobile web, native builds, the six as free store apps, then the paid Insiculous Arcade | OUTLINE ONLY (below); next, Phase K being done | This file § Phase J |
| K | Conductor — shared MIDI parts, custom instruments and in-editor composition | ☑ COMPLETE Oct 26 2026 — fifteen batches over seven days (Oct 20–26): the song core and the conductor, the audio seam, sample instruments, scene sounds, the composer and its web playground, and the six games' music (Tong, the Food Pyramid, Bratdog, Toast Busters, Meatieroids, Chicken Coop, each with a public-domain song sequenced through the composer's API and a FluidR3 subset under 4 MiB); the follow-ups are on the board | `coordination/conductor/plan.md` (the plan, every batch's done note, the rulings), `reviewer-comparison.md` (the scorecard), `log_archive.md` § Conductor; the review record at `review/_archive/conductor/` (untracked) |
| L | Party Rooms & Browser Multiplayer — host-in-browser rooms, phone/keyboard web controllers, 4–8P expansions and party games | L1 ☑ Dec 17 2026 (all 6 games on `jesse`); L2/L3 on board | This file § Phase L; `insiculous/wiki/games/multiplayer.md`; L1 closed (#309, `insiculous_web#119`, `insiculous_web#120`, `pong#12`), open: `insiculous_web#121`, `insiculous_web#122`, `pong#13`, `snake#8`, `#312` |
| C/D | Games 7–20 | PAUSED until Phase G and J1 are done (below) | This file § Paused phases |

**Oct 26 2026 (Jesse): composition leaves the engine for MIDI Evil.** The music maker is
`../midi-evil` (Dr. Maxwell's workstation); the engine keeps the conductor's half. The editor's song
panel is the **Conductor panel**: a `.mid` comes in, and the panel tells the engine when to
play what sound, at what note and at what volume — parts, instruments, bindings, audition, Save of
the sidecar and its LICENSE stanza. The note editing (the piano roll, the note list, `song new` and
the `AddNote` family) is MIDI Evil's. The Sep 25 "K8 is not a cut candidate" ruling stands for the
half that stays; External Tools #217 is the re-scope, and the rename follows it
(`coordination/external-tools/plan.md`).

**Nov 3 2026: External Tools shipped** — eight batches over eight days (Oct 27 – Nov 3; twelve
engine commits, 378f4c2 to 42f983b, and one in each game): the editor opens a project file in its
tool at its place (a line for code, a track for MIDI Evil, art in Aseprite) through the
Edit → External Tools… panel and its presets; scripts, scenes, sheets, songs and samples reload on
save, a song at its next bar line; the composer is trimmed into the Conductor panel and renamed.
`docs/EXTERNAL_TOOLS.md` is the user's guide; the plan and the scorecard are
`coordination/external-tools/`; the review record is `review/_archive/external-tools/` (untracked);
the lessons are `log_archive.md` § External Tools. Open: #219's hand matrix on macOS and Windows,
deferred.

**Nov 11 2026: Editor UX shipped** — eight build batches over seven days (Nov 5 – Nov 11): the
toolbar strip, UI scale in points, the dock's tab groups with the Window menu and tab drag, the
asset browser's folders with New, rename and delete, the project-layout convention
(`docs/PROJECT_LAYOUT.md`) and its gate, and the Playground editor in its own window with one page
per project. The plan and its scorecard are `coordination/editor-ux/`; the review record is
`review/_archive/editor-ux/` (untracked); the lessons are `log_archive.md` § Editor UX. Open:
#249 to #260, and insiculous_web#80 to #83.

**Editor**: the Playground UX sprint shipped Sep 12 2026 (its own section below); no
editor sprint is queued next. **Web Playground** shipped Sep 2026; `docs/WEB_PLAYGROUND.md`.

## Phase J — Mobile and the stores — OUTLINE ONLY

Rewritten Sep 25 2026 (Jesse). The six games are the **practice releases**:
they go to the stores free, AI art and music included (a free store app is a
free release — `../deion_assets/DEION_STYLE.md` §6), so store deployment and
the update process are learned on games that are allowed to fail, before a
game Jesse has put far more into is sold. Phase J follows **Phase K**:
Conductor gives the games their music, and the games' action sounds are voices
in that music rather than a separate sound-effect layer.

1. **J1 — Mobile web.** Touch input in the engine; touch controls and a
   centred phone layout for the six games' web builds on beinsiculous.com.
   No store is involved, and the input and layout work is what the native
   builds reuse. The HiDPI window gap (#152) lands here. Games 7–20 wait for
   J1 so they are built with touch input rather than retrofitted.
   *Built Dec 24 2026; #155, #156 and insiculous_web#66 stay open until the
   phone checklist passes (`coordination/mobile/device-checklist.md`).*
2. **J2 — Native builds.** iOS and Android builds of one or two games first
   (app lifecycle, safe areas, packaging, signing), then the rest. Open the
   store accounts as soon as one build exists: a new personal Google Play
   account must run a closed test (12 testers for 14 days, as of 2026 —
   confirm when opening it) before its first production release, and that is
   calendar time no amount of work shortens. The accounts and the release
   process are shared with Fort Knight's parked phone app (Operation Phoney
   Bologna).
   *Foundations built Dec 24 2026 (#331) with Bratdog as the pilot: Android
   boots in the emulator, iOS is unproven until its workflow runs. State and
   what remains: `docs/MOBILE.md`.*
3. **J3 — Free store releases.** The six games published free and then
   updated through the stores, to practise the whole loop.
4. **J4 — Insiculous Arcade**, the first paid release: all non-original
   20-games-challenge games compiled into one Deion-skinned package for
   Steam, iOS and Android.

Hard gates before J4 (any paid submission):
- Phase G complete — every included game fully Deion re-skinned.
- Hand-drawn art swap complete — no AI stand-ins anywhere in the package;
  `check_no_ai_assets.sh` passes on the shipping asset tree (the #80 gate).
  AI music is held to the same line.
- The games have shipped and soaked on the free tiers (web, and J3's stores).

Open questions (answered when each step is planned): six free listings or
one free arcade app (J3); what the paid Arcade offers over free versions of
the same games, beyond hand-drawn art (J4); launcher/wrapper design (one
binary hosting six games vs a hub scene); Steamworks packaging; input/UX for
storefront certification; the Arcade's up-front price.

The [Steam release checklist](docs/STEAM_CHECKLIST.md) records the native packaging
and Steamworks steps for Insiculous Arcade.

Note: "arcade scaffolding" in engine_core docs (`MenuInput`,
`spawn_background`, …) is unrelated engine vocabulary predating this product
name — leave it.

## Phase L — Party Rooms & Browser Multiplayer

Added Dec 17 2026 (Jesse). Privacy-first, browser-hosted multiplayer rooms for
virtual happy hours, online play with friends, and couch party nights — **zero
persistent storage and zero accounts** (`insiculous/wiki/games/multiplayer.md`).

1. **L1 — Host Screen + Web Controllers (Stage 1) ☑ Dec 17 2026 (`jesse`):**
   One host runs the `insiculous_2d` WebGPU game in their browser (shared on
   Zoom/Teams/Discord or plugged into a TV). Friends join via a short room code,
   invite link or QR code on a lightweight, WCAG 2.2 AA `/join/` HTML controller
   page (phone touch + laptop keyboard, zero WebGPU required for guests). An
   ephemeral RAM-only Cloudflare Durable Object introduces peers over WebRTC
   DataChannels (with a RAM-only WebSocket relay fallback for strict corporate
   VPNs/NATs). Tiny `GameAction` packets drop straight into a remote-player
   overlay on `InputHandler` / `InputSettings` for any `PlayerId(u8)` slot
   (#309, `insiculous_web#119`, `insiculous_web#120`), proved end-to-end on Tong
   (`pong#12`) and rolled out across all six arcade games. Live deploy & real-phone
   smoke test tracked in `insiculous_web#121`; automated E2E promotion in `insiculous_web#122`.
2. **L2 — 4–8 Player Expansions & Original Party Games (on board):**
   Expand existing arcade games where fun — 4-wall Tong (`pong#13`), 4–8P Bratdog
   arena (`snake#8`), multi-player Chicken Coop/Meatieroids — using
   `InputSettings::ensure_players(n)`, and build original 4–8 player Deion-world
   party games tuned for screenshare and couch play.
3. **L3 — Host-Authoritative Remote Viewing & Private Screens (Stage 2, `#312`):**
   Reuse the same versioned wire envelope (`v: 1`) and room transport to stream
   compact host-authoritative render/HUD/SFX snapshots (~20–30 Hz) for zero-lag
   remote play without screensharing, plus per-seat private payloads for
   hidden-role or card party games.

## Paused Phases C/D — Games 7–20

Resume after Phase G and J1 (touch input), with Deion styling from day one. No board issues by
design (the board carries actionable work); this table is the resumption point.

| # | Game | Requires | Deion casting | Key new patterns |
|---|------|----------|---------------|------------------|
| 7 | Tetris | Tilemap | TBD (DEION_STYLE.md castings) | Grid logic, piece rotation, line clearing |
| 8 | Galaga | Lifetime, SpriteAnimation | TBD | Formation paths, multi-bullet patterns |
| 9 | Pac-Man | Tilemap, SpriteAnimation | TBD | Pathfinding AI (BFS), ghost modes |
| 10 | Simple Platformer | CameraFollow, SpriteAnimation | **Deion himself — first playable Deion** | Multi-level progression, camera smoothing |
| 11 | Run & Gun | CameraFollow, Tilemap, Lifetime | TBD | Horizontal scroll, checkpoints |
| 12 | Zelda-style Top-Down | CameraFollow, Tilemap, SpriteAnimation | TBD | Room transitions, NPC dialog, items |
| 13 | Tower Defense | Tilemap, SpriteAnimation | TBD | Wave spawning, tower placement, pathfinding |
| 14 | Sokoban / Puzzle | Tilemap | TBD | Move history/undo, editor-compatible levels |
| 15 | Metroidvania | CameraFollow, Tilemap, SpriteAnimation | TBD | Ability gating, persistent world, map |
| 16 | Bullet Hell | — | TBD | High entity counts, pattern scripting |
| 17 | Roguelike Dungeon | — | TBD | Procgen, fog of war, persistent saves |
| 18 | Fighting Game (simple) | — | TBD | Frame-precise animation, hitboxes, combos |
| 19 | Strategy / Mini-RTS | — | TBD | Unit selection, pathfinding at scale |
| 20 | **Original Deion the Insiculous platformer** | full engine + editor + asset pipeline | Deion | The capstone: the founding concept |

## Editor — UX Audit & Work Order (Aug 27 2026)

**Two north stars (Jesse) — weigh every editor decision against these:**
1. **AI-first.** An AI agent must be able to author games through the editor's
   **command layer** (audit §9: query API → write commands → headless `--api`,
   transport-ready from day one). Driving a UI by screenshots and pixel
   coordinates is the worst interface an agent can have.
2. **The editor running in the browser is the super-ultra-win.** The engine
   already runs on wasm32, so **wasm32-compatibility is a standing constraint**
   on every editor decision (why dylib scripting is dropped — no `dlopen`).
   Inherently native-only subsystems (file dialogs, process spawn, `cargo`
   builds, "Open in IDE") are fine as cfg-gated native features with the web
   replacement named up front (OPFS / VFS fetch / deferred remote build).

The full file:line-anchored audit is `docs/EDITOR_UX_AUDIT.md` (2026-08-27), and
it is **history**: reconciled 2026-09-10, with every item carrying a status line in
the file itself. Its §7 work order ran as sprints 1–5 (Aug 27–28 2026) and sprint 6
(Sep 1 2026), superseded by the **Playground UX** sprint below (SHIPPED Sep 12 2026).
The old "Phase 2 (Ideal Editor UI)" lettering is retired (history in `log_archive.md`).
No editor sprint is queued on the Studio Board as of this writing
(`gh issue list -R beinsiculous/insiculous_2d`).

**Editor colors**: SSOT is `crates/editor/src/theme/mod.rs` (`EditorTheme` tokens,
WCAG guard tests). The old mockup-derived palette table was dropped from this
file — it was **pending the audit §5.1 gamma verification** (screen colors
measured ~2× brighter than declared tokens); do not derive or re-pick colors
from `crates/editor/IdealEditor.png` until that is settled.

## Web Playground — the learn-to-code front (Aug 27 2026 → SHIPPED Sep 6 2026)

The open-source goal — people **learn to code and build their own games with
this engine** — shipped as `/playground/` on beinsiculous.com: the editor on
wasm32/WebGPU, projects persisted in IndexedDB, Rhai scripts edited on the page,
zip export/import dropping onto `beinsiculous/game-template` to run natively, and
an editor page per game at `/playground/<slug>/`. **#48** and **#49**, ten
batches, Sep 4–6 2026; `docs/WEB_PLAYGROUND.md`, follow-ups on the board.
GitHub-App/OAuth publish-to-own-repo stays undesigned until the playground proves
engagement.

**Playground UX (Sep 8 2026 → SHIPPED Sep 12 2026).** Astra — the roster's artist and UI
expert (the working set's `roles` skill) — reviewed the live page and the editor in two
batches the week it shipped, and the gaps became the **Playground UX** sprint (milestone
here and in `insiculous_web`; one order in its description): the editor got the window and
an edit-to-preview loop into a separate game-only window first, then the first-run path, the
visual hierarchy (reconciling `docs/EDITOR_UX_AUDIT.md` before it becomes a task list again —
done 2026-09-10), the loading/saving/failure states, and browser usability plus a performance
budget as acceptance criteria. Thirteen batches, Sep 8–12 2026, run as a handoff loop
(`coordination/playground-ux/plan.md`, reviewed throughout by kimi and codex,
`reviewer-comparison.md` beside it): Stop keeps/discards paused edits, the toolbar strip, the
asset browser, the game-only preview, the site's application shell, `Play ↗` and the preview
window, the first run, the inspector during Play (collapsible sections, the colour editor),
quieter overlays / View toggles / tooltips / resizing, save state, and — last — a `focus_ring`
theme token, Tab/Shift-Tab traversal between inspector fields, an idle throttle, and a hard
bundle-size gate (`docs/WEB_PLAYGROUND.md` § Acceptance and § Budget). Jesse's headed
acceptance check passed (2026-09-12): on an ordinary laptop, a new visitor changes a sample,
plays that exact change in another window, returns safely, and exports their work without
reading the docs; the staging acceptance run happens with the deploy. Follow-up:
insiculous_2d#144 (keyboard-only entry into the inspector, scroll-into-view for an off-panel
traversal target).

## Scripting — the ScriptRef seam

Adopted Aug 27 2026. Stable serializable identity for game logic:
`ScriptRef { script_id, source_path, params }` + `Scripts(Vec<ScriptRef>)`,
string-keyed (every closed enum lives upstream of game crates). **Stage 1 —
`Scripts` as inert, editor-editable data — SHIPPED Aug 28 2026 (#44)**; the scene
file carries game-logic bindings. **Stages 2 and 3 — scripts visible in the
editor, then executed — SHIPPED Sep 5 2026.** The interpreter is **Rhai**
(pure Rust, runs on wasm32, an operation budget for runaway loops); dylib
hot-reload was dropped for good (TypeId instability across reloads, FFI unwind
UB, no `dlopen` on wasm32). Runtime `ScriptRegistry`, `ScriptRunner` and the
`ScriptBehavior` trait live in `engine_core::scripting`, shared state in
`ecs::Blackboard`; `docs/SCRIPTING.md` is the author-facing contract. **The
game-run ruling:** the runner is engine-owned but stepped by whoever owns the
physics step — the editor's `ProjectHost` for every data project, a game's own
`update` for a shipped game — and the six Rust games keep their compiled rules;
they ship as per-game editor bundles rather than as scripts. Games register
native descriptors through the defaulted `Game::register_scripts`, which
`EditorGame` forwards; `beinsiculous/game-template` is the game that runs an
exported playground scene natively.

**Rhai is frozen (Jesse, 2026-12-23).** Games are written in Rust, with native scripts where the
inspector needs fields. Agents write the Rust, so an easier language no longer pays for a second
copy of each game's rules. Rhai stays for the browser playground, which has no Rust compiler, and
for data projects: bug fixes only, no new API. This reverses the 2026-10-17 plan to port every game
to the playground; #108, #109 and #163–#167 are parked.


## Technical Debt

On the board: `gh issue list -R beinsiculous/insiculous_2d --label tech-debt`
(games items on their own repos, e.g. `beinsiculous/breakout`). Resolved items
move to `log_archive.md`. The per-crate `TECH_DEBT.md` files were retired
Aug 28 2026 (issues #81–#93).

## Development Guidelines

### For Every Game
1. Standalone cargo project in `../games/<name>/` (sibling to this repo)
2. Depends on `engine_core` (+ `ecs` if needed directly) — no editor dep
3. `README.md` with controls, how to run, patterns demonstrated
4. `cargo run` from the game directory launches it
5. **Deion Style**: sprites from `.sheet.ron` sheets per DEION_STYLE.md
   (post-Phase F); ChaosTheme neon is the accent layer

### AI-Friendly Development
1. **CLI-testable** — all logic testable without GPU/window; `cargo test --workspace` validates everything
2. **No manual testing** — if a feature can't be verified by `cargo test`, it needs a test
3. **Small, focused files** — files over 600 lines get split
4. **Explicit over implicit** — no magic numbers, hidden side effects, clever tricks
5. **Strong typing** — enums over strings, newtypes over primitives
6. **Verify before claiming** — run `cargo test --workspace` before claiming done

### Editor Architecture
1. **Feature-gated** — editor code compiles out without `--features editor`
2. **Design system** — all colors/spacing from `EditorTheme`, never hardcoded
3. **Command pattern** — all operations undoable
4. **Live editing** — property changes visible immediately

## Quick Reference

```bash
cargo test --workspace                                   # all engine tests
cargo run --example hello_world                          # engine example
cargo run --bin editor --features editor -- ../games/pong  # editor on a project
cd ../games/pong && cargo run                            # a game directly
gh issue list -R beinsiculous/insiculous_2d              # the open work
```

**Key files:** `CLAUDE.md` (agent ruleset + engine status; `AGENTS.md`
symlinks to it) · `training.md` (API patterns) · `log_archive.md` (completed
history) · `docs/EDITOR_UX_AUDIT.md` · `docs/EDITOR_COMMAND_API.md` ·
`docs/WEB_SAVES.md` · `coordination/H1_SPIKE.md` ·
`../deion_assets/DEION_STYLE.md` (style + castings + tiered AI rule) ·
`../games/` (game projects) · `../insiculous_web/` (the site, Mily's repo).
