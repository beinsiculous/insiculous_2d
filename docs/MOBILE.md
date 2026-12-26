# Mobile: a game on a phone

How a game gets its touch controls, and how it becomes an Android or an iPhone app.
Bratdog (`../games/snake`) is the pilot; the other games have the touch controls and not
yet the native parts.

| Target | State |
|---|---|
| A phone's browser | Works; `insiculous_web/scripts/touch-check.mjs` plays every game by touch |
| Android | Bratdog's debug APK boots and plays in the Android 14 emulator. **Not tried on a real phone.** |
| iPhone | **Unproven.** The Rust compiles for the simulator (`cargo check`); the app has never been built or started. `.github/workflows/ios-simulator.yml` does both, once it runs. |

## Touch controls

A game declares its layout and names its buttons in its config, and that is all:

```rust
GameConfig::new("Bratdog").with_touch_controls(
    TouchControls::new(TouchLayout::DpadAction).with_button(GameAction::Action1, "Start"),
)
```

The layouts are the phone controller's own (`docs` of the site's `controller:` block), and the
buttons press the same `GameAction`s a key or a gamepad does, for player one. The engine
(`engine_core::touch`) decides when the controls are up, draws the game whole beside them,
gives them at least 24 points, and pauses a match whose player leaves the screen.

What the game still does itself: draw text that names a key through `ctx.touch.wording(keys,
touch)` or `ctx.touch.label(action)`, give `ctx.touch.menu_scale` to its `MenuPanel`s and
`title_layout`, and test itself with `GameHarness::play_a_match_by_touch`. `game-template`
has all of it.

Rules that hold everywhere: a finger on the picture is the pointer, and clicks when it
**lifts**, so a tap never also presses the row under it on the screen it opened; a finger
belongs to what it landed on; a cancelled touch, a lost focus, a hidden tab or a turned phone
lets everything go.

## What the engine does on a phone

| | Android | iPhone |
|---|---|---|
| Put away | Sounds held, preferences written, no frames, the surface dropped and made again on the same device | The same, but the surface stays |
| Come back | A match played by touch is paused | The same |
| Assets | In the APK; copied once per build to the app's own directory (`native/asset_bundle.rs`), because the engine reads directories and an APK has none | In the app, beside the executable |
| Saves | The app's own directory, `files/saves` | `Library/Application Support/saves` |
| Notch and bars | `content_rect`, asked every frame | The window's safe area |
| Back | Escape: pauses, or goes back one step | There is none |

A game reads both directories from `engine_core::native::GamePlaces`, never from `game_root!`.

## Making a game an app

1. `src/lib.rs`: a `native_config(&GamePlaces)` with every save path, and an `android_main`
   (see `games/snake/src/lib.rs`). `src/main.rs` calls `native_config(&game_places!())`; an
   iPhone runs that same binary.
2. `mobile.env` beside `Cargo.toml`:

   | | |
   |---|---|
   | `APP_ID` | The store's name for it. It can never change once a store has it. |
   | `APP_NAME` | Under the icon |
   | `APP_VERSION` | What people see |
   | `APP_BUILD` | A whole number a store wants raised with every upload |
   | `APP_ICON` | A PNG under `assets/` |

## Android

### Setup, without root

About 9 GB in `~/Android`, the emulator included. Take the current links from
<https://developer.android.com/studio#command-line-tools-only> and <https://adoptium.net> (JDK 17).

```bash
mkdir -p ~/Android/sdk/cmdline-tools
tar -xzf OpenJDK17*.tar.gz -C ~/Android && mv ~/Android/jdk-17* ~/Android/jdk
unzip commandlinetools-linux-*.zip -d ~/Android/sdk/cmdline-tools
mv ~/Android/sdk/cmdline-tools/cmdline-tools ~/Android/sdk/cmdline-tools/latest
export JAVA_HOME=~/Android/jdk ANDROID_HOME=~/Android/sdk
export PATH=$JAVA_HOME/bin:$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/platform-tools:$ANDROID_HOME/emulator:$PATH
sdkmanager "platform-tools" "build-tools;35.0.0" "platforms;android-35" "ndk;27.2.12479018" \
    "emulator" "system-images;android-34;default;x86_64"
rustup target add aarch64-linux-android x86_64-linux-android   # in the game's directory
```

### Build

```bash
scripts/build_android.sh ../games/snake                 # phones and the emulator
scripts/build_android.sh ../games/snake --abi x86_64    # the emulator alone, in half the time
```

It writes `target/android/<crate>-debug.apk`, signed with a key it makes there. That key is
this machine's and git ignores it: a phone with another machine's debug build must uninstall
it first.

### Run

```bash
avdmanager create avd -n insiculous -k "system-images;android-34;default;x86_64" -d pixel_6
emulator -avd insiculous -no-window -gpu swiftshader_indirect &    # /dev/kvm must be writable
adb wait-for-device && adb shell wm size 540x1200 && adb shell wm density 210
adb install -r ../games/snake/target/android/insiculous_snake-debug.apk
adb shell am start -n com.beinsiculous.bratdog/android.app.NativeActivity
adb logcat -s insiculous RustStdoutStderr
adb exec-out screencap -p > screen.png
adb shell input keyevent 4     # Back
```

The smaller `wm size` is for the software renderer, which takes seconds a frame at a
phone's full size; at that size Android offers to close the game. A real phone draws with its GPU.

## iPhone

Needs a Mac with Xcode, `brew install xcodegen`, and `rustup target add aarch64-apple-ios-sim`
in the game's directory.

```bash
scripts/build_ios.sh ../games/snake
xcrun simctl boot "iPhone 16"
xcrun simctl install booted ../games/snake/target/ios/derived/Build/Products/Debug-iphonesimulator/insiculous_snake.app
xcrun simctl launch --console booted com.beinsiculous.bratdog
```

There is no Swift: `mobile/ios/project.yml` describes an app whose executable is the game's
binary, which a script phase builds with cargo. For a phone of your own, open
`target/ios/Game.xcodeproj`, choose a team under Signing, and run it on the phone.

## Signing

Nothing here signs a release, and no release key exists.

- **Android:** make an upload key with `keytool` and keep it out of every repository; Google
  holds the key the store signs with (Play App Signing). Losing the upload key is recoverable,
  changing `APP_ID` is not.
- **iPhone:** an Apple Developer membership, a distribution certificate and a provisioning
  profile, all made by Xcode once a team is chosen.

## What remains before a store

- A real phone of each kind: `coordination/mobile/device-checklist.md`.
- The iOS workflow's first run, and whatever it finds.
- The other five games' `native_config`, `android_main` and `mobile.env`.
- Android: a release build (an app bundle, `debuggable` off, an upload key), and a target SDK
  the store accepts. `build_android.sh` says 34 because from 35 a window lies under the bars
  and the notch, and `content_rect` does not measure those; the insets must come from
  `WindowInsets` first.
- Android destroying the activity while its process lives (the "Don't keep activities"
  developer option) starts a second event loop, which winit refuses.
- Icons at every size, store pictures, a privacy statement, age ratings. AI art and music may
  ship only in a free app (`../deion_assets/DEION_STYLE.md` §6).
- An iPhone app has no Exit row by Apple's rules; the title screens still have one.
- Gamepads: gilrs supports neither platform.
