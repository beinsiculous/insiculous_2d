//! A project's generation: which import, creation or reset its files belong to.
//!
//! Every page saves with the generation its manifest carried at boot, and a store refuses
//! a save of any other. Per-path revisions cannot do this alone: a file with no record has
//! nothing to conflict with. A removed project therefore leaves a removal record in its
//! manifest's place, so its count goes on instead of starting over.

use serde::Deserialize;

use crate::projects::{ProjectManifest, ProjectOrigin};
use crate::store::{ManifestList, StoreError};

/// The generation of a manifest record whose other fields may not decode, so an import can
/// still replace such a project and a reset still remove it.
#[derive(Default, Deserialize)]
pub(crate) struct RecordedGeneration {
    #[serde(default)]
    pub(crate) generation: u64,
}

/// Whether a save under `manifest` may land on the project stored as `record`, or on
/// nothing stored.
pub(crate) fn fence_save(record: Option<&ProjectManifest>, manifest: &ProjectManifest) -> Result<(), StoreError> {
    let stored = record.map_or(0, |record| record.generation);
    if stored == manifest.generation {
        Ok(())
    } else {
        Err(StoreError::StaleGeneration { stored, held: manifest.generation })
    }
}

/// The manifest a fenced save writes beside its file, or `None` when the project has one.
pub(crate) fn first_save(record: Option<&ProjectManifest>, manifest: ProjectManifest) -> Option<ProjectManifest> {
    let has_manifest = record.is_some_and(|record| !record.removed);
    (!has_manifest).then_some(ProjectManifest { origin: ProjectOrigin::Saved, removed: false, ..manifest })
}

/// `manifest` as the project that follows generation `current`.
pub(crate) fn following(current: u64, manifest: ProjectManifest) -> ProjectManifest {
    ProjectManifest { generation: current + 1, removed: false, ..manifest }
}

/// What a removal leaves in the manifest's place.
pub(crate) fn removal_record(current: u64, slug: &str) -> ProjectManifest {
    let mut record = following(current, ProjectManifest::new(slug, slug, "", "", ProjectOrigin::Saved));
    record.removed = true;
    record
}

impl ManifestList {
    /// List one decoded record, as a project or as a removed one.
    pub(crate) fn push(&mut self, record: ProjectManifest) {
        if record.removed {
            self.removed.push(record);
        } else {
            self.manifests.push(record);
        }
    }

    /// Put every list in slug order.
    pub(crate) fn sort(&mut self) {
        self.manifests.sort_by(|first, second| first.slug.cmp(&second.slug));
        self.removed.sort_by(|first, second| first.slug.cmp(&second.slug));
        self.undecodable.sort();
    }

    /// The record of `slug`, a removal's included.
    #[cfg(any(target_arch = "wasm32", test))]
    pub(crate) fn record(&self, slug: &str) -> Option<&ProjectManifest> {
        self.manifests.iter().chain(&self.removed).find(|record| record.slug == slug)
    }
}
