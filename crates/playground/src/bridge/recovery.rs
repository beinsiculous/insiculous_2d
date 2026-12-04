//! Recover the latest source changes as a new, complete, editable project.
//!
//! The copy is built from the same strict source snapshot and bundled baseline a migration
//! uses, then created at the first free `<source>-recovered[-N]`. It never overwrites an
//! existing project and never writes the source. After the copy commits, only the manifest
//! whose notice the page was looking at moves, so the notice clears without claiming a merge.

use crate::migration::{
    copy_files, is_recovery_copy, recovery_manifest, recovery_slug, source_stamp, Baseline,
    MigrationDescriptor,
};
use crate::projects::ProjectCompatibility;
use crate::store::{CreateOutcome, ProjectStore, StoreError};

/// How many numbered recovery names one call will try before giving up.
const RECOVERY_ATTEMPTS: u32 = 1000;
const MANIFEST_UPDATE_ATTEMPTS: u8 = 3;

/// Which descriptor an action names, and which manifest carries the notice it clears.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RecoveryPlan {
    pub descriptor: MigrationDescriptor,
    /// The Classic, suppression marker, or recovery copy whose `recovered` stamp moves.
    pub notice_slug: String,
}

/// Resolve the page's `target` descriptor against the active project, before draining.
///
/// An active Classic or fresh project clears the target's notice; an active recovery copy
/// clears its own. Anything else, or an unknown target, is refused without a store write.
pub(crate) fn recovery_plan(
    active_slug: &str,
    target: &str,
    descriptors: &[MigrationDescriptor],
) -> Result<RecoveryPlan, String> {
    let descriptor = descriptors
        .iter()
        .find(|descriptor| descriptor.target == target)
        .cloned()
        .ok_or_else(|| format!("unknown migration target: {target}"))?;
    let notice_slug = if active_slug == descriptor.target || active_slug == descriptor.fresh {
        descriptor.target.clone()
    } else if is_recovery_copy(active_slug, &descriptor.source) {
        active_slug.to_string()
    } else {
        return Err(format!(
            "this project is not part of the {target} migration relationship"
        ));
    };
    Ok(RecoveryPlan {
        descriptor,
        notice_slug,
    })
}

/// Create the first free recovery copy of the descriptor's current source state, then move
/// only the notice-bearing manifest's `recovered` stamp. Source and target files keep their
/// bytes and revisions; a failed copy changes neither.
pub(crate) async fn recover_source_copy(
    store: &dyn ProjectStore,
    plan: &RecoveryPlan,
    bundle_version: &str,
    baseline: &Baseline<'_>,
) -> Result<String, String> {
    let source = store
        .source_snapshot(&plan.descriptor.source)
        .await
        .map_err(|error| format!("the old project could not be read: {error}"))?;
    if !source.has_saved_source() {
        return Err("the old project has no saved changes to recover".to_string());
    }
    let stamp = source_stamp(&source.files);

    let mut attempt = 1;
    let destination = loop {
        let slug = recovery_slug(&plan.descriptor.source, attempt);
        let files = copy_files(&plan.descriptor, &source, baseline, &slug, bundle_version)?;
        let manifest = recovery_manifest(&plan.descriptor, &slug, stamp.clone(), bundle_version, &files);
        match store.create_project_if_absent(files, manifest).await {
            Ok(CreateOutcome::Created) => break slug,
            Ok(CreateOutcome::AlreadyExists) => {
                attempt += 1;
                if attempt > RECOVERY_ATTEMPTS {
                    return Err("no free recovery name is available".to_string());
                }
            }
            Err(error) => return Err(format!("the recovery copy could not be created: {error}")),
        }
    };

    record_recovered(store, &plan.notice_slug, &plan.descriptor.source, stamp).await;
    Ok(destination)
}

/// Move the notice manifest's `recovered` stamp to the source state just copied. Existing
/// `consumed` and `suppressed` metadata is preserved; a manifest that lost its compatibility
/// record (an import, or a v8 writer) gains one so the notice can clear once.
async fn record_recovered(
    store: &dyn ProjectStore,
    notice_slug: &str,
    source_slug: &str,
    stamp: crate::projects::SourceStamp,
) {
    let mut update_attempt = 0;
    loop {
        update_attempt += 1;
        let snapshot = match store.source_snapshot(notice_slug).await {
            Ok(snapshot) => snapshot,
            Err(error) => {
                log::warn!("the recovered stamp could not be written: {error}");
                return;
            }
        };
        let Some(mut manifest) = snapshot.manifest else {
            log::warn!("the recovered stamp had no manifest to record against ({notice_slug})");
            return;
        };
        let expected = manifest.clone();
        manifest.compatibility = match manifest.compatibility.take() {
            Some(mut compatibility) if compatibility.source_slug == source_slug => {
                compatibility.recovered = Some(stamp.clone());
                Some(compatibility)
            }
            Some(compatibility) => {
                log::warn!(
                    "{notice_slug} belongs to a different source ({})",
                    compatibility.source_slug
                );
                return;
            }
            None => Some(ProjectCompatibility {
                source_slug: source_slug.to_string(),
                consumed: None,
                recovered: Some(stamp.clone()),
                suppressed: false,
            }),
        };
        match store.update_manifest(expected, manifest).await {
            Ok(()) => return,
            Err(StoreError::StaleManifest) if update_attempt < MANIFEST_UPDATE_ATTEMPTS => continue,
            Err(StoreError::StaleManifest) => {
                log::warn!("the recovered stamp kept changing; leaving its current record intact");
                return;
            }
            Err(error) => {
                log::warn!("the recovered stamp could not be written: {error}");
                return;
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

/// Recover the descriptor named by `target` as a new project, and resolve with its exact
/// slug. The active project must be its Classic, its fresh project, or one of its recovery
/// copies; anything else is refused before the drain. The page navigates to the new slug
/// after the commit. A failure after the drain restores the active project's write epoch.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn playground_recover_source(target: String) -> js_sys::Promise {
    wasm_bindgen_futures::future_to_promise(async move {
        if !crate::projects::validate_slug(&target) {
            return Err(JsValue::from_str(&format!(
                "invalid migration target: {target}"
            )));
        }
        let active_manifest = crate::web_entry::active_manifest()
            .ok_or_else(|| JsValue::from_str("no active project manifest"))?;
        let descriptors = crate::web_entry::migrations();
        let plan = recovery_plan(&active_manifest.slug, &target, &descriptors)
            .map_err(|error| JsValue::from_str(&error))?;

        crate::persist::drain_then_epoch()
            .await
            .map_err(|error| JsValue::from_str(&error))?;

        let operation = async {
            let store = crate::web_entry::active_store()
                .ok_or_else(|| "no active project store".to_string())?;
            let baseline_reader = |source_slug: &str, path: &str| -> Option<Vec<u8>> {
                common::vfs::read(&std::path::PathBuf::from(format!(
                    "{}/projects/{source_slug}/{path}",
                    crate::web_entry::ASSET_BASE
                )))
                .ok()
            };
            let baseline = Baseline::new(&baseline_reader);
            recover_source_copy(
                store.as_ref(),
                &plan,
                crate::web_entry::BUNDLE_VERSION,
                &baseline,
            )
            .await
        };
        let slug = crate::bridge::restore_on_error(
            operation.await,
            crate::bridge::restore_after_drain_failure,
        )
        .map_err(|error| JsValue::from_str(&error))?;
        Ok(JsValue::from_str(&slug))
    })
}

#[cfg(test)]
mod tests;
