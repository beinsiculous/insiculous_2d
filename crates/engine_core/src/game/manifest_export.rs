//! Launching a game to write what the site reads about it, in place of opening it.

use std::path::PathBuf;

use super::{Game, GameRunner};
use crate::{manifest_flag::path_after, EngineError};

/// The files asked for on the command line, at least one.
pub(super) struct Request {
    achievements: Option<PathBuf>,
    wardrobe: Option<PathBuf>,
}

impl Request {
    /// `None` when the game should open.
    pub(super) fn from_command_line() -> Result<Option<Self>, EngineError> {
        let path = |flag| path_after(flag, std::env::args_os().skip(1)).map_err(failed);
        let request = Self {
            achievements: path("--achievements-manifest")?,
            wardrobe: path("--wardrobe-manifest")?,
        };
        #[cfg(not(feature = "player-menu"))]
        if request.wardrobe.is_some() {
            return Err(failed("--wardrobe-manifest needs a game built with the player-menu feature"));
        }
        let is_asked_for = request.achievements.is_some() || request.wardrobe.is_some();
        Ok(is_asked_for.then_some(request))
    }

    /// Write each file. Needs no window and no GPU.
    pub(super) fn write<G: Game>(&self, runner: &GameRunner<G>) -> Result<(), EngineError> {
        if let Some(path) = &self.achievements {
            runner.achievements.write_manifest(path).map_err(failed)?;
            log::info!("Exported {} achievements to {}", runner.achievements.total(), path.display());
        }
        #[cfg(feature = "player-menu")]
        if let Some(path) = &self.wardrobe {
            let listing = runner.game.list_wardrobe();
            listing
                .write(path, std::path::Path::new(runner.config.asset_base()), &runner.localization.strings)
                .map_err(failed)?;
            log::info!("Exported {} looks to {}", listing.looks.len(), path.display());
        }
        Ok(())
    }
}

fn failed(error: impl std::fmt::Display) -> EngineError {
    EngineError::InitializationError(error.to_string())
}
