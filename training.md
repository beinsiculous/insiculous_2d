# Insiculous 2D - AI Pair Programming Guide

## Context
Insiculous 2D is a lightweight, modular game engine designed for creating 2D games with Rust. It aims to provide a simple yet powerful API that allows developers to focus on game logic rather than boilerplate code. The engine prioritizes performance, cross-platform compatibility, and a clean, intuitive interface. The architecture follows a component-based design with clear separation of concerns between systems.

## Directory Map
- **crates/engine_core/** - Core functionality including Game API, lifecycle management, and scene coordination
  - `game.rs` - **Simple Game API** - `run_game()`, GameRunner orchestration (re-exports `Game`)
  - `game/game_trait.rs` - the `Game` trait; `game/save_documents.rs` - the runner's save documents from `GameConfig`, a renamed game's former paths folded in
  - `game_config.rs` - `GameConfig` (window, clear color, target FPS, chaos mode, asset base path, input settings path)
  - `input_settings_io.rs` - JSON load/save for player input bindings (defaults written when missing; never panics on bad files)
  - `game_loop_manager.rs` - Game loop timing and frame delta management (the only frame timer)
  - `render_manager.rs` / `window_manager.rs` - Focused managers (renderer lifecycle, window creation)
  - `contexts.rs` - `GameContext` / `RenderContext` passed to Game methods
  - `sound_sources.rs` - `SoundSources` (`ctx.sources`): the `SourceId` an entity, the game or the menu triggers a song binding under, the host-wide activation epoch, the reconcile, `end` and the flush the frame tail runs
  - `game_music.rs` - `GameMusic`: a game's song requested at `init`, re-aimed at each match start by the song in the slot, jammed from the pause menu, pulsed on the beat, reported every five seconds
  - `sound_emitters.rs` - `SoundEmitters` (`ctx.emitters`): the scene's `SoundEmitter`s played, re-mixed from the main camera (`spatial_mix`) and ended by the frame tail after the hierarchy (a spawn sound only while the time scale is live)
  - `assets.rs` - Asset loading and caching (tracks handle→path for scene save)
  - `assets/sprite_sheet.rs` - `AssetManager::load_sprite_sheet` (PNG + sidecar → `SpriteSheet`), `SidecarCache` (one sidecar read per path per scene load, cleared at the top of every load)
  - `assets/sound_library.rs` - the sound tier: `AssetManager::resolve_sound` (a recorded sound by path, loaded once, a failed path warned once and remembered, both cleared by `set_base_path`)
  - `sheet_file.rs` - **the `.sheet.ron` schema** (`SheetFile` v1, `parse_sheet_file`, `write_sheet_file`, `into_parts`, `sidecar_path_for`); all sidecar validation lives here
  - `texture_filter_serde.rs` - shared serde bridge for `TextureFilter` (renderer stays serde-free); used by `GameConfig.texture_filter` and `SheetFile.filter`
  - `scene.rs` / `scene_loader.rs` / `scene_data.rs` / `scene_serializer.rs` - Scene lifecycle, RON load, schema, World→RON save (the ONLY save pipeline)
  - `behavior_runner/` (`mod.rs` + `handlers.rs` + `camera.rs`) - Behavior system; `scene_data::BehaviorData` is a type alias of the wire-frozen `ecs::Behavior`
  - `chaos_mode.rs` - `ChaosMode` enum (cross-game intensity theme)
  - `menu_input.rs` - `MenuInput` shared menu navigation (read keys once, wraparound `navigate`; scans every connected gamepad)
  - `pause.rs` - `PauseMenu`/`PauseAction` shared pause mechanism (see Pause Pattern)
  - `menu_panel.rs` - `MenuPanel`/`MenuStyle` shared menu window chrome (see Menu Chrome Pattern)
  - `title_art.rs` - `TitleArt`/`title_layout`/`draw_title_art`: a title composition above the title menu, one layout for drawing and the mouse
  - `spawn_helpers.rs` - Shared entity recipes (`spawn_background`); crate root exports `RENDER_UNIT = 80.0` (pixels per world unit)
  - `pickups.rs` - Generic pickup tracking (`Pickups<K>`, `EffectTimer`)
  - `achievements/` - Achievement registry, atomic JSON persistence (temp file + rename), toasts, and the site's manifest export
  - `particles/` - Pooled particle system (ring buffer, config builder)
  - `grid/` - Deformable spring-mass grid effect (general-purpose visual)
  - `glyph_texture_cache.rs` - UI glyph bitmap → GPU texture cache
  - `texture_ref.rs` - Scene texture references (`#white`, `#solid:RRGGBB`, paths); the `TextureResolver` trait is the GPU/filesystem seam — also `sheet_for()` (sidecar → `SheetData`) and `clear_sidecar_cache()`
  - `tilemap_render.rs` - Tilemap → sprite-batch expansion (default `Game::render` calls it; one batch per tileset)
  - `ui_integration.rs` - UI-to-renderer bridge; `debug.rs` - collider outline drawing
  - `lifecycle.rs` - FSM for scene lifecycle

- **crates/renderer/** - WGPU-based rendering system with instancing, batching, HDR + bloom
  - `renderer.rs` - WGPU device/queue/surface lifecycle, `RendererConfig`
  - `sprite.rs` + `sprite/batch.rs` + `sprite/pipeline.rs` - Sprite type, CPU batching, GPU pipeline
  - `sprite_data.rs` - GPU data structures (Vertex, Instance, DynamicBuffer)
  - `texture.rs` - Texture manager with caching (`TextureHandle::WHITE`), `TextureFilter` (Linear/Nearest sampling knob)
  - `line_pipeline.rs` - Line-list geometry (grid effect); `bloom.rs` + `render_targets.rs` - HDR post-processing
  - `shaders/` - WGSL shaders

- **crates/ecs/** - Entity Component System for game object management
  - `world.rs` - World: entity/component CRUD, queries, resources, events
  - `component.rs` - Component trait and HashMap-based per-type storage (`ComponentStore`)
  - `component_registry.rs` - Global type registry (create components by name), `define_component!`
  - `query.rs` - Type-safe query types (Single, Pair, Triple)
  - `hierarchy.rs` / `hierarchy_extension.rs` / `hierarchy_system.rs` - Parent/child links, `WorldHierarchyExt`, transform propagation
  - `sprite_components.rs` - Sprite, Transform2D, Camera, plus `AnimationClip` + `SpriteAnimation` (named clips over a `SheetGrid`); `sprite_system.rs` - `SpriteAnimationSystem` advances clips and writes `Sprite.tex_region` (driven from engine_core's `frame_tail.rs`)
  - `sound_emitter.rs` - `SoundEmitter` (a sound named on an entity: `SoundRef::Path` or `SoundRef::Binding`, volume, play-on-spawn, looping, `Spatial`), data only — engine_core's `sound_emitters.rs` plays it
  - `behavior.rs` - Scene-driven `Behavior` enum + `BehaviorState` (incl. `CameraFollow`)
  - `tilemap.rs` - `Tilemap` component (row-major tile grid over a tileset; `sprite_instances()` yields plain per-tile data)
  - `state_machine.rs` - `StateMachine` FSM component
  - `event.rs` - `EventBus` (typed per-frame event queue)

- **crates/input/** - Event-based input with action-mapping + player-aware settings layers
  - `input_handler.rs` - Device state (keyboard/mouse/gamepads) + event queue
  - `input_mapping.rs` - Generic `InputMapping<A>` action bindings (games define action enums); `InputSource` incl. `GamepadAxis` (axis-as-button, threshold 0.5)
  - `player.rs` - `InputSettings`/`PlayerBindings`/`PlayerId`: per-player device routing (device-relative `PlayerSource`, one `pad` id per player), `solo()` the view a one-player mode reads (no keys a swap left on the other slot), `move_x/move_y` merged digital+analog — the layer games consume via `ctx.players`
  - `button_tracker.rs` - Shared `ButtonTracker<T>` (pressed/just_pressed/just_released)
  - `keyboard.rs` / `mouse.rs` / `gamepad.rs` - Per-device state (gamepad axes keep a prev-frame snapshot for edges; stick +Y = up)

- **crates/ui/** - Immediate-mode UI framework
  - `context/` - UIContext: lifecycle + primitives (`mod.rs`), labels (`text.rs`), widgets (`widgets.rs`)
  - `font/` - FontManager facade (`mod.rs`), `glyph_cache.rs`, `layout.rs` (fontdue)
  - `draw.rs` - Draw command generation
  - `interaction.rs` - Widget state, mouse interaction, focus
  - `style.rs` - Theme definitions (`Color`/`Rect` re-exported from `common`)

- **crates/physics/** - Rapier2d-based 2D physics integration
  - `lib.rs` - Physics system integration with ECS
  - `physics_world/` - Rapier2d world wrapper (bodies, stepping, queries)
  - `physics_system/` - ECS system for physics updates (sync, update loop)
  - `components.rs` - RigidBody, Collider ECS components
  - `presets.rs` - Pre-configured physics presets for common scenarios

- **crates/audio/** - Audio playback via rodio, in three seams: the device, recorded sound and music, the song (the only crate that names rodio)
  - `lib.rs` - crate docs + re-exports, `music_midi`'s song types among them
  - `manager/mod.rs` - `AudioManager`: the device/output connection, the gesture-gated `enable_output` (disabled is either gesture-gated, the web, or headless with a virtual song clock), sound loading and SFX playback, `play_source` (any rodio `Source` on a bus), the one `PendingMusic` slot a recorded track and a song share; `manager/music.rs` - recorded music (play/stop/pause/resume) and the master/SFX/music volume buses; `manager/tests.rs` - the first two seams' tests
  - `manager/song.rs` + `manager/song/{load,edges,transport,replace}.rs` - songs: `play_song(path)` (the `.mid`, its `<path>.ron` sidecar, every SoundFont and sample loaded through `common::vfs` relative to `set_asset_base`, all checked before the playing song is touched; decoded files cached by path, kept fresh by the file's change stamp, or by a content fingerprint where no modified time is kept), `play_song_in_memory`, `trigger(action, source)`, `deactivate_source`, `stop_all_sources`; the transport, `song_position`, `beat_crossed(Subdivision)` and `beat_heard(Subdivision)` in `transport.rs`; `replace_song_at_seam` — a changed song prepared off the frame and swapped in at the next bar line — in `replace.rs`; one conductor a song; commands a full queue refuses wait and go first from `update()`; tests in `manager/song/tests.rs` + `tests/{loading,telemetry,replace}.rs`
  - `conductor_source.rs` - `ConductorSource`: the conductor as a rodio `Source`, one block per render at its own instant, the music and sfx gains from two atomics, the peak limiter after them (`conductor_source/limiter.rs`: a gain lowered ahead of a peak, the block its look-ahead)
  - `manager/playback.rs` - each playing instance on its own: `stop_playback`, `set_playback_mix` (volume and pan), `is_playing`, and what a disabled manager holds (a loop until stopped, started by `enable_output`; a one-shot until the next `update`)
  - `pan_source.rs` - `PanSource`: a recorded sound's live stereo pan from an atomic, unity at centre
  - `sound.rs` - SoundHandle, PlaybackId, SoundSettings (volume, speed, looping, pan), Bus; `error.rs` - AudioError
  - `sample_loader.rs` - `load_sample_pcm`: a sample instrument's WAV through `common::vfs` and rodio's WAV decoder into `music_midi::OwnedPcm` — the byte limit by the file's size before reading, the RIFF header before decoding, the decode stopped one frame past 10 s

- **crates/music_midi/** - The conductor's song core: no I/O, no rodio — bytes in, data out. See its `CLAUDE.md` for the file map and pitfalls, `docs/SONG_FORMAT.md` for the sidecar grammar
  - `song_file.rs` + `song_file/validate.rs` - **the `.mid.ron` song sidecar schema** (`SongFile` v1: parts, instruments, bindings, the Conductor panel's `midi_fingerprint` and sample `provenance`; `parse_song_file` and its inverse `write_song_file`, `SongFile::validate` against the MIDI data and the loader's `ResourceMetadata`)
  - `song_data.rs` + `song_data/{flatten,edit,export}.rs` - `SongData::from_smf` (owned events, types 0 and 1, notes in `MusicalUnit`s under stable `NoteId`s), the mutation helpers returning before-images, `write_smf`
  - `tempo_map.rs` - `TempoMap`: exact tick ↔ seconds ↔ sample ↔ bar across tempo and time-signature changes; integer beat-crossing counts
  - `pcm.rs` - `OwnedPcm`: a decoded sample, refused outside 8–96 kHz, mono or stereo, 1 ms–10 s, finite values (builds without `synth`)
  - `sequencer.rs` + `sequencer/{score,fold}.rs` - the background `Sequencer` (pure: the song clock, events on the synthesizer's block grain, the sample-exact loop seam, same-key coalescing), `BackgroundScore` (what export would write, minus trigger tracks), `ChannelStateFold` (the state a seek or wrap rebuilds)
  - `conductor.rs` + `conductor/{config,song,background,slots,sample_slot,ledger}.rs` (`synth` feature) - `Conductor` (`new`/`load`/`render`/`render_at`, a bounded drain and the scheduled events at block boundaries, each block at its own instant, the bus mix and finite guard), `ConductorConfig`/`Capacities`, `Song` (SoundFonts parsed from bytes off the audio thread — or handed in parsed, `with_sound_fonts` — its samples in a `SampleBank`), the two-synthesizer background player, `InstrumentSlot` and `SampleSlot` behind one `Slot`, the `VoiceLedger` and its `NoteTicket`s
  - `sample_bank.rs` + `sample_voice.rs` (`synth` feature) - `SampleBank` (each sample the song names, decoded once), `SampleVoice` (linear-interpolation pitch at `2^(semitones/12) × source_rate / output_rate`, ±24 semitones, the 5 ms fade)
  - `commands.rs` + `position.rs` (`synth` feature) - `ConductorCommand` (transport, `Trigger`, `DeactivateSource`, `StopAllSources`) and the never-blocking `ConductorHandle` with its lifecycle reserve; `SharedPosition`, the atomics published once a block, trigger counters and the sample voice count included
  - `sources.rs` + `triggers.rs` + `triggers/{cursor,quantize}.rs` + `overflow.rs` (`synth` feature) - `SourceId` and the `SourceTable` (lazy activation, epochs, the flush floor); the trigger engine (bindings to parts and slots, one shared cursor per part, placement from the producer's stamp onto the beat grid); the bounded scheduled-event buffer and the rule that refuses a trigger whole

- **crates/common/** - Shared types and utilities
  - `rect.rs` / `color.rs` / `transform.rs` / `camera.rs` / `time.rs` / `macros.rs` - Rect, Color, transforms, CameraUniform, Time

- **crates/editor/** - Editor data + widgets (panels, inspector, gizmos, undo/redo). NO engine_core dep. See `crates/editor/CLAUDE.md` for the file map; `stored_component.rs` holds the component registry macro (single source of truth); `external_tools/` holds which program opens which project file and what reloads on save, pure — `docs/EXTERNAL_TOOLS.md` is the reference.

- **crates/editor_integration/** - Bridges editor and engine_core (`EditorGame<G>` wrapper, `run_game_with_editor()`, panel rendering, inspector writeback). See its `CLAUDE.md`; `editor_game/external_tools.rs` and `external_tools/spawn.rs` are the launcher that starts the tools, and `editor_game/hot_reload.rs` the watcher's host — `docs/EXTERNAL_TOOLS.md` is the reference.

- **crates/ecs_macros/** - `#[derive(ComponentMeta)]` proc macro

- **examples/** - Working demonstrations of engine features
  - `hello_world.rs` - Physics platformer with UI, audio, ECS, and scene graph
  - `editor_demo.rs` - Editor wrapping the platformer (`--features editor`, shares `hello_world/platformer.rs`)
  - `behavior_demo.rs` - Scene-driven behaviors
  - `conductor_demo.rs` + `conductor_demo/{enemies,tests}.rs` - Two enemy kinds on one shared part of `assets/music/ai_demo.mid` (a sine-bank hummer, a sample pinger), cadences on one game clock, attacks minted only in the camera's view and the source ended on leaving it, D despawn / R respawn, Space game pause against P song pause, M/S bus mutes, `--stress spread|burst|saturate`; its asset base is `examples/assets/`, and its tests run under `cargo test` (`test = true`)
  - `conductor_background.rs` - A MIDI fixture through `ctx.audio.play_song` (copied with its written sidecar into a temporary directory) — by default the *Napolitan Dance* cast fixture with keys 1–4 triggering two parts on two instruments through `ctx.audio.trigger`, Left Shift the melody through a script's `cmd.trigger` (`examples/conductor_background/conductor_trigger.rhai`), key 5 the left hand on a sample instrument with `--sample`, M and S muting the music and sfx buses — with render-cost, drain-gap, trigger-counter, sample-voice and limiter log lines from `song_position` and `song_snapshot`
  - Real games live in `../games/` (pong, breakout, space_invaders, snake, asteroids) — see `PROJECT_ROADMAP.md`
- **A project's asset tree** — a game's, the examples', a bundled playground project's — follows `docs/PROJECT_LAYOUT.md`, which `scripts/check_project_layout.sh` enforces

## Coding Guidelines

### Single Responsibility Principle (SRP)
Each module, struct, and function should have a single, well-defined responsibility. For example, the `Renderer` handles graphics rendering, while `InputHandler` manages input, with no overlap between them.

### Don't Repeat Yourself (DRY)
Extract common functionality into reusable components. Use traits for shared behavior and create utility functions for repeated operations.

### Explicit Naming
Use descriptive names that clearly communicate purpose:
- Functions should be verbs: `start()`, `update()`, `render()`
- Boolean methods should be questions: `is_running()`, `has_component()`
- Getters should use noun form: `device()`, `keyboard()`
- Mutable getters should use `_mut` suffix: `keyboard_mut()`
- **No abbreviations**, loop variables and closure parameters included:
  `keyboard` not `kb`, `image` not `img`, `manager` not `mgr`, `button` not
  `btn`, `delta_time` not `dt`, `center` not `c`. One-letter bindings are
  for tight math in `common` only.
- **A converted value names its unit**: `position_meters`, `half_extents_meters`,
  `clamped_delta_time` — the reader must not have to find the conversion.
- **A binding names one thing.** Never reuse `b` for a button and then a
  behavior in the same function.

### Comment Policy
A comment earns its line by saying something the code cannot.
- `///` states the contract in a few lines: what the caller may rely on, what
  it must not do. Module docs describe the module's responsibility, not its
  history. A compiled doc example is a test and stays when it is the only
  executable pin on a public API.
- `//` survives only as a **pitfall**, an **invariant**, or a **failed approach**
  (the Firefox WebGPU crash rationale, the two-batcher painter's reason, the
  `Box<dyn Component>` downcast trap, the RwLock re-entrancy guard, the tie
  rule in `scores.rs`). Narration that restates the next line is deleted;
  numbered section headers (`// 3. Menu bar`) become function names.
- **Keep the reason, drop the tag.** Issue numbers, reviewer tags (`kimi F3`, `codex F1`),
  audit sections, sprint names and pattern codes (`GPP-15`) never appear in
  source; the sentence that explains the decision does. A comment that is
  only a tag is deleted. The gate (bare `#42` counts; six-digit hex is
  spared by the pattern) reads comments only, from the `//` on, so a string
  that names a tool or an entity `#7` is no match:
  ```sh
  grep -riEn "//.*(kimi|codex|astra|gemini|issue #[0-9]+|GPP-[0-9]+|audit §|\(#[0-9]+\)|#[0-9]{1,4}\b|Sprint [0-9])" crates src examples --include=*.rs
  ```
  prints nothing. Nothing runs it at commit time: it is `/finish-task` Gate 3
  and part of every batch gate, run by hand.
- Changelog prose belongs in `log_archive.md`, dated, not in a module doc.

### No `#[allow]`
A lint is a design signal, not noise to silence.
- `too_many_arguments`: bundle the per-call inputs into a context struct
  built once by the caller (`HandlerFrame { input, delta_time, physics }`)
  or pass the owning value (`&Behavior`) and destructure inside. Never a
  tuple parameter — that is the allow in another costume.
- `should_implement_trait`: rename (`WidgetId::hashed`, not `from_str`).
- A destructure that cannot fail by construction still logs before an early
  return; a silent `let … else { return }` hides a dispatch bug.
- The one standing exception, `arc_with_non_send_sync` in `renderer.rs`,
  carries its reason in the comment above it.

### Rust Idioms
- Prefer `impl From<T>` over custom conversion functions
- Use `Option<T>` for values that might be absent
- Use `Result<T, E>` for operations that might fail
- Implement traits like `Default` where appropriate
- Use `#[derive]` for common traits when possible
- Prefer ownership with borrowing over raw pointers
- Use strong typing over stringly-typed code

## Patterns Reference

### Manager Pattern (January 2026)
Extracts responsibilities from monolithic classes into focused managers following SRP:

```rust
// BEFORE: GameRunner had 15+ responsibilities
// AFTER: Responsibilities distributed to focused managers

// GameLoopManager - Frame timing and delta calculation
let mut loop_mgr = GameLoopManager::new();
let delta_time = loop_mgr.update();

// RenderManager - Renderer lifecycle
let mut render_mgr = RenderManager::new();
render_mgr.init(&window, clear_color)?;
render_mgr.render(&batches, &textures)?;

// WindowManager - Window management
let mut win_mgr = WindowManager::new(config);
let window = win_mgr.create(event_loop)?;
```

**Files:** `game_loop_manager.rs`, `render_manager.rs`, `window_manager.rs`

### Simple Game API Pattern

`Game::on_key_pressed` receives both the initial press and platform auto-repeat.
Use `context.is_key_repeat()` to skip repeat events for actions such as toggles.
The primary way to create games. Implement the `Game` trait:

```rust
use engine_core::prelude::*;

struct MyGame;

impl Game for MyGame {
    fn init(&mut self, ctx: &mut GameContext) {
        // Load assets, create entities, set initial state
        let player = ctx.world.create_entity();
        ctx.world.add_component(&player, Transform2D::new(Vec2::ZERO)).ok();
        ctx.world.add_component(&player, Sprite::new(0)).ok();
        
        // Load textures (init returns (), so handle the Result explicitly)
        let player_tex = ctx.assets.load_texture("player.png").expect("missing player.png");
    }

    fn update(&mut self, ctx: &mut GameContext) {
        // Game logic - run every frame
        // Access input, update entities, handle collisions
        if ctx.input.is_key_pressed(KeyCode::KeyD) {
            // Move player
        }
        
        // UI
        ctx.ui.label("Score: 100", Vec2::new(10.0, 10.0));
        if ctx.ui.button("play_btn", "Play", button_rect) {
            // Button clicked
        }
    }
}

fn main() {
    run_game(MyGame, GameConfig::new("My Game")).unwrap();
}
```

**Files:** `game.rs`, `game/game_trait.rs`, `game_loop_manager.rs`, `GameContext` struct

Lay out a screen-space HUD each frame in `Game::update` using `ctx.game_ui_bounds()`. It reports
the scene panel in the editor and the window in a standalone game, in the current UI points. Draw a HUD’s icons and labels in
the same UI pass, using `ctx.ui.image_region` for sheet cells. The scene camera moves world
sprites independently of the HUD.

### ECS Pattern
HashMap-based per-type component storage with type-safe queries:

```rust
// Components stored in per-type HashMaps via ComponentRegistry
world.add_component(&entity, Transform2D::new(pos)).ok();
world.add_component(&entity, Sprite::new(texture_handle)).ok();

// Type-safe queries - get entities with specific components
use ecs::{Single, Pair, Triple};
let transforms = world.query_entities::<Single<Transform2D>>();
let sprites_with_transform = world.query_entities::<Pair<Transform2D, Sprite>>();
let full_entities = world.query_entities::<Triple<Transform2D, Sprite, RigidBody>>();

// Type-safe component access — get/get_mut take EntityId by value, return Option
if let Some(transform) = world.get::<Transform2D>(entity) {
    println!("position: {:?}", transform.position);
}
// To update one component from another, read first, then get_mut sequentially
let offset = world.get::<Sprite>(entity).map(|s| s.offset);
if let (Some(offset), Some(transform)) = (offset, world.get_mut::<Transform2D>(entity)) {
    transform.position += offset;
}

// Efficient entity iteration
for entity in world.entities() {
    // Process entities
}

// Hierarchy methods via WorldHierarchyExt trait
use ecs::WorldHierarchyExt;
world.set_parent(child, parent)?;
let children = world.get_children(parent);
let descendants = world.get_descendants(root);
let roots = world.get_root_entities();
```

**Files:** `ecs/lib.rs`, `ecs/component.rs`, `ecs/entity.rs`, `ecs/world.rs`, `ecs/hierarchy_extension.rs`

### Immediate-Mode UI Pattern
`UIContext` layout and text sizes are points. `set_pixels_per_point` converts rectangles,
positions and scalar lengths at the boundary; host input and the frame's incoming window
size remain physical, and the stored draw list is physical. Text rasterizes at size × scale,
measurements round physical dimensions up before returning points, and wheel deltas remain
notches. A caller may change scale mid-frame: existing hit regions remain physical and a
tooltip retains its offered scale. The editor brackets the game's update and engine UI tail
at 1.0 while its own chrome uses the resolved preference.

UI described every frame rather than retained state:

```rust
// Begin frame
ui.begin_frame(&input, window_size);

// Create UI elements
ui.panel(UIRect::new(10.0, 10.0, 200.0, 150.0));
ui.label("Volume:", Vec2::new(20.0, 30.0));
let volume = ui.slider("volume", current_volume, slider_rect);

// If button clicked, returns true
if ui.button("play", "Play", button_rect) {
    // Handle click
}

// End frame (collects draw commands)
ui.end_frame();
```

**Files:** `ui/lib.rs`, `ui/context/`, `ui/draw.rs`

### Asset Manager Pattern
Centralized asset loading with caching (reads use `common::vfs::read`; edits write through `common::vfs::write` / `vfs::write_string`, and new assets use exclusive `vfs::write_new`). The asset browser renames/deletes whole companion families, preflights references and audio LICENSE stanzas, and protects open documents and song samples. File mutations have no undo; browser persistence queues all destination puts before source removals, so interrupted renames recover as visible duplicates:

```rust
// Load textures
let texture = ctx.assets.load_texture("player.png")?;

// Create programmatic textures
let white = ctx.assets.create_solid_color(1, 1, [255, 255, 255, 255])?;
let checkerboard = ctx.assets.create_checkerboard(
    64, 64, [100, 100, 100, 255], [150, 150, 150, 255], 8
)?;
// Raw RGBA8 pixel data (nearest-filtered — built for tileset strips/pixel art;
// path records the non-unique "#rgba" sentinel, not usable for scene save/load)
let tileset = ctx.assets.create_texture_from_rgba(64, 16, &rgba_bytes)?;

// Use assets in ECS
world.add_component(&entity, Sprite::new(texture.id)).ok();
```

**Files:** `assets.rs`, `texture.rs`

### Sprite Sheet Pattern (Aseprite or PNG with a sidecar)
Pass either an Aseprite master or a PNG to `load_sprite_sheet`. A master
defines its cell size with the canvas and its clips with frame tags. A PNG's
same-stem `.sheet.ron` sidecar (`sprites/deion_16.sheet.ron` for
`sprites/deion_16.png`) defines the pixel cell size, sampling filter, and
named clips. The loader derives the PNG grid from its dimensions and cell size.

```ron
// assets/sprites/deion_16.sheet.ron
SheetFile(
    version: 1,
    cell: (16, 16),          // PIXEL cell size — what the artist knows
    filter: Nearest,         // omitted defaults to Nearest (sheets are pixel art)
    clips: [
        ("idle", (frames: [0, 1, 2, 3], fps: 6.0, looping: true)),
        ("walk", (frames: [8, 9, 10, 11], fps: 10.0)),  // `looping` defaults true
    ],
)
```

```rust
// One call loads the PNG (with the sidecar's filter) and its clips.
let sheet = ctx.assets.load_sprite_sheet("sprites/deion_16.png")?;

let hero = ctx.world.create_entity();
ctx.world.add_component(&hero, Transform2D::new(Vec2::ZERO)).ok();
ctx.world.add_component(&hero, sheet.sprite()).ok();   // bound to the texture, first cell

let mut animation = sheet.animation();                  // grid + clips + sheet path
animation.play("walk");                                 // clip NAMES are the API
ctx.world.add_component(&hero, animation).ok();
```

Playback rules worth knowing:
- Pass `sprites/deion.aseprite` or `sprites/deion.ase` to load frames and tagged
  clips directly from an Aseprite master. A plain sprite assigned a master in
  the editor starts on its first cell, and so does a PNG with a `.sheet.ron`; a PNG's
  scene file holds that cell's region. When a scene loads a master, a region of
  `(0.0, 0.0, 1.0, 1.0)` also selects the first cell. This applies to omitted and
  explicit defaults. A selected clip takes over when its frame resolves.
  Other regions retain their authored values until a clip supplies its frame.
- The editor refreshes file textures in place after a valid save. A master
  reload updates live sprites, thumbnails, grids, and clips. Paused animations
  keep their position when possible. A missing tag stops the animation on the
  first cell and retains its name. A game-held `SpriteSheet` is a snapshot.
  Load it again to read the latest grid and clips, as a game's `init` does on
  a new play session.
- **`play(name)` always restarts** at frame 0 — it's a transition call. From
  code that re-asserts its clip every frame (a state machine), use
  **`ensure_playing(name)`**, which only restarts when the named clip isn't
  already the one playing. `resume()` continues a paused clip; `stop()`
  deselects it entirely.
- Both return `false` for an unknown clip name: a warned no-op that leaves the
  current clip running, never a panic.
- While a clip is selected and its frame resolves, `SpriteAnimation` **owns**
  `Sprite.tex_region` — `SpriteAnimationSystem` overwrites it every frame from
  `frame_tail.rs`, using the same time-scaled delta as particles, so a paused
  game (`ctx.time_scale = 0.0`) freezes animations for free.
- `is_finished()` is true once a **non-looping** clip has run past its last
  frame and stopped — false for a looping clip, a paused one (its last frame
  included), and no clip. The update that lands on the last frame leaves it
  playing for that frame's duration; the update after it is the one that
  stops the clip, so a three-frame clip at 10 fps stepped by 0.1 s is finished
  on the third update, not the second. `play` and `ensure_playing` **restart** a finished clip, so check
  `is_finished()` before re-asserting the clip you are waiting on.
- Authored sidecars fail loud at load: unknown version, zero cell size, empty
  `frames`, a non-finite/non-positive `fps`, or a frame index past the last
  cell is an error naming the file and the clip. `load_sprite_sheet` validates
  **before** loading the texture, so a bad sheet leaves no handle behind.

**What a master's tags become.** A clip is a list of cells at one rate, so the engine and
`export_sheet.py` write out the tags that are not one already, the same way:

| tag | cells of frames `a b c` |
|---|---|
| Reverse | `c b a` |
| Ping-pong, looping | `a b c b`: neither end shows twice |
| Ping-pong Reverse, looping | `c b a b` |
| either ping-pong with a repeat of 1 | one way only, as Aseprite plays it |
| frames held for different times | each repeated at the longest step they share: 100 ms and 200 ms become `a b b` at 10 fps |

A tag of mixed durations may become at most 128 cells; past that the load names the tag and its
step, since durations such as 100 ms and 33 ms share only 1 ms. A repeat other than 0 or 1 is
refused.

**Measured sheets (`SheetSpec`).** A game that draws pixel art at one art pixel per
window pixel names each sheet once as a `SheetSpec` constant — the synced path, the
cell size, and the opaque bounds of its reference frame, all measured from the PNG.
`spec.scale()` is the `Transform2D.scale` that draws the cell at 1x (`cell /
RENDER_UNIT`), and `spec.sprite_offset()` is the `Sprite.offset` that lands the
artwork's opaque centre on the entity, so a collider or a hit extent sized from the
same bounds always agrees with what is drawn. Never scale a sprite to fake a
footprint; re-measure the art.

```rust
const MEATBALL: SheetSpec = SheetSpec {
    path: "sprites/ai_tong_meatball.png",
    cell: Vec2::new(48.0, 64.0),
    bounds: (Vec2::new(9.0, 27.0), Vec2::new(40.0, 58.0)),   // opaque box, art px, Y down
};
let sprite = sheet.sprite().with_offset(MEATBALL.sprite_offset());
let transform = Transform2D::from_parts(position, 0.0, MEATBALL.scale());
```

`spec.position_for_cell(cell_centre)` is the inverse: where the entity stands for its
cell to be centred on `cell_centre`. A pixel-snapped game lays its cells on whole pixels
this way and lets the body's centre, and its collider's, land on a half pixel. A game
holds `SpriteSheet::placeholder()` in a sheet field until its `init` loads the real one,
and writes a style guide's `0xRRGGBB` ramp entry as a tint with `rgb(hex)`.

**State machines and lifetimes.** A game (or a scene, or a script) declares
`ClipStateMachine` instead of polling clips by hand: a table of
`state → (clip, OnFinished)`, where finishing that clip `Stay`s,
`Next(another state)`s, or `Despawn`s the entity. `ClipStateMachineSystem`
runs in the frame tail right after `SpriteAnimationSystem`, applies the
finished clip, and keeps the current state's clip selected — a machine that
has moved on plays the new state's clip in the same frame. `transition_to` a
state the machine is already in is a no-op, so a per-frame re-assert never
restarts a clip. Guard movement with `ctx.scripts`/scripts or with the
machine's `machine().elapsed()`; the machine itself has no guard vocabulary.
`ClipStateMachine::single(clip)` is the one-state machine that plays a clip and
holds it, `ClipStateMachine::one_shot(clip)` the detached effect that plays once
and despawns, and `set_clip_state(world, entity, state)` is game code's
transition — a no-op on an entity without a machine.

`LifetimeSystem` runs in the same tail on the same time-scaled delta, so an
entity carrying `Lifetime` expires whether or not the game owns a system —
a game that owns its own `LifetimeSystem` would step it twice and halve every
lifetime, so it must not.

From Rhai, `view.current_clip(name)`, `view.clip_finished(name)` and
`view.clip_state(name)` read the same data, and `cmd.play_clip`,
`cmd.ensure_clip` and `cmd.set_clip_state` drive it — `play_clip`/`ensure_clip`
are refused on a machine entity, which owns its clip (`docs/SCRIPTING.md` § 4).

**Pixel snapping.** `GameConfig::with_pixel_snap(bool)` is **off** by default;
on, it moves each game sprite's origin onto a whole device pixel after the
camera transform, which is what keeps pixel art crisp at an integer
world→device factor. It is applied to the game's sprite batcher only — UI
geometry is authored in screen space and is left alone. It snaps only while
the factor is whole on both axes: at a non-integer factor, snapping neighbours
independently opens a seam between tiles — frogger's board showed one as a
black line across the screen (2026-09-15) — so there it is a no-op and every
origin stays as authored. That makes it safe to leave on for a game the editor
zooms; the 1× re-skins turn it on.

A standalone native game with pixel snapping requests its configured window
size in device pixels. When display scaling changes, it asks to keep the
current device-pixel dimensions, including any manual resize. A 720×768
board therefore still fits a 720×768 window surface at 200%. The editor
uses display points for its window so the chrome keeps its usable size.

In scene RON the component stores its sheet path plus a baked snapshot; the
sidecar wins on load, so re-cutting a sheet propagates to every scene without
re-saving any of them:

```ron
SpriteAnimation(
    sheet: Some("sprites/deion_16.png"),
    grid: (cols: 4, rows: 2),        // baked fallback if the sidecar is missing
    clips: [("walk", (frames: [0, 1, 2, 3], fps: 8.0, looping: true))],
    autoplay: Some("walk"),          // written only for an animation that was playing
)
```

**Files:** `engine_core/sheet_file.rs` (schema SSOT), `engine_core/assets/sprite_sheet.rs`,
`ecs/sprite_components.rs`, `ecs/sprite_system.rs`, `engine_core/scene_data.rs` (`ClipData`/`GridData`)

### Generic Component Inspector Pattern
Display any Serialize component without hardcoding field display logic:

```rust
use editor::inspector::{inspect_component, InspectorStyle};

// Works with any component that implements Serialize
let style = InspectorStyle::default();

// Display component fields automatically
if let Some(transform) = world.get::<Transform2D>(entity) {
    y = inspect_component(ui, "Transform2D", transform, x, y, &style);
}
if let Some(sprite) = world.get::<Sprite>(entity) {
    y = inspect_component(ui, "Sprite", sprite, x, y, &style);
}

// Inspector automatically:
// - Extracts fields via JSON serialization (serde)
// - Handles nested objects (Vec2, Vec3, Vec4)
// - Displays arrays with count and inline formatting
// - Formats floats with 2 decimal precision
// - Recursively renders complex types with indentation
```

**Benefits:**
- Single implementation handles all component types
- New components automatically work in inspector
- No per-component display code needed

**Files:** `editor/src/inspector.rs`

### Scene Serialization Pattern
Load entire game levels from RON files:

```rust
// Scene definition (hello_world.scene.ron)
SceneData(
    name: "Hello World",
    physics: Some(PhysicsSettings(
        gravity: (0.0, -980.0),
        pixels_per_meter: 100.0,
    )),
    prefabs: {
        "Player": PrefabData(
            components: [
                Transform2D(position: (0.0, 0.0)),
                Sprite(texture: "#white", color: (0.2, 0.4, 1.0, 1.0)),
                RigidBody(body_type: Dynamic, linear_damping: 5.0, can_rotate: false),
            ],
        ),
    },
    entities: [
        EntityData(
            name: Some("player"),
            prefab: Some("Player"),
            overrides: [Transform2D(position: (-200.0, 100.0))],
            // A sound named by path, played by `ctx.emitters.play(player, ctx.world)`
            components: [SoundEmitter(sound: Path("sounds/jump.wav"), volume: 0.8)],
        ),
    ],
)

// Load in code
let instance = SceneLoader::load_and_instantiate("scene.ron", &mut world, &mut assets)?;

// Spawn more copies of a prefab at runtime (Prototype pattern) — an override
// names only the fields it changes, the same merge as scene-file overrides
let at = ComponentData::Transform2D { position: (64.0, 0.0), rotation: 0.0, scale: (1.0, 1.0) };
let ball = instance.spawn_prefab(&mut world, &mut assets, "Player", &[OverrideData::fields(at, &["position"])])?;
```

**Files:** `scene_loader.rs`, `scene_loader_merge.rs` (the override merge), `scene_override.rs`, `scene_data.rs`, `examples/assets/scenes/*.ron` (games keep theirs in `../games/<name>/assets/scenes/`)

### Physics Integration Pattern
ECS-friendly 2D physics via rapier2d. Game-facing movement API is a single
function: **`PhysicsSystem::set_velocity(entity, linear, angular)`** — use it
for every "launch / move this body" case. Safe on entities spawned the same
frame (velocity buffered, applied once the body syncs). The older
`apply_impulse` pass-through is gone; if a behavior genuinely needs mass-aware
impulse semantics, reach into `physics_world_mut().apply_impulse(...)`.

```rust
// Add physics components
world.add_component(&entity, RigidBody::player_platformer()).ok();
world.add_component(&entity, Collider::player_box(80.0, 80.0)).ok();

// Physics presets for common scenarios
RigidBody::player_platformer()        // Dynamic with damping
Collider::player_box(width, height)   // Player box with high friction
Collider::platform(width, height)     // Static ground/platform

// Collision events: after each update, drain the frame's events ONCE and
// share the Vec among all consumers (gameplay reactions, pickups, ...).
// The Vec is owned — no borrow of physics is held, so handlers can freely
// call set_velocity / destroy_entity while iterating.
physics_system.update(&mut world, delta_time);
let collisions = physics_system.take_collision_events();
for c in &collisions {
    if c.event.started { /* destroy brick, play sound, ... */ }
}
```

**Files:** `physics/lib.rs`, `physics/components.rs`, `physics/presets.rs`, `physics/physics_system/`

### Input Mapping Pattern
Action-based input bindings. `InputMapping<A>` is generic — **games define their
own action enums** and evaluate them against the engine's `InputHandler` device
state. A new mapping is empty; nothing is bound implicitly.

```rust
use input::{InputMapping, InputSource};
use winit::keyboard::KeyCode;

// Define actions (any Copy + Eq + Hash type)
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum MyAction {
    MoveUp,
    Jump,
    Shoot,
}

// Bind inputs to actions (own this mapping in your game struct)
let mut actions = InputMapping::new();
actions.bind(MyAction::MoveUp, InputSource::Keyboard(KeyCode::KeyW));
actions.bind(MyAction::MoveUp, InputSource::Keyboard(KeyCode::ArrowUp));
actions.bind(MyAction::Jump, InputSource::Keyboard(KeyCode::Space));

// Check actions against device state (instead of raw inputs)
if actions.is_active(MyAction::Jump, ctx.input) {
    // Player is holding jump
}
if actions.just_activated(MyAction::Jump, ctx.input) {
    // Jump became active this frame (strict edge: pressing a second
    // bound key while one is already held does NOT re-trigger)
}
```

The engine ships an optional `GameAction` preset
(`InputMapping::with_default_bindings()` — WASD/arrows movement, Space/Enter
actions, gamepad 0 equivalents) used by scene-defined behaviors like
`PlayerControlled`; rebind via `BehaviorRunner::actions_mut()`.

**Files:** `input/input_mapping.rs`, `input/input_handler.rs`

### Player-Aware Input Pattern (the universal layer — use this in games)
`GameContext.players` carries an engine-owned `InputSettings`: per-player
bindings over the fixed `GameAction` vocabulary with device routing
(default: P1 = WASD + Space + mouse + gamepad 0; P2 = arrows + Enter +
gamepad 1). Bindings persist to JSON via `GameConfig::with_input_settings_path`
(file is hand-editable; defaults written on first run).

```rust
use engine_core::prelude::*;

fn update(&mut self, ctx: &mut GameContext) {
    // Digital queries, per player (Action1 = primary: fire/serve/confirm)
    if ctx.players.just_activated(PlayerId::P2, GameAction::Action1, ctx.input) {
        // player 2 fired
    }
    // Shared actions: either player can pause/restart
    if ctx.players.just_activated_any(GameAction::Menu, ctx.input) { /* pause */ }

    // Merged movement in -1.0..=1.0 (+y = up): digital keys/dpad merged
    // with the analog stick, clamped — analog paddle/ship control for free
    let dx = ctx.players.move_x(PlayerId::P1, ctx.input);

    // Single-player convention: the lone player listens to BOTH slots so
    // WASD, arrows, and either pad all work, through `solo()`, which leaves out
    // a key that a rebind swapped onto the other slot
    let players = ctx.players.solo();
    let axis = (players.move_y(PlayerId::P1, ctx.input)
        + players.move_y(PlayerId::P2, ctx.input)).clamp(-1.0, 1.0);

    // Runtime pad re-assignment (press-A-to-join screens)
    ctx.players.assign_pad(PlayerId::P2, Some(3));
}
```

Rules of thumb: gameplay never reads raw `KeyCode`s (debug keys like F1 are
the exception); menus keep using `MenuInput::read(ctx.input)` (it already
scans every connected pad); the mouse belongs to P1 (raw `ctx.input` reads
for pointer takeover are P1-only).

**Files:** `input/player.rs`, `engine_core/input_settings_io.rs`, `engine_core/contexts.rs`

### Pause Pattern (universal — every game ships it)
The engine owns the mechanism (`PauseMenu`: Menu/Esc/Start toggles, MenuInput
navigation, Resume/Restart/Quit-to-Title/Exit-Game); games own the meaning.
Title-screen Exit items work the same way: call `ctx.request_exit()`
and the engine performs the same clean shutdown as closing the window. Gate your
entire gameplay update on it, in pausable states only (GameOver keeps its
direct Menu→title exit):

```rust
// Top of the gameplay update, BEFORE physics/timers (pausable states only):
if matches!(self.state, GameState::Playing) {
    let action = self.pause.update(ctx.players, ctx.input, ctx.window_size);
    ctx.time_scale = self.pause.time_scale();   // freezes engine particles
    match action {
        PauseAction::Restart => { self.start_game(ctx); return; }
        PauseAction::QuitToTitle => { self.reset_to_title(ctx.world); return; }
        PauseAction::ExitGame => { ctx.request_exit(); return; }
        PauseAction::Resumed => return, // resume takes effect NEXT frame —
                                        // the keypress can't leak into gameplay
        PauseAction::Idle => {}
    }
    if self.pause.is_active() { return; } // frozen: no physics/input/logic
}

// End of the gameplay UI pass (frozen world stays visible underneath):
if self.pause.is_active() {
    self.pause.draw(ctx.ui, ctx.window_size, &self.menu_style());
}
```

**Files:** `engine_core/pause.rs` (mechanism + tests), any game's `gameplay/mod.rs` + `drawing.rs`/`ui.rs` (integration)

### Menu Chrome Pattern (windows, not floating text)
Menu screens draw inside a `MenuPanel`: opaque theme-tinted window with a
border, accent separator, corner ticks, ▶-cursor highlight rows, and a hint
footer. Style derives from the game's chaos theme so each game keeps its
identity:

```rust
fn menu_style(&self) -> MenuStyle { MenuStyle::from_theme(&self.current_theme()) }

fn draw_title(&self, ctx: &mut GameContext, selection: u8) {
    let style = self.menu_style();
    let panel = MenuPanel::new("MY GAME", ctx.window_size / 2.0, 360.0, 3);
    let mut y = panel.begin(ctx.ui, &style);
    for (i, item) in ["1 Player", "2 Player", "Achievements"].iter().enumerate() {
        y = panel.item(ctx.ui, y, item, i as u8 == selection, &style);
    }
    panel.hint(ctx.ui, "W/S or D-Pad navigate - SPACE/ENTER or click confirm", &style);
}
```
`item_colored` keeps caller-chosen row colors (breakout's level roster);
`line` adds non-selectable rows (game-over panels); `draw_as_overlay` wraps
the window in an input-blocking dimmed overlay (how the pause menu renders).

**Menus are mouse-clickable (Aug 2026).** In the input half of a menu screen,
build the SAME panel geometry the drawing half renders (title text doesn't
matter, center/width/rows do) and read `panel.mouse_select(ctx.input)`:
`hovered` (reported only on frames the mouse moved, so a resting cursor never
fights keyboard navigation) overwrites the selection; `clicked` selects that
row AND confirms it — treat it exactly like `MenuInput.confirm`. `PauseMenu`
does this internally, which is why `pause.update` takes `ctx.window_size`.

```rust
let input = MenuInput::read(ctx.input);          // Space/Enter/NumpadEnter, pads
let mouse = panel.mouse_select(ctx.input);       // hover + click
if let Some(row) = mouse.hovered { self.selection = row; }
self.selection = input.navigate(self.selection, 3);
if input.confirm || mouse.clicked.is_some() {
    if let Some(row) = mouse.clicked { self.selection = row; }
    // enter the selected item
}
```

**Files:** `engine_core/menu_panel.rs`, examples in every game's `drawing.rs`/`ui.rs`

### Startup Cards Pattern (the studio and the engine, before the game)
A game names the cards shown before it starts; the engine runs them. The engine
carries no card of its own — the art is the game's, synced like any sheet.

```rust
let config = GameConfig::new("Tong")
    .with_startup_splashes([
        "sprites/ai_be_insiculous_320x192.png",            // the studio card first
        "sprites/ai_insiculous_2d_cubert_splash_320x192.png", // then the engine's
    ])
    .with_window_icon("sprites/ai_insiculous_2d_cubert_icon_64x64.png");
```

What the engine guarantees, so a game needs nothing else:
- **The game is held**: while a card shows, `init`, `update`, the frame tail,
  `render` and the key handlers never run — the first `update` sees the world
  it always has. `init` runs on the frame after the cards' black handoff frame.
- **Timing**: each card fades in 0.25 s, holds 1.5 s, fades out 0.25 s, drawn at
  the largest whole scale up to 2 that fits (never below 1; a smaller window
  crops it), centred, over its own top-left pixel's colour. A hidden browser
  tab holds the clock.
- **Skipping**: any key, mouse button or pad button skips to the next card once
  the current one has faded in — a press made to focus the page cannot erase a
  card unseen. The game's first 0.2 s after the cards swallow new presses
  (keys, buttons and pad-stick crossings), so a player mashing through the
  cards does not also press the title's first row.
- **Where there are none**: the editor and the playground drop a game's cards
  and icon; `GameHarness::new` drops the cards, so a game's harness tests boot
  straight to the game; `GameHarness::with_startup_splashes` keeps them, and a
  `context()` call while a card shows panics. A card that will not load is
  logged and skipped.

`AssetManager::image_backdrop(path)` is the decode behind the backdrop — a
file's size, its top-left colour and the last row holding anything else,
resolved like any texture path. A title screen's art goes through
`TitleArt::load`, which measures where the art's content ends; `title_layout`
puts the art at the window's top and the menu panel 18 px under that row —
or the plain centred panel when the window is too small, the art did not load,
or nothing is drawn on it — and `draw_title_art` fills the window with the
art's backdrop and draws it, before the panel. The game reads the same layout's
`panel` for its mouse hit-test, and gives `TitleMenu.rows` from its own title
list, never a literal.

**Files:** `engine_core/startup_splash.rs` (the cards and the lifecycle),
`engine_core/game/startup_frame.rs` (the runner's startup frame),
`engine_core/tests/startup_splash.rs` (the contract)

### Chaos Mode Pattern (Cross-Game Theme)
Every game built on the engine is expected to support a four-tier intensity
theme: **Normal / Insane / Ridiculous / Insiculous** (= both insane and
ridiculous). The engine carries the *selection*; each game decides what the
variants *mean*.

```rust
use engine_core::prelude::*;

// Startup: set once via the config...
let config = GameConfig::new("My Game").with_chaos_mode(ChaosMode::Insane);

// ...or let the player pick at runtime and store on your own struct.
// Branch gameplay with the helper predicates:
if self.chaos_mode.is_insane()     { /* per-game "insane" behavior */ }
if self.chaos_mode.is_ridiculous() { /* per-game "ridiculous" behavior */ }

// Iterate all four variants for menus:
for mode in ChaosMode::ALL { println!("{}", mode.label()); }
```

`is_insane()` / `is_ridiculous()` both return true for Insiculous, so wiring
both flags independently gives you "both behaviors at once" for Insiculous
mode for free.

For the *look* of each mode, `ChaosTheme::for_mode(mode)` (prelude) provides
the shared per-mode palette (bg/structure/accent/grid colors, HUD banner,
particle-count multiplier); games override individual fields with
struct-update syntax where their art differs.

**Files:** `crates/engine_core/src/chaos_mode.rs`, `game_config.rs`, `contexts.rs`

### Resource Acquisition Is Initialization (RAII)
Used throughout for resource management:

```rust
// WebGPU resources managed via Arc
let texture: Arc<Texture> = device.create_texture(&desc);
let view: Arc<TextureView> = texture.create_view(&Default::default());

// Auto-cleanup when last Arc dropped
drop(view); // Texture still alive if others hold Arc
drop(texture); // Now fully cleaned up
```

**Files:** `renderer/renderer.rs`, `renderer/texture.rs`

### Component Registry Pattern
Unified component definition with metadata for scene serialization and editor inspection:

```rust
// Option 1: Derive macro (preferred for new components)
use ecs::DeriveComponentMeta;
use ecs::component_registry::ComponentMeta;

#[derive(Debug, Clone, Serialize, Deserialize, DeriveComponentMeta)]
pub struct Health {
    pub value: f32,
    pub max: f32,
}

// Option 2: define_component! macro (includes Default impl)
define_component! {
    pub struct Stamina {
        pub value: f32 = 100.0,
        pub max: f32 = 100.0,
    }
}

// ComponentMeta trait provides runtime type info
assert_eq!(Health::type_name(), "Health");
assert_eq!(Health::field_names(), &["value", "max"]);

// Global registry (built-ins registered at first access). GAMES REGISTER
// THEIR OWN COMPONENTS in main(), before run_game — one line buys scene
// save/load, editor snapshot/clipboard survival, the Add Component popup's
// "Game" section, and command-API set/add/remove/describe (issue #43):
ecs::register_components(|r| r.register::<Health>());
// (register_transient::<T>() = editable but never written to scene files.
// Rules: T needs ComponentMeta + Serialize + Deserialize + Default; never
// store raw EntityId fields — ids aren't stable across save/load; and the
// standalone editor binary can't see game types — edit game scenes from the
// game's own binary via run_game_with_editor.)

ecs::with_global_registry(|registry| {
    assert!(registry.is_registered("Transform2D"));
    assert!(registry.is_registered("Health"));
});

// Create/attach components dynamically by name from JSON
let json = serde_json::json!({"value": 50.0, "max": 100.0});
ecs::with_global_registry(|r| r.insert_component(&mut world, entity, "Health", json))?;
```

**Built-in Components with ComponentMeta:**
- `Transform2D` - position, rotation, scale
- `Sprite` - texture_handle, offset, rotation, scale, color, depth, tex_region
- `Camera` - position, rotation, zoom, viewport_size, is_main_camera, near, far
- `SpriteAnimation` - fps, frames, playing, loop_animation, current_frame, time_accumulator

**Files:** `ecs/src/component_registry.rs`, `ecs/src/sprite_components.rs`, `ecs_macros/src/lib.rs`

### Script Pattern
Modular entity logic through Rhai scripts and native descriptors:

```rust
// Entities declare scripts via the Scripts component
let mut paddle_ref = ScriptRef::new("paddle_controller");
paddle_ref.source_path = "scripts/paddle.rhai".to_string();
world.add_component(&entity, Scripts(vec![paddle_ref])).ok();

// A game registers its own native descriptors (the engine's `engine::rotate`
// is registered already — registering an id twice panics at startup)
const SPIN: ScriptDescriptor = ScriptDescriptor {
    id: "my_game::spin",
    display_name: "Spin",
    category: "Motion",
    params: &[ParamSpec { name: "turns_per_second", default: ScriptValue::F32(1.0) }],
    make: || Box::new(SpinBehavior),
};
impl Game for MyGame {
    fn register_scripts(&mut self, registry: &mut ScriptRegistry) {
        registry.register(SPIN);
    }
    fn update(&mut self, ctx: &mut GameContext) {
        // The runner is engine-owned but the GAME steps it, because the game owns the
        // physics step it wraps: early_update before, update after with the drained
        // collisions. The editor's ProjectHost does exactly this for every project.
        ctx.scripts.early_update(ctx.world, ctx.input, ctx.players, ctx.delta_time, Some(&mut self.physics));
        self.physics.update(ctx.world, ctx.delta_time);
        let collisions = self.physics.take_collision_events();
        ctx.scripts.update(ctx.world, ctx.input, ctx.players, ctx.delta_time, &collisions, Some(&mut self.physics));
    }
}
// At session start: ctx.scripts.reset(ctx.world, ctx.assets.base_path())

// Rhai scripts define optional early_update (pre-physics) and update (post-physics) hooks:
// // @param speed: f32 = 120.0
// fn update(me, view, params, cmd, dt) {
//     let dir = view.move_x(0);
//     cmd.set_velocity_x(me, dir * params.speed);
// }
```

**Files:** `engine_core/src/scripting/`, `ecs/src/blackboard.rs`, `docs/SCRIPTING.md`

### Conductor Pattern (songs, triggers, sources and scene sounds)
A song is a MIDI file and its `.mid.ron` sidecar (`docs/SONG_FORMAT.md`): a background
score that plays by itself, and bindings — named actions that play a part on an
instrument when the game triggers them, on the beat grid.

```rust
fn init(&mut self, ctx: &mut GameContext) {
    // The sidecar's SoundFont and sample paths are relative to the game's asset base,
    // which the engine hands the audio manager; the MIDI path is the one given here.
    let song = format!("{}/music/theme.mid", ctx.assets.base_path());
    if let Err(error) = ctx.audio.play_song(song) {
        log::warn!("no song: {error}");
    }
}

fn on_brick_hit(&mut self, ctx: &mut GameContext, brick: EntityId) {
    let source = ctx.sources.entity(brick);           // the brick's own activation
    ctx.sources.trigger(ctx.audio, "hit", source);    // refused → counted, never an error
}
```

- **One music slot.** `play_song` and `play_music` share it, last request wins across
  both kinds, and nothing is replaced until the new request has loaded. **`stop_music`
  and `stop_song` each stop their own kind, pending included — call both to silence
  everything.**
- **Headless, a song runs on a virtual clock.** A disabled manager with no device
  (`GameHarness`, tests) plays the song on a clock advanced by the wall time between
  `update()`s, so `song_position`, `beat_crossed` and the conductor's counters
  (`song_snapshot()`) move; before the web's first gesture the song waits pending.
- **Three kinds of source** on `ctx.sources`: `entity(id)` for an entity — its notes
  end when it does; `game()` for a sound that must outlive whatever caused it (a brick's
  explosion); `menu()` for the menus. Each keeps one activation, so repeated triggers
  walk one shared cursor; the game and the menu are never ended by the reconcile.
- **The same-frame rule.** The frame tail, after the lifetime pass and before the
  hierarchy, submits the triggers scripts queued this frame (`cmd.trigger`), then ends
  the source of every entity that is gone. An entity that triggers and despawns in one
  frame plays its note and has it released at once — trigger on `game()` for a sound
  that must ring on. A world replaced wholesale (the hierarchy reset is filed) flushes
  every source instead and drops that frame's triggers; a song change flushes nothing,
  and a live entity keeps its source into the next song.

**Scene sounds.** A scene names a sound on an entity with a `SoundEmitter`:

```ron
SoundEmitter(
    sound: Path("sounds/beep.wav"),   // a recorded file, relative to the asset base;
                                      // or Binding("hit"), a binding of the playing song
    volume: 0.8,                      // a recorded sound's level (a binding's is the song's)
    play_on_spawn: true,              // play the first frame the engine runs with it
    looping: false,                   // a recorded loop plays until stopped or its entity goes
    spatial: Some(Spatial(max_distance: 8.0)),  // level and pan from the main camera
)
```

- **Game code plays it through `ctx.emitters`**: `play(entity)` and `stop(entity)` queue a
  request; `playing`, `plays`, `last_mix`, `failed_loads` and `refused` read what the
  engine did. A one-shot played again starts another instance (every jump is heard); a
  loop already running is left alone. Scripts have `cmd.play_sound` and `cmd.stop_sound`
  (`docs/SCRIPTING.md` § 4).
- **The pass runs in the frame tail after the transform hierarchy**, so a child emitter
  is heard from where its parent put it this frame, and **only while `time_scale` is
  not zero**: the editor freezes the engine outside Play that way, so a scene's spawn
  sounds fire on Play's first frame, and a paused game starts nothing while its loops
  play on. An emitter whose entity is gone, or whose component was removed, is stopped
  in that frame's tail; a world replaced wholesale stops them all.
- **Spatial is 2D and in world units**: the gain falls from `volume` at the camera to
  silence at `max_distance`, and the pan is the emitter's offset to the side over
  `max_distance` (`spatial_mix`). The main camera is the listener; there is no
  occlusion. A binding is never spatial and never loops — the scene loader refuses
  either, naming the entity.
- **The handle lookup is public**: `ctx.assets.resolve_sound(path, ctx.audio)` loads a
  recorded sound once by its path and serves the handle after; a path that fails is
  warned about once and remembered. Play the handle through `ctx.audio`, whose
  `play_with_settings` returns a `PlaybackId` to stop (`stop_playback`) or re-mix
  (`set_playback_mix`, volume and pan) that instance alone.

**Authoring a song.** Songs are composed in MIDI Evil, which exports the `.mid`; the
editor's Conductor panel maps it. With MIDI Evil as the Music tool, a `.mid` tile opens in it
through External Tools, at its first part's track (`docs/EXTERNAL_TOOLS.md`). `song init <path.mid>` writes a new sidecar beside an exported
`.mid` (its background on the project's first bank under `soundfonts/`), and an unmapped
`.mid` opened from the Conductor panel's Songs list or with `song open` starts on the same one.
The map is the Conductor panel's sidebar, or the command API's `song edit <SongEdit>` with the map
verbs (`AddPart`, `AddInstrument`, `SetBinding`, `SetProvenance`, …) — a score edit such as
`AddNote` is refused naming MIDI Evil — and `song` and `song notes` check what the document
holds (`docs/EDITOR_COMMAND_API.md` § Songs). Save writes the sidecar and the song's stanza
in its home folder's `LICENSE` and copies each sample into the song's own folder, each file
by a temporary file and a rename (`docs/SONG_FORMAT.md` § How the Conductor panel saves). An
agent's first cut goes under `assets/ai/music/` with the `ai_` prefix; a person's pass
promotes it to `music/`.

**Shared-part modes** (`docs/SONG_FORMAT.md` § Modes). `Loop` plays the part's units in order
and wraps — a melody walked by hits. `Sequence` plays them once and is silent until the song
loops — a phrase that must not repeat. `AtSongPosition` plays whatever unit is sounding at the
song's position — harmony that always fits the chord. A `Loop` or `Sequence` unit plays over
whatever chord is sounding, so write it to fit every chord or use `AtSongPosition`.

**Custom instruments.** A `.wav` dropped on the Conductor panel (or imported on the web playground)
becomes a `Sample(…)` instrument: its root note, gain and one-shot or gated playback in the
sidebar, and an author and license Save requires before it writes anything; Save copies it to
`music/samples/<song path, / as __>/` with a `LICENSE` naming it.

**Sources: eligibility and lifecycle.** An entity, the game or the menu triggers under its
own source (above). Whether an entity may sound is the game's policy, never the song's — a
binding is never spatial — so a game gates its own triggers on the camera's view and ends the
source with `ctx.sources.end` on the frame its entity leaves it; its next trigger back in
view activates it anew. Despawning ends it in the frame tail. Mint triggers in game code
where eligibility matters: a script's `cmd.trigger` reaches the conductor before the game
can gate it. `examples/conductor_demo.rs` is the worked case.

**Crowd limits.** Each SoundFont instrument holds 24 waiting note-ons (a quantized trigger
past them is refused whole) and 24 sounding notes (past those it releases its oldest); a
sample instrument 16 live voices and a fade budget of 16,
past which the newest trigger is refused whole; the conductor schedules at most 512 events.
A refused trigger moves no cursor and is counted — `song_snapshot()`'s `rejected_triggers`,
`late_triggers`, `stale_triggers`, and `ctx.sources.refused_triggers()` for what never reached
the conductor.

**Volume.** The background plays on the music bus and every triggered note on the sfx bus:
music at 0 keeps the hits, sfx at 0 keeps the song, and the clock runs at both.

**A song reloaded at the bar.** `ctx.audio.replace_song_at_seam(path)` prepares a changed song
off the frame and swaps it in at the next bar line, at the same bar and the same fraction of it,
keeping the transport and the label; `take_song_replacements()` says what happened to each request.

**Beat timing.** `beat_crossed(Subdivision::Bar | Beat | Eighth | Sixteenth)` (the subdivision
is in the prelude) is latched once an `update`, so a long frame reports one crossing. A
position runs ahead of what is heard by `latency_samples` and the device's own buffers — one to
two pulls of about 43 ms — so something drawn to the music asks `beat_heard(…)` instead: the same
crossings, each held until its boundary reaches the speaker by `ctx.audio.output_latency()`.
`GameMusic::beat_pulse` does. What a browser's pipeline or a wireless speaker adds is not known to
the engine; a host that measured it calls `set_output_latency`.

**Pause.** The game's pause is `ctx.time_scale = 0`: the world, the emitters and a game's own
clock stop, and the song plays on. The song's pause is `ctx.audio.pause_song()`: its clock
holds, every note is released, and a trigger is rejected with its cursor kept until
`resume_song`. A pause menu that jams over its music wants the first and never the second.

**In the editor.** Editing is silent: `EditorGame::init` remembers and stops whatever music the
game's `init` asked for, and a Play session with no song open in the Conductor panel asks for it
again on its first frame — so a game that starts its music once at `init` is heard in Play, and a
match start that decides by the slot (Tong's) finds its own song there and seeks it to the top.
With a song open in the Conductor panel, the saved song is the session's music instead. Stop
silences the slot whoever filled it; the next Play asks again. A saved song changed on disk during
Play is heard from the next bar line; a new score that renames a track a part selects is refused
on the status bar and in the console, and the old song plays on.

**A game's music module.** The rules every game with a song carries live in
`engine_core::game_music::GameMusic` (prelude), so a game's own `music.rs` names only its song and
its moments:

```rust
// built with the game: GameMusic::new(SONG_PATH, "food pyramid", "FOOD_PYRAMID_TELEMETRY")
// end of init, after the world is built
self.music.game.start(ctx);
// top of update: the telemetry line appends the game's own counts
let bricks = self.music.counts.bricks;
self.music.game.update(ctx, || format!("bricks={bricks}"));
// every match start
self.music.game.restart(ctx);
// at each moment, the game triggers and counts
let source = ctx.sources.game();
ctx.sources.trigger(ctx.audio, "brick", source);
// the pause gate's end: a move in the menu jams one unit of the `menu` binding
self.music.game.follow_pause(ctx, self.pause.is_active(), "menu");
// a running frame: the visual is the game's
if let Some(pulse) = self.music.game.beat_pulse(ctx) { /* Bar: the full ripple; Beat: a quarter */ }
```

`restart` decides by the song in the slot, never by a flag `init` set: none — a preview that ended
took it — requests the game's song; the game's own goes back to its top; another is left alone,
since in the editor it is the Conductor panel's audition, unless it played to its end. That is
what lets the editor stop and replay the slot around the game. `follow_pause` reads `MenuInput`,
never the menu's selection, which follows a resting pointer, and jams nothing on the frame the
menu opens.
`beat_pulse` answers once an update, the bar before the beat. A song that will not load is
logged once at error, `song_failed()` stays true, and every `restart` asks again. Tong
(`../games/pong/src/music.rs`) and The Food Pyramid (`../games/breakout/src/music.rs`) are the
worked cases.

**Files:** `engine_core/src/sound_sources.rs`, `engine_core/src/game_music.rs`, `engine_core/src/sound_emitters.rs`,
`engine_core/src/assets/sound_library.rs`, `engine_core/src/scripting/triggers.rs`,
`engine_core/src/game/frame_tail.rs`, `ecs/src/sound_emitter.rs`, `audio/src/manager/song.rs`,
`audio/src/manager/playback.rs`, `audio/src/pan_source.rs`, `examples/conductor_demo.rs`
(two enemy kinds on one part, eligibility, despawn, the two pauses, `--stress`)

## Current Known Limitations

Open technical debt lives on the **Studio Board** as issues with the
`tech-debt` label (`gh issue list -R beinsiculous/insiculous_2d --label
tech-debt`; games debt on the game's own repo). Resolved history (incl. the
closed Jul 2026 Game Programming Patterns audit): `log_archive.md`. Do not
list debt here — this file documents APIs and patterns, not status.

---

## Quick Reference

### File Structure
```
/home/jedi/RustroverProjects/insiculous_2d/
├── CLAUDE.md                   # Main agent ruleset (AGENTS.md is a symlink to it)
├── training.md                 # This file - AI pair programming guide
├── PROJECT_ROADMAP.md          # Vision + settled decisions (open tasks = Studio Board issues)
├── log_archive.md              # Completed/resolved work (history)
├── README.md                   # Project overview
├── crates/
│   ├── engine_core/           # Core engine (Game API, managers, scene pipeline)
│   ├── renderer/              # WGPU rendering (sprites, batching, bloom)
│   ├── ecs/                   # Entity Component System
│   ├── ecs_macros/            # #[derive(ComponentMeta)]
│   ├── input/                 # Input handling + generic action mapping
│   ├── ui/                    # Immediate-mode UI framework
│   ├── physics/               # Rapier2d physics integration
│   ├── audio/                 # Audio playback via rodio
│   ├── music_midi/            # Song sidecar, MIDI data, tempo map, sequencer, conductor (no I/O)
│   ├── common/                # Shared types (Rect, Color, Time, CameraUniform)
│   ├── editor/                # Editor panels, inspector, gizmos, undo/redo
│   └── editor_integration/    # EditorGame<G> wrapper, run_game_with_editor()
├── examples/                  # hello_world, editor_demo, behavior_demo
└── ../games/                  # Sibling dir: one cargo project per game (pong, breakout, space_invaders, snake, asteroids)
```

### Key Commands
```bash
# Run all tests
cargo test --workspace

# Run specific crate tests
cargo test -p engine_core
cargo test -p renderer
cargo test -p ecs

# Run demos
cargo run --example hello_world
cargo run --example editor_demo --features editor

# Check for TODOs (should be 0)
grep -r "TODO:" crates/ --include="*.rs" | wc -l

# Run with output
cargo test -- --nocapture
```

### Test Status Summary
Do not trust hardcoded test counts in docs — run `cargo test --workspace` for the
truth. The invariant that matters: **0 failed, 0 ignored** (GPU/window-bound doc
examples are `no_run`, never `ignore`).

For game programming patterns, read the `game-programming-patterns` skill
(`.claude/skills/game-programming-patterns/`): Nystrom's
[book](https://gameprogrammingpatterns.com/), one file per pattern, with where this engine uses
each pattern, deliberately avoids it, or is waiting on a ticket.

## Example Docstrings

### Crate-Level Documentation
```rust
//! Core functionality for the insiculous_2d game engine.
//! 
//! This crate provides the game loop, timing, and world state management.
```

### Struct Documentation
```rust
/// Manages game loop timing and frame delta calculations
pub struct GameLoopManager {
    last_frame_time: Instant,
    delta_time: f32,
    frame_count: u64,
    total_time: f32,
    /// Minimum duration of a frame, derived from the target FPS.
    /// `None` means uncapped (rely on vsync / present mode).
    min_frame_time: Option<Duration>,
}
```

### Method Documentation
```rust
/// Cap the frame rate at `fps`. Pass 0 to uncap (vsync still applies).
pub fn set_target_fps(&mut self, fps: u32) {
    self.min_frame_time =
        (fps > 0).then(|| Duration::from_secs_f64(1.0 / fps as f64));
}
```

### Error Type Documentation
```rust
/// Errors that can occur in the engine core
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("Failed to initialize engine: {0}")]
    InitializationError(String),

    #[error("Game loop error: {0}")]
    GameLoopError(String),
}
```

## Prompt Recipes

### Adding a New System

```
I want to add a new particle system to the engine. It should:
1. Be a component that can be attached to entities
2. Support configurable emission rate, particle lifetime, and velocity
3. Integrate with the renderer to draw particles efficiently
4. Follow the existing patterns in the codebase

Please help me design and implement this system.
```

### Refactoring Existing Code

```
I need to refactor the input system to support input mapping configurations. Users should be able to:
1. Define custom key/button mappings for actions
2. Save and load these configurations
3. Query input by action name rather than specific keys/buttons

Please help me refactor the input_handler.rs file while maintaining backward compatibility.
```

### Generating Documentation

```
Please generate comprehensive documentation for the ECS world implementation. Include:
1. Overview of the world's responsibility
2. Explanation of how entities, components, and systems interact
3. Code examples showing common usage patterns
4. Performance considerations and best practices
```

### Writing Tests

A failing test must mean a **player- or author-visible contract** broke, not
that a field assignment still assigns. Name tests after the behavior
(`test_entity_despawns_when_lifetime_crosses_zero`), not the method
(`test_new`). Models: `crates/ecs/src/lifetime.rs`, `crates/ecs/src/sprite_system.rs`.
A test cited in a crate guide's "Pitfalls and their guard tests" table keeps that row
current when it is renamed; `cargo test` output is the truth, the row is the pointer.

A test **stays** if a game author or player would notice the failure:

- Lifecycle / state machines (play→pause→stop, just-pressed clearing, lifetime despawn)
- Cross-component wiring (`SpriteAnimationSystem` writes `Sprite.tex_region`)
- Persistence (legacy JSON/RON still loads; texture-filter aliases)
- Non-obvious math (capsule half-height, UV cells, camera bounds, attenuation)
- Typed error paths (`AudioError::IoError` vs `DecodeError`)
- GPU layout sizes the shader assumes
- Derive-macro output (`type_name` / `field_names`)

Do **not** add tests that only:

- Echo a constructor/builder field (`with_x(v); assert_eq!(x, v)`)
- Assert `Default` / `label()` / `type_name()` with no downstream contract
- Construct and return (no assert, or “doesn’t panic” with no state check)
- Reimplement production `if` logic inside the test
- Duplicate another crate’s tests of the same type
- Check `is_nan` / `is_finite` instead of the named behavior

**Driving a game's update loop.** Match flow — start, score, death, round
change, game over — is tested through `engine_core::test_support::GameHarness`,
not a hand-built context. Its one rule: it is the real `GameRunner` stepping the
real frame (`GameRunner::step_frame`, the same function the window loop calls),
with an asset manager that decodes and validates art but uploads nothing, so a
game's `init` loads its real sheets. `harness.step(delta_time, &events)` runs one
whole frame — `init` on the first, `update`, the engine's tail — with keyboard
and mouse events (`test_support::InputEvent`, re-exported there because a game
crate depends on `engine_core` alone) arriving before it, a key also reaching `on_key_pressed` /
`on_key_released` as the window loop delivers it (gamepad input is not
drivable: the backend is the disabled one);
`harness.context(|game, ctx| …)` lends the game and a context for a call into
the game's own entry points and runs no frame around it. A game crate reaches
it through a dev-dependency on the same path, which the template already
carries:

```toml
[dev-dependencies]
engine_core = { path = "../../insiculous_2d/crates/engine_core", features = ["test-support"] }
```

A game's Settings menu is driven the same way: `harness.tap(key)`,
`harness.tap_remote(player, REMOTE_ACTION_1)` for a Party Room guest,
`harness.rebind_in_settings("Jump", key)` with the menu just opened, and
`with_settings_saved_in(config, &directory)`, whose second harness on the same
directory is the game restarted.

Cargo turns the feature on for the test build only; `cargo build`, the wasm
build and `--features editor` never see it. The model is
`crates/engine_core/tests/headless_game.rs`.

### Implementing a New Feature

```
I want to implement a scene graph system that:
1. Allows entities to have parent-child relationships
2. Propagates transformations down the hierarchy
3. Supports efficient querying of entities by their position in the graph
4. Integrates with the existing ECS architecture

Please help me design and implement this feature.
```
