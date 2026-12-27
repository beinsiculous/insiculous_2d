//! Project persistence abstraction for the Web Playground.
//!
//! Provides the [`ProjectStore`] trait and data types implemented by
//! [`DirectoryStore`] (natively, with project-level locking for CAS tests),
//! [`MemoryStore`] (fallback when browser storage fails to open), and
//! [`IndexedDbStore`] (on wasm).

use std::future::Future;
use std::pin::Pin;
use serde::{Deserialize, Serialize};

use crate::projects::ProjectManifest;

/// Pinned boxed future alias to avoid async-trait macros.
pub type Fut<T> = Pin<Box<dyn Future<Output = T>>>;

/// A stored file within a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredFile {
    /// Project identifier slug.
    pub project: String,
    /// Path relative to the project root, e.g. `assets/scenes/behavior_demo.scene.ron`.
    pub path: String,
    /// Raw file contents.
    pub bytes: Vec<u8>,
    /// Monotonically increasing revision number, starting at 1.
    pub revision: u64,
    /// Bundle version string under which this file was written.
    pub bundle_version: String,
    /// A removed file is kept as a tombstone — empty bytes, one revision up — so a put
    /// that recreates it still names a revision, and a stale tab's removal stays stale.
    #[serde(default)]
    pub deleted: bool,
}

/// Errors returned by persistence operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    /// Storage backend is unavailable (e.g. storage quota exceeded or disabled).
    Unavailable,
    /// Compare-and-swap conflict: stored revision does not match the tab's base revision.
    StaleRevision { stored: u64, base: u64 },
    /// The project was imported over, removed or created anew after the page read it.
    StaleGeneration { stored: u64, held: u64 },
    /// The manifest changed after the caller read it; retry against the current record.
    StaleManifest,
    /// Storage backend reported a failure.
    Backend(String),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable => write!(f, "storage backend unavailable"),
            Self::StaleRevision { stored, base } => {
                write!(f, "stale revision: stored {stored} != base {base}")
            }
            Self::StaleGeneration { stored, held } => {
                write!(f, "stale project: generation {stored} is stored, this page holds {held}")
            }
            Self::StaleManifest => write!(f, "the project manifest changed; retry with the current record"),
            Self::Backend(err) => write!(f, "storage backend error: {err}"),
        }
    }
}

impl std::error::Error for StoreError {}

/// Contract for playground project storage.
pub trait ProjectStore {
    /// Load all stored files belonging to the given project slug, tombstones included,
    /// so the chains learn every revision the store holds. A record of the project whose
    /// value will not read or decode is an `Err`, never a file left out: a boot that took
    /// the rest would open a project missing that file and save over it.
    fn load_project(&self, slug: &str) -> Fut<Result<Vec<StoredFile>, StoreError>>;

    /// Compare-and-swap write of a single file.
    ///
    /// Refuses with [`StoreError::StaleGeneration`] unless `manifest` carries the stored
    /// project's generation (0 when the slug has no record, the removed project's when it
    /// was removed), whatever the path: a file the page creates anew has no revision to
    /// conflict with. Then refuses with [`StoreError::StaleRevision`] unless the stored revision
    /// equals `base_revision` (or 0 if absent). On success, increments and
    /// returns the new revision. Upserts `manifest` if none is stored yet.
    /// A stored record at the path that will not decode is refused with an `Err`:
    /// its revision is unknown, so it is never read as absent and written over.
    fn put(
        &self,
        file: StoredFile,
        base_revision: u64,
        manifest: &ProjectManifest,
    ) -> Fut<Result<u64, StoreError>>;

    /// Compare-and-swap removal of a single file, written as a tombstone.
    ///
    /// Refuses as `put` does: with [`StoreError::StaleGeneration`], then with
    /// [`StoreError::StaleRevision`] unless the stored revision equals
    /// `base_revision` (zero for an absent record). Writes empty bytes marked deleted
    /// at the returned revision `base_revision + 1`, even for a bundled-only file.
    /// Upserts `manifest` in the same transaction, exactly as `put` does.
    fn remove_file(
        &self,
        slug: &str,
        path: &str,
        base_revision: u64,
        manifest: &ProjectManifest,
    ) -> Fut<Result<u64, StoreError>>;

    /// Atomically replace all files and manifest for a project, one generation on.
    ///
    /// Each file is stamped one revision above the highest any record of the project
    /// held, tombstones included, whatever revision it carries: an import always
    /// stamps 1, and a page of a release that carries no generation must meet
    /// [`StoreError::StaleRevision`] on its next save, not write over the import. A
    /// record of the project that will not decode refuses the replacement.
    fn replace_project(
        &self,
        slug: &str,
        files: Vec<StoredFile>,
        manifest: ProjectManifest,
    ) -> Fut<Result<(), StoreError>>;

    /// Atomically remove all files and manifest for a project, leaving a removal record
    /// one generation on.
    fn remove_project(&self, slug: &str) -> Fut<Result<(), StoreError>>;

    /// Remove the files of `slug` if it has no manifest record, a removal's included, at the
    /// moment of the removal, and answer whether it had none. A page's first save writes its
    /// file and manifest together, so files read before it and a manifest read after it look
    /// like an interrupted import and are not one.
    fn remove_interrupted_import(&self, slug: &str) -> Fut<Result<bool, StoreError>>;

    /// Read one project's manifest and every file or tombstone record in one consistent
    /// transaction or locked read, sorted by path. A manifest or record that will not
    /// read or decode is an `Err`, never a partial project.
    fn source_snapshot(&self, slug: &str) -> Fut<Result<SourceSnapshot, StoreError>>;

    /// Create a project only if neither its manifest nor any file/tombstone record exists,
    /// writing the complete snapshot in one transaction or locked operation.
    ///
    /// The manifest is the commit marker, one generation past the slug's removal record if
    /// it has one, and every file is stamped revision 1. A loser
    /// meeting another writer's project answers [`CreateOutcome::AlreadyExists`] without
    /// changing anything; it must not call [`ProjectStore::replace_project`] over it.
    fn create_project_if_absent(
        &self,
        files: Vec<StoredFile>,
        manifest: ProjectManifest,
    ) -> Fut<Result<CreateOutcome, StoreError>>;

    /// Compare-and-swap a project's manifest record alone, touching no file record. The current
    /// decoded manifest must equal `expected`; otherwise return [`StoreError::StaleManifest`] and
    /// leave it unchanged. An absent manifest is stale too, so a recovery cannot resurrect a reset.
    fn update_manifest(
        &self,
        expected: ProjectManifest,
        manifest: ProjectManifest,
    ) -> Fut<Result<(), StoreError>>;

    /// Return manifests for all stored projects, and the keys of the records that would
    /// not decode. A failed read is an `Err`, never an empty list: the boot takes an
    /// absent manifest for an interrupted import and removes that project's files.
    fn manifests(&self) -> Fut<Result<ManifestList, StoreError>>;

    /// Remove the stored files of every project whose slug is not in `known` — the
    /// bundled slugs and the decoded manifests' — is not under one of
    /// `protected_prefixes`, and has no manifest record at the moment of the sweep,
    /// decodable or not. Every failure is an `Err` that removes nothing.
    fn sweep_orphans(
        &self,
        known: &[String],
        protected_prefixes: &[String],
    ) -> Fut<Result<(), StoreError>>;
}

/// One consistent read of a project: its manifest (when one is stored) and every file or
/// tombstone record, sorted by path. A record that will not read or decode is an error,
/// never a partial project: a migration that took the rest would copy a broken source.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceSnapshot {
    pub manifest: Option<ProjectManifest>,
    pub files: Vec<StoredFile>,
}

impl SourceSnapshot {
    /// Whether the snapshot holds saved source data: a manifest and at least one file or
    /// tombstone record. A manifest alone is an empty project, not a saved one.
    pub fn has_saved_source(&self) -> bool {
        self.manifest.is_some() && !self.files.is_empty()
    }
}

/// What [`ProjectStore::create_project_if_absent`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreateOutcome {
    /// The destination held nothing, and the full snapshot was written.
    Created,
    /// A manifest or a file/tombstone record already existed; nothing was changed.
    AlreadyExists,
}

/// What [`ProjectStore::manifests`] read: the manifests that decoded and the keys of
/// the records that did not.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ManifestList {
    /// The decoded manifests, sorted by slug.
    pub manifests: Vec<ProjectManifest>,
    /// The records of removed projects, sorted by slug.
    pub removed: Vec<ProjectManifest>,
    /// The keys of manifest records that are stored but would not decode.
    pub undecodable: Vec<String>,
}

/// Whether an orphan sweep must leave `slug` alone: a known slug exactly, or a possible
/// migration recovery slug under a protected prefix.
pub(crate) fn sweep_protects(slug: &str, known: &[String], protected_prefixes: &[String]) -> bool {
    known.iter().any(|known_slug| known_slug == slug)
        || protected_prefixes
            .iter()
            .any(|prefix| slug.starts_with(prefix.as_str()))
}

/// The revision a replaced project's files are stamped with: one above the highest
/// revision any of its records held, tombstones included (1 when it held none).
pub(crate) fn replacement_revision(existing_revisions: impl IntoIterator<Item = u64>) -> u64 {
    existing_revisions.into_iter().max().unwrap_or(0) + 1
}

/// Select stored records for boot, including tombstones. Manifest-less records belong
/// to an interrupted import and must be removed instead of shadowing the bundle.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn stored_files_for_boot(
    stored_files: Vec<StoredFile>,
    has_stored_manifest: bool,
) -> Option<Vec<StoredFile>> {
    if !stored_files.is_empty() && !has_stored_manifest {
        None
    } else {
        Some(stored_files)
    }
}

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) mod boot;
pub mod directory;
pub(crate) mod generation;
pub mod memory;

#[cfg(target_arch = "wasm32")]
pub mod idb_transaction;
#[cfg(target_arch = "wasm32")]
pub mod indexed_db;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod boot_tests;
#[cfg(test)]
mod generation_tests;
