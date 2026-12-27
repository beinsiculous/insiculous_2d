//! Project export and import archive handling for the playground.
//!
//! Provides target-agnostic zip archiving and extraction with strict
//! security and content validation.

use std::collections::HashSet;
use std::io::{Cursor, Read, Write};
use std::path::{Component, Path, PathBuf};

use engine_core::prelude::World;
use engine_core::scene_loader::SceneLoader;
use engine_core::sheet_file::parse_sheet_file;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::projects::{validate_slug, ProjectManifest, ProjectOrigin};
use crate::store::StoredFile;

/// Maximum allowable size for an incoming project zip archive (64 MiB).
const MAX_ARCHIVE_BYTES: usize = 64 * 1024 * 1024;

/// Maximum cumulative uncompressed byte budget across all entries (64 MiB).
const MAX_DECOMPRESSED_BYTES: u64 = 64 * 1024 * 1024;

/// Errors returned by project archive export and import validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArchiveError {
    /// The archive or its decompressed contents exceed the 64 MiB limit.
    TooLarge,
    /// Zip format or compression failure.
    Zip(String),
    /// Unsafe entry path (traversal, absolute path, or drive prefix).
    UnsafePath(String),
    /// Duplicate entry path in archive.
    DuplicateEntry(String),
    /// Entry outside allowed root (not project.ron and not under assets/).
    OutsideProject(String),
    /// The archive is missing a project.ron manifest.
    MissingManifest,
    /// The scene entry the preview was asked for is not in the archive.
    MissingScene(String),
    /// The project.ron file could not be parsed as a ProjectManifest.
    InvalidManifest(String),
    /// Project slug in manifest failed slug validation.
    InvalidSlug(String),
    /// Sprite sheet sidecar file failed validation.
    InvalidSheet { entry: String, reason: String },
    /// Scene file failed parse or dry-run instantiation.
    InvalidScene { entry: String, reason: String },
    /// A `.rhai` script failed the syntax or header check.
    InvalidScript { entry: String, reason: String },
    /// A song's final file is not what it says: a sidecar that does not parse or has no
    /// MIDI file beside it, a `.mid` or `.midi` that is not MIDI.
    InvalidSong(String),
    /// Input/output error while reading or writing archive bytes.
    Io(String),
}

impl std::fmt::Display for ArchiveError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge => write!(formatter, "archive or decompressed content exceeds 64 MiB limit"),
            Self::Zip(error) => write!(formatter, "zip error: {error}"),
            Self::UnsafePath(entry) => write!(formatter, "unsafe path in archive entry '{entry}'"),
            Self::DuplicateEntry(entry) => write!(formatter, "duplicate entry in archive: '{entry}'"),
            Self::OutsideProject(entry) => write!(
                formatter,
                "entry '{entry}' is outside project; entries must be project.ron or under assets/"
            ),
            Self::MissingManifest => write!(formatter, "archive is missing project.ron manifest"),
            Self::MissingScene(entry) => {
                write!(formatter, "archive has no scene at '{entry}'")
            }
            Self::InvalidManifest(error) => write!(formatter, "invalid project.ron manifest: {error}"),
            Self::InvalidSlug(slug) => write!(formatter, "invalid project slug in manifest: '{slug}'"),
            Self::InvalidSheet { entry, reason } => {
                write!(formatter, "invalid sheet file in '{entry}': {reason}")
            }
            Self::InvalidScene { entry, reason } => {
                write!(formatter, "invalid scene file in '{entry}': {reason}")
            }
            Self::InvalidScript { entry, reason } => {
                write!(formatter, "invalid script in '{entry}': {reason}")
            }
            Self::InvalidSong(reason) => write!(formatter, "invalid song file {reason}"),
            Self::Io(error) => write!(formatter, "io error: {error}"),
        }
    }
}

impl std::error::Error for ArchiveError {}

/// Export the open project into a zip archive.
///
/// Archives all files under `assets/`, plus the serialized `project.ron`
/// manifest and a generated `README.md`.
pub fn export_project(
    project_root: &Path,
    manifest: &ProjectManifest,
) -> Result<Vec<u8>, ArchiveError> {
    write_archive(collect_asset_entries(project_root)?, manifest)
}

/// Export the open project with the live scene in place of the one on disk, and the open
/// song's live files (`live_files`, each at its archive entry) in place of its saved ones.
///
/// Only those entries are replaced; every other file is carried over unchanged. The export
/// is a project backup, so dropping anything would lose authored work the visitor never
/// previewed.
pub fn export_snapshot(
    project_root: &Path,
    manifest: &ProjectManifest,
    scene_entry: &str,
    scene_ron: &str,
    live_files: &[(String, Vec<u8>)],
) -> Result<Vec<u8>, ArchiveError> {
    if !crate::bridge::relative_path_is_safe(scene_entry)
        || !scene_entry.starts_with("assets/scenes/")
    {
        return Err(ArchiveError::OutsideProject(scene_entry.to_string()));
    }
    if let Some((entry, _)) = live_files.iter().find(|(entry, _)| {
        !crate::bridge::relative_path_is_safe(entry) || !entry.starts_with("assets/")
    }) {
        return Err(ArchiveError::OutsideProject(entry.clone()));
    }

    let mut entries = collect_asset_entries(project_root)?;
    let live = std::iter::once((scene_entry.to_string(), scene_ron.as_bytes().to_vec()))
        .chain(live_files.iter().cloned());
    for (live_entry, live_bytes) in live {
        match entries.iter_mut().find(|(entry_path, _)| *entry_path == live_entry) {
            Some((_, bytes)) => *bytes = live_bytes,
            None => entries.push((live_entry, live_bytes)),
        }
    }
    entries.sort_by(|(first, _), (second, _)| first.cmp(second));
    write_archive(entries, manifest)
}

/// Every file under the project's `assets/`, keyed by its archive entry path.
///
/// Sorted so two exports of the same tree produce the same entry order.
fn collect_asset_entries(project_root: &Path) -> Result<Vec<(String, Vec<u8>)>, ArchiveError> {
    let files = common::vfs::list_files(project_root)
        .map_err(|error| ArchiveError::Io(error.to_string()))?;

    let mut asset_files: Vec<(String, PathBuf)> = Vec::new();
    for file_path in files {
        let relative_path = match file_path.strip_prefix(project_root) {
            Ok(relative) => relative,
            Err(_) => continue,
        };
        let relative_string = relative_path.to_string_lossy().replace('\\', "/");
        let clean_path = relative_string.trim_start_matches('/').to_string();
        if clean_path.starts_with("assets/") {
            asset_files.push((clean_path, file_path));
        }
    }
    asset_files.sort_by(|(path_first, _), (path_second, _)| path_first.cmp(path_second));

    let mut entries = Vec::with_capacity(asset_files.len());
    for (entry_path, full_path) in asset_files {
        let file_bytes = common::vfs::read(&full_path)
            .map_err(|error| ArchiveError::Io(error.to_string()))?;
        entries.push((entry_path, file_bytes));
    }
    Ok(entries)
}

/// Zip `entries` together with the manifest and the generated README.
fn write_archive(
    entries: Vec<(String, Vec<u8>)>,
    manifest: &ProjectManifest,
) -> Result<Vec<u8>, ArchiveError> {
    // Self-containment and the entry scene travel; the migration bookkeeping and the
    // generation describe this browser's records, so neither leaves in a portable archive.
    let mut portable_manifest = manifest.clone();
    portable_manifest.compatibility = None;
    portable_manifest.generation = 0;
    let ron_manifest = ron::ser::to_string_pretty(&portable_manifest, ron::ser::PrettyConfig::default())
        .map_err(|error| ArchiveError::InvalidManifest(error.to_string()))?;

    // Match the importer's byte budget: `import_project` skips `README.md` before
    // counting decompressed bytes, so only `entries` and `project.ron` count here.
    let mut total_uncompressed_bytes: u64 = 0;
    for (_, file_bytes) in &entries {
        total_uncompressed_bytes = total_uncompressed_bytes
            .checked_add(file_bytes.len() as u64)
            .ok_or(ArchiveError::TooLarge)?;
    }
    total_uncompressed_bytes = total_uncompressed_bytes
        .checked_add(ron_manifest.len() as u64)
        .ok_or(ArchiveError::TooLarge)?;
    if total_uncompressed_bytes > MAX_DECOMPRESSED_BYTES {
        return Err(ArchiveError::TooLarge);
    }

    let mut buffer = Cursor::new(Vec::new());
    let mut zip_writer = ZipWriter::new(&mut buffer);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    for (entry_path, file_bytes) in entries {
        zip_writer
            .start_file(&entry_path, options)
            .map_err(|error| ArchiveError::Zip(error.to_string()))?;
        zip_writer
            .write_all(&file_bytes)
            .map_err(|error| ArchiveError::Io(error.to_string()))?;
    }

    zip_writer
        .start_file("project.ron", options)
        .map_err(|error| ArchiveError::Zip(error.to_string()))?;
    zip_writer
        .write_all(ron_manifest.as_bytes())
        .map_err(|error| ArchiveError::Io(error.to_string()))?;

    let readme_content = format!(
        "# {}\n\nExported project archive for the Insiculous Web Playground. The scene and the song open in the editor travel as the editor showed them, unsaved edits included.\n\nSee https://github.com/beinsiculous/insiculous_2d/blob/main/docs/WEB_PLAYGROUND.md for documentation on the project structure and editor usage.\nSee https://github.com/beinsiculous/insiculous_2d/blob/main/docs/SCRIPTING.md for the scripting API.\nTake it local: https://github.com/beinsiculous/game-template is a game whose gameplay is this archive; clone it (or press Use this template), unzip this archive over the clone, and `cargo run`.\n",
        manifest.title
    );
    zip_writer
        .start_file("README.md", options)
        .map_err(|error| ArchiveError::Zip(error.to_string()))?;
    zip_writer
        .write_all(readme_content.as_bytes())
        .map_err(|error| ArchiveError::Io(error.to_string()))?;

    zip_writer
        .finish()
        .map_err(|error| ArchiveError::Zip(error.to_string()))?;

    // The importer enforces both caps (uncompressed bytes above and compressed
    // archive size here), so the producer refuses anything a re-import would reject.
    if buffer.get_ref().len() > MAX_ARCHIVE_BYTES {
        return Err(ArchiveError::TooLarge);
    }

    Ok(buffer.into_inner())
}

/// Validate and import a project zip archive into stored files and manifest.
///
/// Refuses invalid paths, oversized content, and malformed scene/sheet files
/// before touching any store.
pub fn import_project(
    bytes: &[u8],
    bundle_version: &str,
) -> Result<(ProjectManifest, Vec<StoredFile>), ArchiveError> {
    if bytes.len() > MAX_ARCHIVE_BYTES {
        return Err(ArchiveError::TooLarge);
    }

    let cursor = Cursor::new(bytes);
    let mut archive = ZipArchive::new(cursor).map_err(|error| ArchiveError::Zip(error.to_string()))?;

    let mut seen_entries = HashSet::new();
    let mut total_decompressed_bytes: u64 = 0;
    let mut project_manifest_text: Option<String> = None;
    let mut asset_entries: Vec<(String, Vec<u8>)> = Vec::new();

    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| ArchiveError::Zip(error.to_string()))?;

        // Windows archivers write backslashes; `zip -r x.zip .` writes `./` first.
        let raw_name = entry
            .name()
            .map_err(|error| ArchiveError::Zip(error.to_string()))?
            .replace('\\', "/");
        let mut normalized_slice = raw_name.as_str();
        while let Some(stripped) = normalized_slice.strip_prefix("./") {
            normalized_slice = stripped;
        }

        // `zip -r` and Finder emit directory entries.
        if entry.is_dir() || normalized_slice.ends_with('/') || normalized_slice.is_empty() {
            continue;
        }

        if !crate::bridge::relative_path_is_safe(normalized_slice) {
            return Err(ArchiveError::UnsafePath(normalized_slice.to_string()));
        }

        // Stored paths are exact string keys, so `assets/./x` and `assets//x` must become
        // `assets/x` here or the file is unreachable under the name a scene uses.
        let canonical_name = Path::new(normalized_slice)
            .components()
            .filter_map(|component| match component {
                Component::Normal(segment) => segment.to_str(),
                _ => None,
            })
            .collect::<Vec<&str>>()
            .join("/");
        let normalized_slice = canonical_name.as_str();

        if normalized_slice == "README.md" {
            continue;
        }

        if !seen_entries.insert(normalized_slice.to_string()) {
            return Err(ArchiveError::DuplicateEntry(normalized_slice.to_string()));
        }

        if normalized_slice != "project.ron" && !normalized_slice.starts_with("assets/") {
            return Err(ArchiveError::OutsideProject(normalized_slice.to_string()));
        }

        let remaining_budget = MAX_DECOMPRESSED_BYTES.saturating_sub(total_decompressed_bytes);
        let mut entry_bytes = Vec::new();
        let mut limited_reader = (&mut entry).take(remaining_budget.saturating_add(1));
        limited_reader
            .read_to_end(&mut entry_bytes)
            .map_err(|error| ArchiveError::Io(error.to_string()))?;

        if entry_bytes.len() as u64 > remaining_budget {
            return Err(ArchiveError::TooLarge);
        }
        total_decompressed_bytes += entry_bytes.len() as u64;

        if normalized_slice == "project.ron" {
            let manifest_string = std::str::from_utf8(&entry_bytes)
                .map_err(|error| ArchiveError::InvalidManifest(error.to_string()))?
                .to_string();
            project_manifest_text = Some(manifest_string);
        } else {
            asset_entries.push((normalized_slice.to_string(), entry_bytes));
        }
    }

    let raw_manifest = project_manifest_text.ok_or(ArchiveError::MissingManifest)?;
    let parsed_manifest: ProjectManifest = ron::from_str(&raw_manifest)
        .map_err(|error| ArchiveError::InvalidManifest(error.to_string()))?;

    if !validate_slug(&parsed_manifest.slug) {
        return Err(ArchiveError::InvalidSlug(parsed_manifest.slug));
    }
    if let Some(entry_scene) = parsed_manifest.entry_scene.as_deref() {
        if !crate::migration::safe_entry_scene(entry_scene) {
            return Err(ArchiveError::InvalidManifest(format!(
                "entry_scene '{entry_scene}' is not a safe project-relative scene under assets/scenes/"
            )));
        }
    }

    for (entry_name, entry_bytes) in &asset_entries {
        if entry_name.ends_with(".sheet.ron") {
            let sheet_text = std::str::from_utf8(entry_bytes).map_err(|error| {
                ArchiveError::InvalidSheet {
                    entry: entry_name.clone(),
                    reason: error.to_string(),
                }
            })?;
            parse_sheet_file(entry_name, sheet_text).map_err(|error| {
                ArchiveError::InvalidSheet {
                    entry: entry_name.clone(),
                    reason: error.to_string(),
                }
            })?;
        } else if entry_name.ends_with(".scene.ron") {
            let scene_text = std::str::from_utf8(entry_bytes).map_err(|error| {
                ArchiveError::InvalidScene {
                    entry: entry_name.clone(),
                    reason: error.to_string(),
                }
            })?;
            let scene_data = SceneLoader::parse(scene_text).map_err(|error| {
                ArchiveError::InvalidScene {
                    entry: entry_name.clone(),
                    reason: error.to_string(),
                }
            })?;
            let mut test_world = World::new();
            let mut test_assets = editor_integration::HeadlessAssets::new();
            SceneLoader::instantiate(&scene_data, &mut test_world, &mut test_assets).map_err(
                |error| ArchiveError::InvalidScene {
                    entry: entry_name.clone(),
                    reason: error.to_string(),
                },
            )?;
        } else if entry_name.ends_with(".rhai") {
            let script_text = std::str::from_utf8(entry_bytes).map_err(|error| {
                ArchiveError::InvalidScript {
                    entry: entry_name.clone(),
                    reason: error.to_string(),
                }
            })?;
            engine_core::scripting::check_source(script_text).map_err(|error| {
                ArchiveError::InvalidScript {
                    entry: entry_name.clone(),
                    reason: error.to_string(),
                }
            })?;
        }
    }

    songs::check_song_entries(&asset_entries)?;

    // An archive exported before the project layout names old `images/` keys; laying the
    // bundle-named file under each selected old key keeps it runnable as it was. The copies
    // count against the same decompressed budget the entries did.
    let (asset_entries, alias_bytes) = materialize_legacy_aliases(&parsed_manifest.slug, asset_entries);
    total_decompressed_bytes = total_decompressed_bytes
        .checked_add(alias_bytes)
        .ok_or(ArchiveError::TooLarge)?;
    if total_decompressed_bytes > MAX_DECOMPRESSED_BYTES {
        return Err(ArchiveError::TooLarge);
    }

    let stored_files = asset_entries
        .into_iter()
        .map(|(path, file_data)| StoredFile {
            project: parsed_manifest.slug.clone(),
            path,
            bytes: file_data,
            revision: 1,
            bundle_version: bundle_version.to_string(),
            deleted: false,
        })
        .collect();

    let mut final_manifest = ProjectManifest::new(
        parsed_manifest.slug,
        parsed_manifest.title,
        bundle_version,
        "",
        ProjectOrigin::Imported,
    );
    // An archive is a whole project: it carries what is portable and nothing local.
    final_manifest.self_contained = true;
    final_manifest.entry_scene = parsed_manifest.entry_scene;
    final_manifest.compatibility = None;

    Ok((final_manifest, stored_files))
}

/// Add the legacy image aliases a pre-layout archive still needs for its scenes and
/// scripts, selected exactly as boot selects them: a live archived `.ron`/`.rhai` (its
/// extension in any case) names the old key. A file the archive already carries at the old
/// key is left as it is. Returns the entries and the bytes the copies added.
fn materialize_legacy_aliases(
    slug: &str,
    mut entries: Vec<(String, Vec<u8>)>,
) -> (Vec<(String, Vec<u8>)>, u64) {
    let archive_files: Vec<StoredFile> = entries
        .iter()
        .map(|(path, bytes)| StoredFile {
            project: slug.to_string(),
            path: path.clone(),
            bytes: bytes.clone(),
            revision: 1,
            bundle_version: String::new(),
            deleted: false,
        })
        .collect();
    let selected = crate::legacy_paths::selected_aliases(slug, &archive_files);

    let mut present: HashSet<String> = entries.iter().map(|(path, _)| path.clone()).collect();
    let mut added_bytes = 0u64;
    for (old_key, bundle_file) in selected {
        if present.contains(old_key) {
            continue;
        }
        let Some((_, bytes)) = entries.iter().find(|(path, _)| path == bundle_file) else {
            continue;
        };
        added_bytes += bytes.len() as u64;
        entries.push((old_key.to_string(), bytes.clone()));
        present.insert(old_key.to_string());
    }
    entries.sort_by(|(first, _), (second, _)| first.cmp(second));
    (entries, added_bytes)
}

mod songs;
#[cfg(test)]
mod entry_tests;
#[cfg(test)]
mod song_tests;
#[cfg(test)]
mod tests;
