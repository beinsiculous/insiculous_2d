//! What a boot lays into the VFS, and which scene the opened project starts on.

use std::path::{Path, PathBuf};

use crate::store::StoredFile;

/// Whether a project's saved snapshot is the whole project (its bundled root is cleared
/// first) rather than an overlay on a bundled project.
///
/// A stored-only slug is always whole, whatever a v8 writer dropped; an imported archive is
/// whole even when it kept a bundled slug; only an ordinary bundled project's saved edits
/// are an overlay.
pub fn lays_whole_project(is_bundled: bool, self_contained: bool) -> bool {
    !is_bundled || self_contained
}

/// What a boot lays into the VFS for the project it opens.
pub struct ProjectLaydown<'a> {
    /// The project's base-joined root.
    pub root: &'a str,
    /// Remove the bundled root before the stored records: a stored-only project is
    /// self-contained whatever its manifest says, a v8 writer's dropped fields included.
    pub stored_only: bool,
    /// The boot aliases to lay before the records.
    pub aliases: &'a [(&'a str, &'a str)],
    /// The stored records, tombstones included.
    pub records: &'a [StoredFile],
}

/// Lay the project into the in-memory filesystem: clear a stored-only root, lay the legacy
/// aliases, then lay every stored record over the bundle. A tombstone removes its path, the
/// bundled copy with it. The observers are not installed yet, so nothing here is persisted.
pub fn lay_project(
    laydown: &ProjectLaydown<'_>,
    read: impl Fn(&Path) -> std::io::Result<Vec<u8>>,
    exists: impl Fn(&Path) -> bool,
    mut remove_prefix: impl FnMut(&str),
    mut insert: impl FnMut(String, Vec<u8>),
) {
    if laydown.stored_only {
        remove_prefix(laydown.root);
    }
    crate::legacy_paths::lay_aliases(
        laydown.root,
        laydown.aliases,
        read,
        exists,
        &mut insert,
    );
    for file in laydown.records {
        let vfs_path = format!("{}/{}", laydown.root, file.path);
        if file.deleted {
            remove_prefix(&vfs_path);
        } else {
            insert(vfs_path, file.bytes.clone());
        }
    }
}

/// Whether an entry-scene value may be joined to a project root: a safe project-relative
/// path under `assets/scenes/` ending in `.scene.ron`. Absolute paths, backslashes, `..`
/// components, drive prefixes and other roots are never trusted input.
pub fn safe_entry_scene(entry_scene: &str) -> bool {
    entry_scene.starts_with("assets/scenes/")
        && entry_scene.ends_with(".scene.ron")
        && !entry_scene.contains('\\')
        && crate::bridge::relative_path_is_safe(entry_scene)
}

/// Whether a path participates in `SceneLoader::first_scene_in`: direct child, any `.ron` case.
pub fn loader_scene_path(path: &str) -> bool {
    Path::new(path).parent() == Some(Path::new("assets/scenes"))
        && Path::new(path)
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("ron"))
}

/// The old loader's first scene when it is a standard manifest entry; otherwise `None` falls back.
pub fn copied_entry_scene(files: &[StoredFile]) -> Option<String> {
    files
        .iter()
        .find(|file| !file.deleted && loader_scene_path(&file.path))
        .and_then(|file| safe_entry_scene(&file.path).then(|| file.path.clone()))
}

/// The scene a project starts on: the manifest's entry scene when it is safe and live,
/// otherwise the sorted first scene the loader finds. An unsafe stored value is ignored.
pub fn choose_entry_scene(
    root: &Path,
    entry_scene: Option<&str>,
    exists: impl FnOnce(&Path) -> bool,
    first_scene: impl FnOnce() -> Option<PathBuf>,
) -> Option<PathBuf> {
    if let Some(relative) = entry_scene {
        if safe_entry_scene(relative) {
            let candidate = root.join(relative);
            if exists(&candidate) {
                return Some(candidate);
            }
        }
    }
    first_scene()
}
