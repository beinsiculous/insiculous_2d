//! Project reset: the ordinary one, and the suppression marker an explicit Classic reset
//! leaves in its place.
//!
//! Resetting a bundled project removes its stored records and the bundle shows through
//! again. Resetting the migration target is different: deleting it alone would let the next
//! request for its source migrate it straight back. The reset instead replaces it with an
//! empty manifest — no files — carrying `suppressed`, in one transaction, leaving the
//! source's bytes untouched.

use crate::migration::MigrationDescriptor;
use crate::projects::{ProjectManifest, ProjectOrigin};
use crate::store::ProjectStore;

/// Reset `slug`. A migration target becomes an empty suppression marker; every other slug
/// is removed as before.
pub(crate) async fn reset_project(
    store: &dyn ProjectStore,
    slug: &str,
    descriptors: &[MigrationDescriptor],
    bundle_version: &str,
) -> Result<(), String> {
    let Some(descriptor) = descriptors
        .iter()
        .find(|descriptor| descriptor.target == slug)
    else {
        return store.remove_project(slug).await.map_err(|error| error.to_string());
    };

    let snapshot = store
        .source_snapshot(slug)
        .await
        .map_err(|error| error.to_string())?;
    let mut marker = snapshot.manifest.unwrap_or_else(|| {
        ProjectManifest::new(
            slug,
            descriptor.title.clone(),
            bundle_version,
            "",
            ProjectOrigin::Saved,
        )
    });
    marker.slug = slug.to_string();
    marker.self_contained = true;
    marker.entry_scene = Some(descriptor.entry_scene.clone());
    // The consumed/recovered stamps survive a reset, so a later source write is still
    // comparable and can offer an explicit copy.
    let mut compatibility = marker.compatibility.take().unwrap_or_default();
    compatibility.source_slug = descriptor.source.clone();
    compatibility.suppressed = true;
    marker.compatibility = Some(compatibility);

    store
        .replace_project(slug, Vec::new(), marker)
        .await
        .map_err(|error| error.to_string())
}

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn playground_reset_project(slug: String) -> js_sys::Promise {
    wasm_bindgen_futures::future_to_promise(async move {
        if !crate::projects::validate_slug(&slug) {
            return Err(JsValue::from_str(&format!("invalid project slug: {slug}")));
        }
        crate::persist::drain_then_epoch()
            .await
            .map_err(|error| JsValue::from_str(&error))?;
        let operation = async {
            if let Some(store) = crate::web_entry::active_store() {
                reset_project(
                    store.as_ref(),
                    &slug,
                    &crate::web_entry::migrations(),
                    crate::web_entry::BUNDLE_VERSION,
                )
                .await?;
            }
            Ok(())
        };
        crate::bridge::restore_on_error(
            operation.await,
            crate::bridge::restore_after_drain_failure,
        )
        .map_err(|error| JsValue::from_str(&error))?;
        Ok(JsValue::TRUE)
    })
}

#[cfg(test)]
mod tests;
