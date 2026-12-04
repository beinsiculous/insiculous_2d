//! The archive import export: validate, select the destination, drain, then write.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

use super::restore_after_drain_failure;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn playground_import_zip(bytes: Vec<u8>) -> js_sys::Promise {
    wasm_bindgen_futures::future_to_promise(async move {
        let (mut manifest, mut files) =
            crate::archive::import_project(&bytes, crate::web_entry::BUNDLE_VERSION)
                .map_err(|error| JsValue::from_str(&error.to_string()))?;

        let store = crate::web_entry::active_store()
            .ok_or_else(|| JsValue::from_str("no active project store"))?;

        // The page fenced this archive by `playground_archive_slug`; the same async
        // selection over the store must name the destination here. Do it before the
        // drain, so a read error cannot leave the active project unable to save.
        let destination = crate::migration::archive_destination(
            store.as_ref(),
            &manifest.slug,
            &crate::web_entry::bundled_manifests(),
            &crate::web_entry::migrations(),
        )
        .await
        .map_err(|error| JsValue::from_str(&error))?;
        let canonicalized = destination != manifest.slug;
        manifest.slug = destination.clone();
        for file in &mut files {
            file.project = destination.clone();
        }

        crate::persist::drain_then_epoch()
            .await
            .map_err(|error| JsValue::from_str(&error))?;

        let stored = if canonicalized {
            // An old source archive lands on the first free Classic/recovery slug, including
            // when the occupant holds only file records; a race means the page must reload
            // and re-fence, never overwrite.
            match store.create_project_if_absent(files, manifest).await {
                Ok(crate::store::CreateOutcome::Created) => Ok(()),
                Ok(crate::store::CreateOutcome::AlreadyExists) => Err(
                    "that project was created in another tab — reload before importing".to_string(),
                ),
                Err(store_error) => Err(store_error.to_string()),
            }
        } else {
            store
                .replace_project(&destination, files, manifest)
                .await
                .map_err(|store_error| store_error.to_string())
        };
        if let Err(store_error) = stored {
            restore_after_drain_failure();
            return Err(JsValue::from_str(&store_error));
        }

        Ok(JsValue::from_str(&destination))
    })
}
