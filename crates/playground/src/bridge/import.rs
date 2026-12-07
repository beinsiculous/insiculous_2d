//! The archive import export: validate, select the destination, drain, then write.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

use super::restore_after_drain_failure;
use super::{CURRENT_PROJECT_ROOT, HOOKS};

/// The encoded size limit for Aseprite uploads supported by this build.
#[wasm_bindgen]
pub fn playground_aseprite_upload_limit() -> usize {
    engine_core::aseprite::MAX_ENCODED_BYTES
}

/// Import an asset after validation. A taken name answers unwritten unless `replace`.
#[wasm_bindgen]
pub fn playground_write_file_bytes(name: String, bytes: Vec<u8>, replace: bool) -> Result<String, JsValue> {
    let project_root = CURRENT_PROJECT_ROOT.with(|root| root.borrow().clone())
        .ok_or_else(|| JsValue::from_str("no active project root"))?;
    let open_song = HOOKS.with(|hooks| hooks.borrow().open_song.clone())
        .and_then(|mirror| mirror.lock().ok().and_then(|open_song| open_song.clone()));
    let outcome = crate::upload::import_file(&project_root, &name, &bytes, open_song.as_deref(), replace)
        .map_err(|error| JsValue::from_str(&error))?;
    let mailbox = HOOKS.with(|hooks| hooks.borrow().song_import.clone());
    if let (true, Some(path), Some(mailbox)) = (outcome.open_song_replaced, open_song, mailbox) {
        if let Ok(mut slot) = mailbox.lock() {
            *slot = Some(editor_integration::SongImport { path, bytes });
        }
    }
    if outcome.written && outcome.kind == crate::upload::UploadKind::Sprite {
        HOOKS.with(|hooks| {
            if let Some(mailbox) = &hooks.borrow().asset_imported {
                if let (Ok(mut paths), Some(path)) = (mailbox.lock(), outcome.destination.strip_prefix("assets/")) {
                    paths.insert(path.to_string());
                }
            }
        });
    }
    serde_json::to_string(&outcome).map_err(|error| JsValue::from_str(&error.to_string()))
}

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
