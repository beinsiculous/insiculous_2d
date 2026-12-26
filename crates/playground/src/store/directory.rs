//! Filesystem-backed project store implementation for native targets.
//!
//! Serves as the native test double for IndexedDB: each project uses a `.lock`
//! file to ensure compare-and-swap (CAS) operations are honest and race-free.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::projects::ProjectManifest;
use crate::store::generation::{fence_save, first_save, following, removal_record, RecordedGeneration};
use crate::store::{
    replacement_revision, sweep_protects, CreateOutcome, Fut, ManifestList, ProjectStore,
    SourceSnapshot, StoredFile, StoreError,
};

/// Filesystem-backed project store rooted at `root`.
#[derive(Clone)]
pub struct DirectoryStore {
    root: PathBuf,
}

impl DirectoryStore {
    /// Create a new directory store at `root`, creating the directory if missing.
    pub fn new(root: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&root)?;
        Ok(Self { root })
    }

    pub(crate) fn project_directory(&self, slug: &str) -> PathBuf {
        self.root.join(slug)
    }

    pub(crate) fn manifest_path(&self, slug: &str) -> PathBuf {
        self.project_directory(slug).join("manifest.json")
    }

    fn file_path(&self, slug: &str, relative_path: &str) -> PathBuf {
        // Flat file naming: replace '/' with '__' and append '.json'
        let sanitized = relative_path.replace('/', "__");
        self.project_directory(slug).join("files").join(format!("{sanitized}.json"))
    }
}

/// A project's manifest, or `None` when it has no record; a record that will not read or
/// decode is an `Err`, never an absent manifest.
fn read_manifest(manifest_path: &Path) -> Result<Option<ProjectManifest>, StoreError> {
    if !manifest_path.exists() {
        return Ok(None);
    }
    let content = fs::read_to_string(manifest_path).map_err(|error| StoreError::Backend(error.to_string()))?;
    serde_json::from_str(&content)
        .map(Some)
        .map_err(|error| StoreError::Backend(format!("{}: {error}", manifest_path.display())))
}

/// The project's generation, 0 with no record or one that carries none to read.
fn read_generation(manifest_path: &Path) -> Result<u64, StoreError> {
    if !manifest_path.exists() {
        return Ok(0);
    }
    let content = fs::read_to_string(manifest_path).map_err(|error| StoreError::Backend(error.to_string()))?;
    Ok(serde_json::from_str::<RecordedGeneration>(&content).unwrap_or_default().generation)
}

/// The record stored at `file_path`, tombstone or not, or `None` when nothing is.
fn read_stored(file_path: &Path) -> Result<Option<StoredFile>, StoreError> {
    if !file_path.exists() {
        return Ok(None);
    }
    let content = fs::read_to_string(file_path).map_err(|error| StoreError::Backend(error.to_string()))?;
    serde_json::from_str(&content)
        .map(Some)
        .map_err(|error| StoreError::Backend(error.to_string()))
}

/// Every record in `files_directory`, strictly: a record that will not read or decode
/// is an `Err`. A staging directory's leftovers (`.new`, `.old`) are not records.
fn read_records(files_directory: &Path) -> Result<Vec<StoredFile>, StoreError> {
    if !files_directory.exists() {
        return Ok(Vec::new());
    }
    let read_directory = fs::read_dir(files_directory).map_err(|error| StoreError::Backend(error.to_string()))?;
    let mut stored_files = Vec::new();
    for entry in read_directory {
        let path = entry.map_err(|error| StoreError::Backend(error.to_string()))?.path();
        let file_name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        if file_name.ends_with(".new") || file_name.ends_with(".old") {
            continue;
        }
        if path.extension().and_then(|extension| extension.to_str()) == Some("json") {
            let content = fs::read_to_string(&path).map_err(|error| StoreError::Backend(error.to_string()))?;
            let file: StoredFile = serde_json::from_str(&content)
                .map_err(|error| StoreError::Backend(format!("{}: {error}", path.display())))?;
            stored_files.push(file);
        }
    }
    stored_files.sort_by(|first, second| first.path.cmp(&second.path));
    Ok(stored_files)
}

struct ProjectLock {
    lock_file: PathBuf,
}

impl ProjectLock {
    fn acquire(directory: &Path) -> Result<Self, StoreError> {
        fs::create_dir_all(directory).map_err(|error| StoreError::Backend(error.to_string()))?;
        let lock_file = directory.join(".lock");
        for _ in 0..500 {
            match fs::OpenOptions::new().write(true).create_new(true).open(&lock_file) {
                Ok(_) => return Ok(Self { lock_file }),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                Err(error) => return Err(StoreError::Backend(error.to_string())),
            }
        }
        Err(StoreError::Backend("timed out acquiring project lock".to_string()))
    }
}

impl Drop for ProjectLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.lock_file);
    }
}

impl ProjectStore for DirectoryStore {
    fn load_project(&self, slug: &str) -> Fut<Result<Vec<StoredFile>, StoreError>> {
        let files_directory = self.project_directory(slug).join("files");
        Box::pin(async move { read_records(&files_directory) })
    }

    fn put(
        &self,
        file: StoredFile,
        base_revision: u64,
        manifest: &ProjectManifest,
    ) -> Fut<Result<u64, StoreError>> {
        let project_directory = self.project_directory(&file.project);
        let manifest_path = self.manifest_path(&file.project);
        let file_path = self.file_path(&file.project, &file.path);
        let manifest = manifest.clone();
        Box::pin(async move {
            let _lock = ProjectLock::acquire(&project_directory)?;

            let record = read_manifest(&manifest_path)?;
            fence_save(record.as_ref(), &manifest)?;
            let stored_revision = read_stored(&file_path)?.map_or(0, |existing| existing.revision);
            if stored_revision != base_revision {
                return Err(StoreError::StaleRevision {
                    stored: stored_revision,
                    base: base_revision,
                });
            }

            let new_revision = base_revision + 1;
            if let Some(upserted_manifest) = first_save(record.as_ref(), manifest) {
                let json_content = serde_json::to_string_pretty(&upserted_manifest)
                    .map_err(|error| StoreError::Backend(error.to_string()))?;
                fs::write(&manifest_path, json_content).map_err(|error| StoreError::Backend(error.to_string()))?;
            }

            let mut stored = file;
            stored.revision = new_revision;
            if let Some(parent) = file_path.parent() {
                fs::create_dir_all(parent).map_err(|error| StoreError::Backend(error.to_string()))?;
            }
            let json_content = serde_json::to_string_pretty(&stored)
                .map_err(|error| StoreError::Backend(error.to_string()))?;
            fs::write(&file_path, json_content).map_err(|error| StoreError::Backend(error.to_string()))?;
            Ok(new_revision)
        })
    }

    fn remove_file(
        &self,
        slug: &str,
        path: &str,
        base_revision: u64,
        manifest: &ProjectManifest,
    ) -> Fut<Result<u64, StoreError>> {
        self.put(
            StoredFile {
                project: slug.to_string(),
                path: path.to_string(),
                bytes: Vec::new(),
                revision: 0,
                bundle_version: manifest.bundle_version.clone(),
                deleted: true,
            },
            base_revision,
            manifest,
        )
    }

    fn replace_project(
        &self,
        slug: &str,
        files: Vec<StoredFile>,
        manifest: ProjectManifest,
    ) -> Fut<Result<(), StoreError>> {
        let project_directory = self.project_directory(slug);
        let files_directory = project_directory.join("files");
        let files_new_directory = project_directory.join("files.new");
        let files_old_directory = project_directory.join("files.old");
        let manifest_path = self.manifest_path(slug);
        let manifest_new_path = project_directory.join("manifest.json.new");
        let slug_string = slug.to_string();
        Box::pin(async move {
            let _lock = ProjectLock::acquire(&project_directory)?;
            let revision = replacement_revision(read_records(&files_directory)?.iter().map(|file| file.revision));

            if files_new_directory.exists() {
                fs::remove_dir_all(&files_new_directory).map_err(|error| StoreError::Backend(error.to_string()))?;
            }
            if files_old_directory.exists() {
                fs::remove_dir_all(&files_old_directory).map_err(|error| StoreError::Backend(error.to_string()))?;
            }
            if manifest_new_path.exists() {
                fs::remove_file(&manifest_new_path).map_err(|error| StoreError::Backend(error.to_string()))?;
            }

            fs::create_dir_all(&files_new_directory).map_err(|error| StoreError::Backend(error.to_string()))?;
            for mut file in files {
                file.project = slug_string.clone();
                file.revision = revision;
                let sanitized = file.path.replace('/', "__");
                let file_path = files_new_directory.join(format!("{sanitized}.json"));
                let json_content = serde_json::to_string_pretty(&file)
                    .map_err(|error| StoreError::Backend(error.to_string()))?;
                fs::write(file_path, json_content).map_err(|error| StoreError::Backend(error.to_string()))?;
            }

            let manifest = following(read_generation(&manifest_path)?, manifest);
            let manifest_json = serde_json::to_string_pretty(&manifest)
                .map_err(|error| StoreError::Backend(error.to_string()))?;
            fs::write(&manifest_new_path, manifest_json)
                .map_err(|error| StoreError::Backend(error.to_string()))?;

            // Atomic stage swap: rename current files -> files.old, files.new -> files, manifest.json.new -> manifest.json
            if files_directory.exists() {
                fs::rename(&files_directory, &files_old_directory)
                    .map_err(|error| StoreError::Backend(error.to_string()))?;
            }
            fs::rename(&files_new_directory, &files_directory)
                .map_err(|error| StoreError::Backend(error.to_string()))?;
            fs::rename(&manifest_new_path, &manifest_path)
                .map_err(|error| StoreError::Backend(error.to_string()))?;

            if files_old_directory.exists() {
                let _ = fs::remove_dir_all(&files_old_directory);
            }

            Ok(())
        })
    }

    fn remove_project(&self, slug: &str) -> Fut<Result<(), StoreError>> {
        let project_directory = self.project_directory(slug);
        let files_directory = project_directory.join("files");
        let manifest_path = self.manifest_path(slug);
        let manifest_new_path = project_directory.join("manifest.json.new");
        let slug = slug.to_string();
        Box::pin(async move {
            let _lock = ProjectLock::acquire(&project_directory)?;
            let record = removal_record(read_generation(&manifest_path)?, &slug);
            let record_json = serde_json::to_string_pretty(&record)
                .map_err(|error| StoreError::Backend(error.to_string()))?;
            // The record first: a removal that fails after it leaves files no older page can
            // save over, where one that failed before it would leave the old generation open.
            fs::write(&manifest_new_path, record_json).map_err(|error| StoreError::Backend(error.to_string()))?;
            fs::rename(&manifest_new_path, &manifest_path).map_err(|error| StoreError::Backend(error.to_string()))?;
            if files_directory.exists() {
                fs::remove_dir_all(&files_directory).map_err(|error| StoreError::Backend(error.to_string()))?;
            }
            Ok(())
        })
    }

    fn remove_interrupted_import(&self, slug: &str) -> Fut<Result<bool, StoreError>> {
        let project_directory = self.project_directory(slug);
        let files_directory = project_directory.join("files");
        let manifest_path = self.manifest_path(slug);
        Box::pin(async move {
            let _lock = ProjectLock::acquire(&project_directory)?;
            if manifest_path.exists() {
                return Ok(false);
            }
            if files_directory.exists() {
                fs::remove_dir_all(&files_directory).map_err(|error| StoreError::Backend(error.to_string()))?;
            }
            Ok(true)
        })
    }

    fn source_snapshot(&self, slug: &str) -> Fut<Result<SourceSnapshot, StoreError>> {
        let project_directory = self.project_directory(slug);
        let manifest_path = self.manifest_path(slug);
        let files_directory = project_directory.join("files");
        Box::pin(async move {
            if !project_directory.exists() {
                return Ok(SourceSnapshot::default());
            }
            let _lock = ProjectLock::acquire(&project_directory)?;
            let manifest = read_manifest(&manifest_path)?.filter(|record| !record.removed);
            let files = read_records(&files_directory)?;
            Ok(SourceSnapshot { manifest, files })
        })
    }

    fn create_project_if_absent(
        &self,
        files: Vec<StoredFile>,
        manifest: ProjectManifest,
    ) -> Fut<Result<CreateOutcome, StoreError>> {
        let project_directory = self.project_directory(&manifest.slug);
        let files_directory = project_directory.join("files");
        let files_new_directory = project_directory.join("files.new");
        let manifest_path = self.manifest_path(&manifest.slug);
        let manifest_new_path = project_directory.join("manifest.json.new");
        Box::pin(async move {
            fs::create_dir_all(&project_directory).map_err(|error| StoreError::Backend(error.to_string()))?;
            let _lock = ProjectLock::acquire(&project_directory)?;
            // A record that will not decode is a project all the same.
            let has_manifest = !matches!(read_manifest(&manifest_path), Ok(record) if record.as_ref().is_none_or(|record| record.removed));
            let destination_exists = has_manifest || !read_records(&files_directory)?.is_empty();
            if destination_exists {
                return Ok(CreateOutcome::AlreadyExists);
            }

            if files_new_directory.exists() {
                fs::remove_dir_all(&files_new_directory).map_err(|error| StoreError::Backend(error.to_string()))?;
            }
            if manifest_new_path.exists() {
                fs::remove_file(&manifest_new_path).map_err(|error| StoreError::Backend(error.to_string()))?;
            }
            fs::create_dir_all(&files_new_directory).map_err(|error| StoreError::Backend(error.to_string()))?;
            for mut file in files {
                file.project = manifest.slug.clone();
                file.revision = 1;
                let sanitized = file.path.replace('/', "__");
                let json_content = serde_json::to_string_pretty(&file)
                    .map_err(|error| StoreError::Backend(error.to_string()))?;
                fs::write(files_new_directory.join(format!("{sanitized}.json")), json_content)
                    .map_err(|error| StoreError::Backend(error.to_string()))?;
            }
            let manifest = following(read_generation(&manifest_path)?, manifest);
            let manifest_json = serde_json::to_string_pretty(&manifest)
                .map_err(|error| StoreError::Backend(error.to_string()))?;
            fs::write(&manifest_new_path, manifest_json)
                .map_err(|error| StoreError::Backend(error.to_string()))?;

            if files_directory.exists() {
                fs::remove_dir_all(&files_directory).map_err(|error| StoreError::Backend(error.to_string()))?;
            }
            fs::rename(&files_new_directory, &files_directory)
                .map_err(|error| StoreError::Backend(error.to_string()))?;
            fs::rename(&manifest_new_path, &manifest_path)
                .map_err(|error| StoreError::Backend(error.to_string()))?;
            Ok(CreateOutcome::Created)
        })
    }

    fn update_manifest(
        &self,
        expected: ProjectManifest,
        manifest: ProjectManifest,
    ) -> Fut<Result<(), StoreError>> {
        let project_directory = self.project_directory(&manifest.slug);
        let manifest_path = self.manifest_path(&manifest.slug);
        let manifest_new_path = project_directory.join("manifest.json.new");
        Box::pin(async move {
            fs::create_dir_all(&project_directory).map_err(|error| StoreError::Backend(error.to_string()))?;
            let _lock = ProjectLock::acquire(&project_directory)?;
            if read_manifest(&manifest_path)? != Some(expected) {
                return Err(StoreError::StaleManifest);
            }
            let manifest_json = serde_json::to_string_pretty(&manifest)
                .map_err(|error| StoreError::Backend(error.to_string()))?;
            fs::write(&manifest_new_path, manifest_json)
                .map_err(|error| StoreError::Backend(error.to_string()))?;
            fs::rename(&manifest_new_path, &manifest_path)
                .map_err(|error| StoreError::Backend(error.to_string()))
        })
    }

    fn manifests(&self) -> Fut<Result<ManifestList, StoreError>> {
        let root = self.root.clone();
        Box::pin(async move {
            let read_directory = fs::read_dir(&root).map_err(|error| StoreError::Backend(error.to_string()))?;
            let mut list = ManifestList::default();
            for entry in read_directory {
                let entry = entry.map_err(|error| StoreError::Backend(error.to_string()))?;
                let path = entry.path();
                let directory_name = entry.file_name().to_string_lossy().into_owned();
                if directory_name.ends_with(".new") || directory_name.ends_with(".old") || directory_name.starts_with('.') {
                    continue;
                }
                let manifest_file = path.join("manifest.json");
                if path.is_dir() && manifest_file.exists() {
                    let content = fs::read_to_string(&manifest_file)
                        .map_err(|error| StoreError::Backend(error.to_string()))?;
                    match serde_json::from_str::<ProjectManifest>(&content) {
                        Ok(manifest) => list.push(manifest),
                        Err(_) => list.undecodable.push(directory_name),
                    }
                }
            }
            list.sort();
            Ok(list)
        })
    }

    fn sweep_orphans(
        &self,
        known: &[String],
        protected_prefixes: &[String],
    ) -> Fut<Result<(), StoreError>> {
        let root = self.root.clone();
        let known = known.to_vec();
        let protected_prefixes = protected_prefixes.to_vec();
        Box::pin(async move {
            let read_directory = fs::read_dir(&root).map_err(|error| StoreError::Backend(error.to_string()))?;
            for entry in read_directory {
                let entry = entry.map_err(|error| StoreError::Backend(error.to_string()))?;
                let path = entry.path();
                let directory_name = entry.file_name().to_string_lossy().into_owned();
                if directory_name.ends_with(".new") || directory_name.ends_with(".old") || directory_name.starts_with('.') {
                    continue;
                }
                if path.is_dir() {
                    let slug = directory_name;
                    let manifest_file = path.join("manifest.json");
                    if !manifest_file.exists()
                        && !sweep_protects(&slug, &known, &protected_prefixes)
                    {
                        fs::remove_dir_all(&path).map_err(|error| StoreError::Backend(error.to_string()))?;
                    }
                }
            }
            Ok(())
        })
    }
}
