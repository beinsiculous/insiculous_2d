# Scripting in Insiculous 2D

Insiculous 2D provides an embedded scripting subsystem powered by [Rhai](https://rhai.rs) and native Rust descriptors. Scripts attach to entities via the `Scripts` component, providing lightweight game logic, movement controllers, collision handling, and state coordination.

## Which language to write in

**Games are written in Rust.** A game that wants a rule with inspector fields registers a native
script through `Game::register_scripts` (`training.md` § Script Pattern).

**Rhai is for the browser playground**, where there is no Rust compiler, and for data projects
opened without a game crate. Its API is **frozen** (Jesse, 2026-12-23): fix bugs in the functions
below, but add none, and do not port a Rust game to Rhai. The scripts already shipped keep working.

## Script File Structure

Rhai scripts are stored as `.rhai` files within your project assets (for example `scripts/paddle.rhai`).

A script may define parameter headers, an `early_update` hook, and an `update` hook:

```rhai
// @param speed: f32 = 250.0
// @param tag: str = "player"

fn early_update(me, view, params, cmd, dt) {
    // Runs before the physics simulation step
}

fn update(me, view, params, cmd, dt) {
    // Runs after the physics simulation step and collision drain
}
```

Both hooks are optional. A script defining only `update` will only be called in the post-physics phase.

---

## Parameter Headers (`// @param`)

Scripts declare configurable parameters in their leading comments:

```
// @param <name>: <type> = <default_value>
```

Supported types and format examples:
- `f32`: `// @param speed: f32 = 150.0`
- `i32`: `// @param max_health: i32 = 3`
- `bool`: `// @param inverted: bool = false`
- `str`: `// @param title: str = "Hero"`
- `vec2`: `// @param offset: vec2 = (0.0, 10.0)`
- `entity`: `// @param target: entity = "ball"`
- `color`: `// @param tint: color = [1.0, 0.0, 0.0, 1.0]`

The editor inspector reads these declarations to expose typed fields with reset buttons. In code, parameters are accessible via `params.<name>` with fallback to their header defaults.

---

## Hook Signatures

Every script hook receives five arguments:

```rhai
fn update(me, view, params, cmd, dt)
```

### 1. `me` — Self View
Read-only snapshot of the entity executing the script:
- `me.name`: Entity's string name (empty string if unnamed)
- `me.transform`: Current `Transform2D`
- `me.position`: Shortcut for `me.transform.position` (`Vec2`)
- `me.rotation`: Shortcut for `me.transform.rotation` (`f32` in radians)
- `me.velocity`: Current linear velocity (`Vec2`)

### 2. `view` — World Query View
Read-only query methods across world state, input, and collisions:
- **Timing & Frame**:
  - `view.delta_time`: Frame delta time in seconds (the same value as the `dt` argument)
  - `view.frame`: Elapsed frame counter (`int`)
- **Entities**:
  - `view.has_entity(name)`: Returns `true` if an entity with this name exists
  - `view.transform(name)`: `Transform2D` of named entity
  - `view.position(name)`: `Vec2` position of named entity
  - `view.velocity(name)`: `Vec2` velocity of named entity
- **Animation** (a name, or `me` for the entity the script is on; the view is
  a snapshot taken when the phase starts, so a completion is visible on the
  frame after it happens):
  - `view.current_clip(name)`: Name of the clip the entity is showing, `""` if it has none
  - `view.current_clip_frame(name)`: The clip-relative, zero-based frame the entity was showing,
    `()` if it has no clip. Use `view.current_clip_frame(me)` for the entity the script is on
  - `view.clip_finished(name)`: `true` once a non-looping clip has ended and stopped
  - `view.clip_state(name)`: The entity's `ClipStateMachine` state, `""` if it has none

  The frame is present exactly when `current_clip` is non-empty, so a one-shot that has finished
  and stopped still reports its retained final frame; `clip_finished` remains the completion
  query. Because the view is a snapshot taken when the phase starts and the animation advances in
  the frame tail after it, the frame is the one the **previous** frame drew — the native Tong
  convention for frame-dependent colliders. The one same-tick exception is a clip started by
  `early_update`: the `update` hook of that tick already sees frame 0 (see **Order** below).
- **Shared State (Blackboard)**:
  - `view.blackboard_bool(key, default)`: Read boolean key
  - `view.blackboard_int(key, default)`: Read integer key
  - `view.blackboard_float(key, default)`: Read float key
  - `view.blackboard_str(key, default)`: Read string key
- **Input**:
  - `view.move_x(player_index)`: Horizontal axis (-1.0 to 1.0)
  - `view.move_y(player_index)`: Vertical axis (-1.0 to 1.0)
  - `view.solo_move_x()`, `view.solo_move_y()`: Both players' axes as one person's, for a one-player
    mode. A key that a rebind swapped onto the other player is left out
  - `view.solo_is_active(action_name)`, `view.solo_just_activated(action_name)`: Whether either
    player holds or just pressed the action, for a one-player mode, by the same rule
  - `view.is_active(player_index, action_name)`: Whether button/action is held
  - `view.just_activated(player_index, action_name)`: Whether action was pressed this frame
- **Collisions** (the `update` hook only; `early_update` runs before the physics step and sees none):
  - `view.has_collision(name_a, name_b)`: A contact between the named entities **started this frame**
  - `view.has_collision(me, other_name)`: A contact between `me` and the named entity started this frame
  - `view.has_collision_started(name_a, name_b)` / `view.has_collision_started(me, other)`: The same, spelled out
  - `view.has_collision_stopped(name_a, name_b)`: A contact ended this frame
  - `view.contact(name_a, name_b)` / `view.contact(me, other_name)`: Returns a `ScriptContact` (`hit.point` in world-space pixels, `hit.normal` unit vector pointing from the first entity toward the second) when a solid contact **started this frame**, or `()` otherwise (no collision, ongoing contact, stopped event, sensor intersection, or `early_update`)

  The view carries start and stop events, never ongoing contact: a ground check polled with
  `has_collision` or `contact` is true/present for exactly one frame. Keep "standing" state on the blackboard.

### 3. `params` — Parameter Map
Map containing resolved parameter values:
- `params.<param_name>`: Reads the value specified in the inspector or falling back to the header default.

### 4. `cmd` — Command Buffer
Commands queue deferred actions executed cleanly at the end of the phase:
- **Positions & Transforms**:
  - `cmd.set_position(target, vec2)` or `cmd.set_position(target, x, y)`
  - `cmd.set_rotation(target, radians)`
- **Physics**:
  - `cmd.set_velocity(target, vec2)` or `cmd.set_velocity(target, vx, vy)`
  - `cmd.set_velocity_x(target, vx)`
  - `cmd.set_velocity_y(target, vy)`
  - `cmd.set_kinematic_target(target, vec2)` or `cmd.set_kinematic_target(target, x, y)`
  - `cmd.reset_body(target, vec2)` or `cmd.reset_body(target, x, y)`: Teleports body and zeroes velocity
- **Collider shape**:
  - `cmd.set_capsule_collider(target, capsules)`: Replace the collider's shape with capsules,
    each `[start: Vec2, end: Vec2, radius: number]` in the collider's own frame (pixels;
    `Transform2D.scale` plays no part, as for any `ColliderShape`). The endpoints are the cap
    centres. One entry builds a single capsule; several build a flattened compound. `radius`
    may be written as an integer or a float.

    The call is refused whole, before anything is queued, when it has no entries, more than
    **64** capsules, an entry that is not exactly three items, a `start`/`end` that is not a
    `Vec2`, a non-number `radius`, a non-finite value, a coordinate outside **±16,384 pixels**,
    a radius outside **0.001–4,096 pixels**, cap centres less than **0.001 pixel** apart, or a
    derived length or bound that is not finite. The runtime error names the capsule's index and
    the rule it broke.

    Only `Collider.shape` is written: `offset`, `is_sensor`, `friction`, `restitution`,
    `collision_groups` and `collision_filter` stay as authored, and a shape equal to the current
    one is skipped, so the physics system's value compare rebuilds the rapier collider only when
    the shape really changed. An entity without a `Collider` is a warned no-op. The write lands
    at the end of the phase, so the rebuilt collider is the one the next physics step uses.
- **Visuals & UI**:
  - `cmd.set_sprite_color(target, [r, g, b, a])`: four numbers, 0.0 to 1.0
  - `cmd.set_sprite_visible(target, bool)`
  - `cmd.set_label_text(target, text)`
- **Animation**:
  - `cmd.play_clip(target, clip_name)`: Start a clip from its first frame — a transition call, so calling it every frame holds the clip at its start
  - `cmd.ensure_clip(target, clip_name)`: Play the clip unless it is already the one playing, so re-asserting it every frame lets a clip run on
  - `cmd.set_clip_state(target, state)`: Move an entity's `ClipStateMachine` to another state, which plays that state's clip

  On an entity carrying a `ClipStateMachine`, `play_clip` and `ensure_clip` are
  **refused with a warning**: the machine owns that entity's clip and would
  re-assert its own state's clip on the next frame anyway, so
  `set_clip_state` is the way to change what plays. A clip name that does not
  exist is warned and ignored, and a command whose target no longer exists is
  dropped — silently for an entity id, and reported as a missing target for a
  name (see **Order** below).
- **Blackboard Writes**:
  - `cmd.set_blackboard_bool(key, bool)`
  - `cmd.set_blackboard_int(key, int)`: the value must fit an `i32`; a larger one is a runtime error
  - `cmd.set_blackboard_float(key, float)`
  - `cmd.set_blackboard_str(key, str)`
- **Lifecycle**:
  - `cmd.despawn(target)`
- **Audio** (a song's bindings — the song's sidecar names them, `docs/SONG_FORMAT.md` —
  and the scene's `SoundEmitter`s):
  - `cmd.trigger(me, binding)` or `cmd.trigger(name, binding)`: play the binding for that
    entity's own source, so its notes end when the entity does
  - `cmd.trigger(binding)`: play it for the game's source, for a sound that must outlive
    its entity (a brick's explosion)
  - `cmd.play_sound(target)`: play the target's `SoundEmitter` — its recorded sound, or
    its binding on the entity's source. A one-shot played on an entity the same hook
    despawns still sounds, where the entity was; a loop on it is refused
  - `cmd.stop_sound(target)`: stop the target's `SoundEmitter` — its recorded instance, or
    its binding's source, so the binding's next play activates anew

  A trigger or a sound is best-effort: with no song playing, a binding the song lacks,
  a file that will not load, an entity without an emitter or a full queue, it is
  dropped and counted (`ctx.sources.refused_triggers()`, `ctx.emitters.refused()`,
  `ctx.emitters.failed_loads()`), never a script error. A name that matches no entity
  is reported as a missing target, as for any command.

`target` can be `me`, an entity ID, or an entity's name string.

### 5. `dt` — Delta Time
Float delta time in seconds, equal to `view.delta_time`.

### Order — when your commands and the engine's animation meet
One frame runs: the game's `update` (which steps the script hooks), the
commands those hooks queued applying at the end of each phase, then the
engine's frame tail — `SpriteAnimationSystem`, the lifetime pass, and
`ClipStateMachineSystem`. Two consequences worth knowing:

- A **transition** you make (`cmd.set_clip_state`) is in effect before the
  clip machine checks that frame, and the clip the new state names starts on
  that same frame.
- A **completion** or an auto-transition is what the *next* frame's view
  reports: `view.clip_finished` and `view.clip_state` are snapshots taken
  before your commands apply.
- **`view.current_clip_frame` reads the previously drawn frame**, and a collider built from it is
  therefore one frame behind the sprite drawn this tick. A clip started in `early_update` is the
  exception: `update` in that same tick already reads frame 0. A delta that advances several
  frames (a long frame, `ctx.time_scale`) still appears as one advance to the next tick's view.
  `cmd.set_capsule_collider` follows the same rule — a frame-shaped collider names the frame that
  was on screen when your hook ran, which is what the native Tong game does.
- A **trigger** reaches the song in the frame tail, after the lifetime pass and
  the clip machine and before the transform hierarchy: every trigger queued that
  frame, in the order its command applied (`early_update` before `update`, and
  within a phase by entity, then by script on the entity). The same tail then ends
  the source of every entity that is gone, so a script that triggers and
  `cmd.despawn`s its entity in one hook plays the note and has it released at
  once — trigger on the game's source (`cmd.trigger(binding)`) for a sound that
  must ring on. In the frame a world is replaced wholesale (a snapshot restore, a
  scene load), every source is flushed and that frame's triggers are dropped:
  they belong to the old world.
- **`play_sound` and `stop_sound` share the triggers' queue**, so
  `cmd.stop_sound(me); cmd.trigger(me, "hit")` keeps its order: a binding emitter's
  play or stop is served there, with the triggers. A recorded emitter's is handed on,
  in order, to the emitter pass, which runs after the transform hierarchy (a child
  emitter is heard from where its parent put it this frame) and only while the time
  scale is live — a paused game starts no spawn sound; its requests are served and its loops play
  on. The pass forgets an emitter whose sound ended, whose entity is gone or no longer
  carries the component: a one-shot outlives its entity, a loop does not. A world
  replaced wholesale stops every emitter with the sources' flush.

---

## Built-In Behaviors

The engine provides built-in behaviors registered in the script catalog:
- `engine::rotate`: Rotates the entity continuously.
  - Parameters: `degrees_per_second: f32 = 90.0`

---

## Worked examples: Pong Classic (frozen) and Tong (editable)

The playground ships two Pong-family projects. **Pong Classic** is the bundled `pong` project,
kept as compatibility coverage: its saved form is migrated by the browser into the stored-only
Classic, and its scene and scripts are not the ones to edit. **Tong** is the fresh, editable
normal-core match and the one to read for current practice.

### Pong Classic — the frozen compatibility baseline

The Pong sample (`crates/playground/assets/projects/pong/`) implements gameplay entirely with data and four Rhai scripts:

1. **`paddle.rhai`** (`early_update`):
   - Parameters: `player: i32 = 0`, `x: f32 = -370.0`, `speed: f32 = 450.0`, `ai: bool = false`, `ai_speed: f32 = 255.0`, `dead_zone: f32 = 2.0`, `target: entity = "Ball"`.
   - Player control: reads vertical input via `view.move_y(params.player)` and scales by `params.speed * dt` (W/S for player 0, Up/Down arrows for player 1).
   - AI control: tracks `params.target` (`view.position(params.target).y`) at `params.ai_speed` outside `params.dead_zone`.
   - Motion: clamps vertical position to `[-230.0, 230.0]` and positions the paddle via `cmd.set_kinematic_target(me, vec2(params.x, new_y))`.
2. **`ball.rhai`** (`early_update` and `update`):
   - Parameters: `speed: f32 = 250.0`, `max_vertical: f32 = 500.0`.
   - Serve (`early_update`): launches ball on Action1 (`view.just_activated(0, "action1")` or `1`, Space/Enter) while `serving` is `true` and `game_over` is `false`. Launch direction heads toward the last scorer (`last_scorer` on the blackboard, the Rust game's rule; absent or after a restart it is `"right"`, so the first serve goes right) with pseudo-random vertical spread derived from `view.frame`. Sets velocity via `cmd.set_velocity(me, dir * params.speed)` and clears `serving` (`cmd.set_blackboard_bool("serving", false)`).
   - Speed maintenance (`update`): while not serving, pins horizontal speed to `sign * speed` and clamps vertical speed to `params.max_vertical`.
3. **`goal.rhai`** (`update`):
   - Parameters: `side: str = "left"`.
   - On `view.has_collision_started(me, "Ball")`, increments the opposite player's score on the blackboard (`right_score` for left goal, `left_score` for right goal), updates `last_scorer`, teleports the ball back to center via `cmd.reset_body("Ball", vec2(0.0, 0.0))`, and sets `cmd.set_blackboard_bool("serving", true)`.
4. **`scoreboard.rhai`** (`update`):
   - Formats and displays current score on a `UiLabel` entity: `${left} : ${right}`.
   - When either score reaches 7, declares the winner (`LEFT WINS — Action1 to restart` or `RIGHT WINS — Action1 to restart`) and sets `game_over` on the blackboard.
   - On Action1 press during `game_over`, resets scores to 0, clears `game_over`, sets `serving`, resets `last_scorer` to `"right"`, and updates the label to `0 : 0`.

**State Coordination & Timing**:
Shared match state is coordinated via blackboard keys: `left_score` (`i32`), `right_score` (`i32`), `last_scorer` (`str`), `serving` (`bool`), and `game_over` (`bool`). Commands applied in one phase are committed to the world and blackboard before the next phase executes.

### Tong — the editable normal-core match

`crates/playground/assets/projects/tong/` is the normal single-player, medium-CPU core match:
the measured 800x600 court, animated jaws and the meatball, and four focused scripts
(`tong.rhai`, `ball.rhai`, `goal.rhai`, `scoreboard.rhai`). The scene declares the sheets and
`ClipStateMachine` tables; the scripts move the tongs, work the jaws, serve and score.

`tong.rhai` is one parameterized script for both sides (`side`, `player`, `ai`, `merge_seats`,
`x`). Its `early_update` does three things in order, all before the physics step:

1. **Movement** — `merge_seats` (default `true`) is the lone single-player human: both seats'
   axes are summed and the merged y is clamped to `-1..1`. With `merge_seats: false` the tong
   reads only its authored `player`. Either way it moves at 450 px/s; the medium CPU chases the
   ball at 255 px/s with a 2 px dead zone. The write is a `cmd.set_kinematic_target` clamped to
   the native 241 px centre limit.
2. **Jaw and facing** — toward the court asks closed and away asks open, with a 0.5 dead zone
   on both axes; the CPU reads the ball's flight instead. Both move only from a resting
   `open_*`/`closed_*` state through `cmd.set_clip_state`, so a `closing_*`, `opening_*` or
   `scored_on_*` one-shot always plays out.
3. **Collider dressing** — after those decisions, the script reads the frame already drawn
   with `view.current_clip(me)` and `view.current_clip_frame(me)` and writes that pose with
   `cmd.set_capsule_collider(me, capsules)`:

   ```rhai
   let frames = pose_frames(base_clip(view.current_clip(me)));
   let frame = view.current_clip_frame(me);
   if frame == () || frame < 0 || frame >= frames.len { return; }
   cmd.set_capsule_collider(me, pose_capsules(frames[frame], facing));
   ```

   The frame is clip-relative, so `scored_on_up` frame 0 is the first pose of that one-shot,
   never a raw sheet cell. The five poses are the open mouth's four widths (`Open`, `Wide`,
   `Narrow`, `Twitch`) and the closed jaw's one flat capsule; each open pose is two arm
   capsules from the hinge plus the two pads on their tips. Because the view is the
   previously drawn frame, the collider is one frame behind the sprite — the native Tong
   convention — and the collider written in `early_update` is the one the tick's physics step
   uses. An unknown clip or frame leaves the prior shape alone, and a shape equal to the
   current one is skipped by the command.

`ball.rhai` serves in `early_update` (Action1 from either seat, toward the last scorer's
opponent, 250 px horizontal speed and the frame-derived spread) and refuses a serve once either
score has reached the scoreboard's `winning_score` blackboard key (seven unless the scoreboard
parameter says otherwise), closing the one-frame gap before the scoreboard declares the win. It
maintains the speed in `update` (horizontal pinned to ±250, vertical clamped to ±500, written only on a >1 px/s
change). `goal.rhai` awards the point, resets the same `Ball` to the centre on `idle`, releases
both jaws and plays the conceding tong's `scored_on_*` and its grill's `score`.
`scoreboard.rhai` owns the editable `winning_score` parameter (`i32 = 7`): its `update` clamps it
to at least one (`max(winning_score, 1)`), publishes that one effective value to the blackboard and
compares both scores against it, so the label, the winner declaration and the serve refusal all
follow one edit and a nonpositive edit cannot win at 0:0. It shows the score and declares the
winner at that threshold, resetting the Ball to the centre on `idle` and restoring `serving` in the
same declaration — which also cancels a rally the Ball launched in that frame from the previous
published value after a live threshold edit. Action1 restarts the match: both tongs back to
`open_*` in their current facing, the ball idling at the centre, and the stored paddle targets
reset to the bodies.

The authored scene sets `merge_seats: true` on the left tong (the normal single-player match) and
`merge_seats: false` on the right. Making the right tong human is therefore an edit of its `ai`
only: it becomes player 1's tong. A two-human match sets `merge_seats: false` on both, and each
tong then reads its own authored player. It sets it on the Ball and the scoreboard as well, whose serve and
restart then answer every key bound to either player; merged, they leave out a key that one
player's rebind moved onto the other, which one person did not ask for.

The shared keys are the classic five (`left_score`, `right_score`, `last_scorer`, `serving`,
`game_over`) plus the scoreboard-owned `winning_score` (`i32`, its `winning_score` parameter
clamped to at least one and published every update — the one editable threshold) and a prefixed
pair per side for the jaws
(`left_jaw`/`right_jaw`, `left_facing`/`right_facing`) and the fixed-step reconciliation
(`left_target_y`/`left_body_y`, `right_target_y`/`right_body_y`). The stored target advances
while the body has not moved, and an external body move is adopted instead — a fixed step may
not consume every target a frame writes.

---

## Error Handling & Quarantining

- **Syntax & Header Errors**: Reported on file save (the playground's Save status says "syntax OK — runtime errors show during Play"), and a project import refuses an archive whose `.rhai` fails the check. Rhai is dynamic, so an unknown function or a misspelled getter is a runtime error, not a syntax error.
- **Runtime Errors**: Surfaced in the editor status bar during Play mode, once per distinct error per Play session, and on the playground page through `playground_script_errors()`. A hook that errors has that call's commands discarded.
- **Runaway Loops**: Rhai execution is bounded by an operations limit (200,000 ops). Scripts exceeding this quota are automatically quarantined for the rest of the Play session to keep the engine and editor responsive.
- **Size and Depth Limits**: A string may grow to 64 KiB, an array or object map to 10,000 entries, and the call stack to 64 levels. Past any of these the hook fails with a data-size or stack error instead of exhausting memory, and the script is quarantined the same way, because a limit it hits once it hits every frame.
- **Hook Failure Isolation**: If a script errors mid-hook, any commands queued by that failing hook are discarded without corrupting the ECS world.
- **Where an error points**: every syntax, header and runtime error names its script and line (`scripts/paddle.rhai:3: [Header] Missing ':' in @param declaration`), and in the native editor a click on it opens that line in your code editor.

## Reloading a script during Play

The native editor watches every `.rhai` the scene's `Scripts` components name. Save one in your code editor and:

- **While editing**, the console says it changed and nothing else happens: the next Play compiles whatever is on disk.
- **In Play or while Paused**, it is recompiled at once and every entity running it switches to the new source on its next frame. What the session built up is kept: the blackboard, the frame count, and any parameter value the scene set on the component. A changed `@param` default takes effect immediately wherever the scene left that parameter unset.
- **A syntax or header error** leaves the old version running and shows the error, with its line, in the console. Fixing it and saving reloads; breaking it the same way again reports it again — a reload's error is never hidden by the once-per-session rule above.
- **A script that was quarantined** (a runaway loop, a blown limit) or that failed to load gets a new try once a good version is saved.
- **The first frame on the new source** is where old state meets new code: a blackboard key the new version reads differently, say. A runtime error on that frame quarantines the script and its message ends "reloaded script failed on its first frame — Stop and Play to reset its state". The blackboard is kept on purpose; Stop and Play starts it fresh.

The editor's own saves never trigger a reload, and the browser playground does not watch files.
To open a script at an error's line, click the error in the console or on the status bar: it
opens in the code editor [`EXTERNAL_TOOLS.md`](EXTERNAL_TOOLS.md#set-up-vs-code-and-open-a-script-at-a-line) sets up.

---

## Running scripts outside the editor

The runner is engine-owned (`ctx.scripts`) but stepped by whoever owns the physics step,
because `early_update` must run before that step and `update` after it with the frame's
drained collisions. The editor's `ProjectHost` does this for every data project — the
playground included. The Game Template follows the same rule for exported scenes. A
scene without a `physics:` block runs both callbacks with no physics system and an
empty collision list. Give the scene a physics block, even with zero gravity, when
its scripts depend on contacts.

Store the initialized physics system in an `Option<PhysicsSystem>` and step it only
when the scene declares one:

```rust
// once, when a session starts
ctx.scripts.reset(ctx.world, ctx.assets.base_path());

// every frame
ctx.scripts.early_update(ctx.world, ctx.input, ctx.players, ctx.delta_time, physics.as_mut());
let collisions = if let Some(physics) = physics.as_mut() {
    physics.update(ctx.world, ctx.delta_time);
    physics.take_collision_events()
} else {
    Vec::new()
};
ctx.scripts.update(ctx.world, ctx.input, ctx.players, ctx.delta_time, &collisions, physics.as_mut());
```

A game that never steps the runner runs no scripts, silently; inside the editor the status bar
says so at Play frame 60 ("scripts attached but the game never ran the script runner").
Outside the native editor — a shipped game, the browser playground — a `.rhai` source is
compiled when the session starts and runs as compiled until the next `reset`, so a file edited
mid-session takes effect at the next session; a script that is missing or broken when the
session starts is reported once and likewise not retried until the next. The native editor
recompiles a saved script during Play (§ Reloading a script during Play).

## Architecture: "One Bundle, Many Projects"

Scripts operate on standard ECS components and shared engine blackboards. The same engine binary and wasm bundle runs any project without custom compile-time dependencies.
