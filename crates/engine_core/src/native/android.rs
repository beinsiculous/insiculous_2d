//! Starting a game inside an Android activity.
//!
//! A game's library exports `android_main` and calls [`run`] from it:
//!
//! ```ignore
//! #[cfg(target_os = "android")]
//! #[no_mangle]
//! fn android_main(app: engine_core::native::android::AndroidApp) {
//!     engine_core::native::android::run(app, |places| (MyGame::default(), native_config(places)));
//! }
//! ```

use std::ffi::CString;
use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::OnceLock;

use winit::event_loop::EventLoopBuilder;
use winit::platform::android::EventLoopBuilderExtAndroid;

pub use winit::platform::android::activity::AndroidApp;

use super::{asset_bundle, GamePlaces};
use crate::{EngineError, Game, GameConfig};

/// The activity the system started, which reaches the library through `android_main` alone.
static ACTIVITY: OnceLock<AndroidApp> = OnceLock::new();

/// The package's list of its assets, which `scripts/build_android.sh` writes.
const ASSET_LIST: &str = "assets.list";

/// Run the game `make` builds until it exits, and end the process: the system may start the
/// activity again in the same one, and an event loop is made once in a process.
pub fn run<G: Game>(app: AndroidApp, make: impl FnOnce(&GamePlaces) -> (G, GameConfig)) {
    android_logger::init_once(
        android_logger::Config::default().with_tag("insiculous").with_max_level(log::LevelFilter::Info),
    );
    let result = places(&app).map_err(|error| EngineError::InitializationError(error.to_string())).and_then(|places| {
        ACTIVITY.set(app).map_err(|_| EngineError::InitializationError("a second activity".to_string()))?;
        let (game, config) = make(&places);
        crate::run_game(game, config)
    });
    if let Err(error) = result {
        log::error!("The game stopped: {error}");
        std::process::exit(1);
    }
    std::process::exit(0);
}

/// The application's own directory, private to it and kept through updates.
pub(crate) fn data_directory() -> Option<PathBuf> {
    ACTIVITY.get()?.internal_data_path()
}

/// Give the event loop its activity, without which it cannot be built.
pub(crate) fn attach<T: 'static>(event_loop: &mut EventLoopBuilder<T>) -> Result<(), EngineError> {
    let activity = ACTIVITY
        .get()
        .ok_or_else(|| EngineError::InitializationError("start the game with native::android::run".to_string()))?;
    event_loop.with_android_app(activity.clone());
    Ok(())
}

fn places(app: &AndroidApp) -> io::Result<GamePlaces> {
    let data = app.internal_data_path().ok_or_else(|| io::Error::other("the application has no directory"))?;
    let read = |path: &str| -> io::Result<Vec<u8>> {
        let name = CString::new(path)?;
        let mut asset = app.asset_manager().open(&name).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, path))?;
        let mut bytes = Vec::new();
        asset.read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    let list = String::from_utf8(read(ASSET_LIST)?).map_err(io::Error::other)?;
    let assets = asset_bundle::unpack(&list, &data.join("assets"), read)?;
    Ok(GamePlaces { assets, saves: data.join("saves") })
}
