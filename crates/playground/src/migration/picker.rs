//! The project picker's rows and an old archive's destination slug, both derived from
//! the same migration descriptors the boot read.

use std::collections::HashSet;

use crate::projects::{ProjectEntry, ProjectManifest, ProjectOrigin};
use crate::store::ProjectStore;

use super::{is_recovery_copy, recovery_slug, MigrationDescriptor, MigrationState};

/// How many numbered recovery destinations one archive import will try.
const MAX_ARCHIVE_DESTINATIONS: u32 = 1000;

/// The project picker's rows: the existing list, with the compatibility source hidden, the
/// fresh project carrying the target's status, one target row when a Classic exists or would
/// be created, the target absent when a reset suppressed it, and every stored recovery copy
/// carrying its own notice state.
pub fn list_projects_with_migrations(
    bundled: &[ProjectManifest],
    stored: &[ProjectManifest],
    states: &[MigrationState],
) -> Vec<ProjectEntry> {
    let state_for_slug = |slug: &str| {
        states.iter().find(|state| {
            state.descriptor.source == slug
                || state.descriptor.target == slug
                || state.descriptor.fresh == slug
        })
    };
    let recovery_state_for_slug = |slug: &str| {
        states
            .iter()
            .find(|state| is_recovery_copy(slug, &state.descriptor.source))
    };

    let mut bundled_entries = Vec::new();
    let mut stored_entries = Vec::new();
    for mut entry in crate::projects::list_projects(bundled, stored) {
        let slug = entry.manifest.slug.clone();
        if entry.is_bundled {
            if let Some(state) = state_for_slug(&slug) {
                if slug == state.descriptor.source {
                    continue;
                }
                if slug == state.descriptor.fresh {
                    entry.migration = Some(state.status());
                }
            }
            bundled_entries.push(entry);
            continue;
        }

        if let Some(state) = state_for_slug(&slug) {
            if slug == state.descriptor.target {
                if state.suppressed {
                    continue;
                }
                entry.migration = Some(state.status());
            } else if slug == state.descriptor.source {
                continue;
            } else {
                entry.migration = Some(state.status());
            }
        } else if let Some(state) = recovery_state_for_slug(&slug) {
            entry.migration = Some(state.recovery_status(&entry.manifest));
        }
        stored_entries.push(entry);
    }

    for state in states {
        if state.suppressed {
            continue;
        }
        if !state.source_saved || state.target_exists || !state.baseline_available {
            continue;
        }
        if stored_entries
            .iter()
            .any(|entry| entry.manifest.slug == state.descriptor.target)
        {
            continue;
        }
        let bundle_version = bundled
            .iter()
            .find(|manifest| manifest.slug == state.descriptor.fresh)
            .map(|manifest| manifest.bundle_version.clone())
            .unwrap_or_default();
        stored_entries.push(ProjectEntry {
            manifest: ProjectManifest::new(
                state.descriptor.target.clone(),
                state.descriptor.title.clone(),
                bundle_version,
                "",
                ProjectOrigin::Saved,
            ),
            is_bundled: false,
            has_stored_files: false,
            differs_from_bundle: false,
            migration: Some(state.status()),
        });
    }

    stored_entries.sort_by(|first, second| first.manifest.slug.cmp(&second.manifest.slug));
    bundled_entries.extend(stored_entries);
    bundled_entries
}

/// The stored slug an old source archive imports as: the first destination with no bundled
/// manifest, stored manifest or file/tombstone record — the Classic target, then
/// `<source>-recovered`, `<source>-recovered-2`, … Nothing taken is ever selected again.
///
/// A read or decode error cannot prove a candidate free, so it is returned rather than
/// skipped. Exhaustion is an error, never a fallback onto a taken slug.
pub async fn archive_destination(
    store: &dyn ProjectStore,
    archive_slug: &str,
    bundled: &[ProjectManifest],
    descriptors: &[MigrationDescriptor],
) -> Result<String, String> {
    let Some(descriptor) = descriptors
        .iter()
        .find(|descriptor| descriptor.source == archive_slug)
    else {
        return Ok(archive_slug.to_string());
    };
    let bundled_slugs: HashSet<&str> = bundled
        .iter()
        .map(|manifest| manifest.slug.as_str())
        .collect();
    let candidates = std::iter::once(descriptor.target.clone()).chain(
        (1..=MAX_ARCHIVE_DESTINATIONS).map(|attempt| recovery_slug(&descriptor.source, attempt)),
    );
    for candidate in candidates {
        if bundled_slugs.contains(candidate.as_str()) {
            continue;
        }
        let snapshot = store.source_snapshot(&candidate).await.map_err(|error| {
            format!("the archive destination {candidate} could not be read: {error}")
        })?;
        if snapshot.manifest.is_none() && snapshot.files.is_empty() {
            return Ok(candidate);
        }
    }
    Err(format!(
        "no free archive destination is available for {}",
        descriptor.source
    ))
}
