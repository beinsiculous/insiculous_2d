# Phase J1 (mobile web) and the J2 foundations (native Android and iOS)

Issues: insiculous_2d#155 (engine touch), insiculous_2d#156 (six games), insiculous_web#66 (play page),
insiculous_2d#331 (J2 foundations). One author, reviewed by other vendors; committed together per repo.

## The problem the numbers show

The six games are drawn at a fixed design size (800x600; frogger 720x768). On a 390 CSS px phone in
portrait that is 0.49 CSS px per unit: a 30-unit menu row is 15 CSS px, and the canvas has no spare
room for controls. `WindowEvent::Touch` is ignored outright, so the page is a picture. A native
phone screen has the same shape problem. So the engine needs one thing on both: draw the design-size
playfield whole, at its own aspect ratio, inside a larger surface, with the controls beside it.

## Decisions

1. **Presentation (letterbox).** New `engine_core/src/touch/presentation.rs`: a pure
   `Presentation { surface, playfield (surface px), scale }`. `ctx.window_size` stays the design size and
   the game's own camera is untouched during `Game::render`. After the game and UI sprites are collected,
   the frame is submitted with a derived camera (viewport = surface, zoom x scale, shifted so the design
   centre lands on the playfield centre). Game passes are scissored to the playfield; UI clip rects are
   mapped to surface pixels. Used from the moment a touch screen is in use, and it stays in use when the controls are
   put away; every other path is unchanged.
2. **One coordinate space.** Cursor, touches, control rectangles and control drawing are all in design
   coordinates. Space outside the playfield is simply outside `[0, design]`. `set_pointer_scale` gains an
   offset (`set_pointer_mapping`).
3. **Touch in `input`.** `InputEvent::Touch { id, phase, x, y }` from `WindowEvent::Touch`, mapped like the
   cursor. `TouchState` keeps the contacts down now and this frame's events in order. It also holds one
   `RemotePlayerState` for the on-screen controls, so the vocabulary is `REMOTE_ACTION_*` and the edge
   rules are the phone controller's. `InputSettings` ORs it into player one. `Cancelled` drops a contact;
   `FocusLost` drops them all and clears the state (remote seats still survive focus loss, as now).
4. **Who owns a finger.** `engine_core/src/touch/`. A finger that starts on a control belongs to it until
   it lifts. The first other finger is the pointer: it moves the cursor on start and drag, and drags also
   scroll, or move the Settings slider they started on. It clicks **on lifting**, within a slop, as one press+release in one frame at the place it
   started. So a tap is one edge in one frame and cannot confirm the row it opened; a cancelled one is
   nothing. This runs only for a game that declares controls, so the editor's input is unchanged.
5. **A game declares only its layout**: `GameConfig::with_touch_controls(TouchControls::new(TouchLayout::X)
   .with_button(GameAction, "Label"))`. Layout names are the controller's: `dpad-action`,
   `horizontal-paddle`, `vertical-paddle`, `rotate-thrust-fire`, `move-aim-action`. A root check script
   compares each game's declaration with its `controller:` block on the site.
6. **Placement.** Pure function of surface, points-per-pixel and safe insets. Two candidates: a column each
   side, or a strip below; whichever leaves the larger playfield wins. Control rectangles and the playfield
   never intersect, asserted over a sweep of sizes. Buttons aim for 44 CSS px and are never under 24.
   Menu sits in the controls too; it is Pause in play and Back in menus, never Confirm.
7. **When shown.** Web: `(pointer: coarse)` at boot, or the first touch. Android/iOS: always. A key or
   gamepad press hides the controls and the next touch brings them back. The arrangement changes only
   while no finger is down, so a tap always lands on what the player saw. A resize mid-touch cancels.
8. **Menus at a readable size.** `ctx.touch.menu_scale` = 1 / (CSS px per design unit), at least 1: menus are
   shown at the size they were designed for. `MenuPanel::scaled`, `title_layout` (which takes the scale and
   drops the title band when the art is up), and pause/settings through the UI's own `pixels_per_point`.
   `MenuInput` (every reader) and the pause check read the on-screen controls, which are this machine's own.
   Prompts that name keys get touch wording through `ctx.touch`.
9. **One player on touch.** Two-player rows stay reachable; the touch player is player one. Best orientation
   is landscape for the 4:3 games and portrait for Chicken Coop. Both work; neither is forced.
10. **Play page.** On a coarse pointer the canvas takes the viewport's width and most of its height, with
    `touch-action: none`; the engine keeps the game's aspect ratio inside it. Everywhere else the canvas
    itself keeps the game's aspect ratio. **Jesse ruled on 2026-12-24** that "the
    canvas fits a phone at the game's aspect ratio" is met by the picture, whole and unstretched, within a
    canvas that also holds the controls; and that the two-player rows stay on the title on a phone, because
    player two may join from another device.
11. **Suspend/resume.** `suspended` queues a lost focus, holds the audio (`AudioManager::suspend`), writes the
    preferences and stops frames; on Android it also drops the surface. `resumed` makes a new surface on the
    kept instance and device. **A hidden browser tab**
    keeps its focus in winit and arrives as `Occluded`. The engine treats that as a lost focus: every
    finger and key is released and a match played by touch pauses. Where touch is in use it holds the
    sound as well. The hidden-page pump stays as it is, since a party-room host depends on it.
12. **Bundled assets.** iOS puts `assets/` beside the executable. Android copies the APK's assets once per build
    into the app's private directory and reads them from there: an APK directory cannot list its
    subdirectories, and every loader keeps working on real paths. The copy is named for the assets' own
    contents (a digest the build script writes, simpler than asking Android for the APK's identity), checked
    against the packed list, and renamed into place whole. An interrupted copy is made again.
13. **Places.** `native::GamePlaces { assets, saves }` replaces `game_root!` joins in a native game: a phone
    replaces the assets with every update and lets a game write only elsewhere. One `native_config(&places)`
    per game serves the desktop, iOS and Android. Snake is the pilot; the other five are a leftover issue.
14. **Back** arrives as Android key 4 with no winit key code; `convert_physical_key` maps that one key to Escape,
    which is already Cancel/Menu everywhere. The same conversion feeds `Game::on_key_pressed`. Back never hides the controls.
15. **Android build.** NativeActivity and a plain script (cargo, aapt2, zipalign, apksigner): no Gradle and no
    Java source. The debug key is generated locally for this alone and ignored by git. No release key.
    Target SDK 34, so the system keeps the window clear of the notch (`docs/MOBILE.md`, What remains).
    Exiting ends the process: Android may start the activity again in the same one, and winit makes one
    event loop a process.
16. **iOS.** An XcodeGen project scaffold and a macOS workflow building for the simulator. "Unproven" until run.

## Batches (built in this order)

A. `input`: touch events, state, pointer mapping. B. `engine_core`: presentation, touch layer, menus, pause,
settings, `GameHarness` touch helpers and tests. C. Six games and game-template. D. Site page, wording, and a
Playwright touch check over trial bundles, portrait and landscape. E. Native: renderer surface, audio, insets,
storage, Android script and emulator boot, iOS scaffold and workflow, `docs/MOBILE.md`. F. Gates, code review,
wiki, issues, commit and bundle scripts, device checklist.

## Tests that must exist

- Tap a title row through `GameHarness`: it opens once; the next screen's same-place row is not confirmed;
  a second tap on Cancel/Back returns.
- Two fingers: hold a direction and press an action; lifting one leaves the other. Ids are stable.
- Cancelled touch, focus loss and a resize each release everything held; a finger still down does nothing.
- Sweep of surfaces, insets and layouts: no overlap, no target under 24 CSS px, all inside the safe area.
- Derived camera: design corners land on the playfield's corners, with a moved, zoomed camera too.
- Each game: start, play, pause, resume and restart with touch events alone.
- Keyboard, gamepad and remote-player tests unchanged and passing.
- Surface dropped and restored; audio pause keeps what was playing; asset unpack; Back maps to Escape.

## Not in scope

Store releases, release signing, WebGL2 fallback, new art, Rhai, editor touch, gameplay changes.

## Risks

- Fractional nearest scaling makes art pixels uneven on phones. The page already scales the canvas so today.
- A tall surface at three device pixels per point is a lot of bloom. The web surface is capped at two.
- Real Safari and Chrome gestures cannot be proved here. The device checklist covers them.
