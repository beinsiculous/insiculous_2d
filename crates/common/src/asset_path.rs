//! File extensions shared by asset discovery and loading.

use std::path::Path;

/// Whether a path names an Aseprite master, in any extension case.
pub fn is_aseprite_path(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        extension.eq_ignore_ascii_case("aseprite") || extension.eq_ignore_ascii_case("ase")
    })
}
