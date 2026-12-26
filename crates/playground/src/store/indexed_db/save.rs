//! The compare-and-swap save of one file: generation, then revision, then both puts.

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsValue;
use web_sys::{Event, IdbObjectStore};

use crate::projects::ProjectManifest;
use crate::store::generation::{fence_save, first_save};
use crate::store::idb_transaction::{from_javascript_value, to_javascript_value, TransactionResultHandle};
use crate::store::{StoredFile, StoreError};

use super::cursors::{
    attach_request_callback, extract_request_target_and_result, fail_transaction, CallbackCell,
};
use super::record::with_project_record;

/// Save `file` over `base_revision` if `manifest` still names the stored generation.
pub(super) fn save_file(
    files_store: &IdbObjectStore,
    projects_store: &IdbObjectStore,
    file: StoredFile,
    base_revision: u64,
    manifest: ProjectManifest,
    result_cell: TransactionResultHandle<u64>,
) -> Result<(), StoreError> {
    let files_store = files_store.clone();
    let inner_projects_store = projects_store.clone();
    let project_slug = file.project.clone();
    with_project_record(projects_store, &project_slug, result_cell.clone(), move |record| {
        let record = record.decode()?;
        fence_save(record.as_ref(), &manifest)?;
        let upserted_manifest = first_save(record.as_ref(), manifest);
        save_over_revision(files_store, inner_projects_store, file, base_revision, upserted_manifest, result_cell)
    })
}

fn save_over_revision(
    files_store: IdbObjectStore,
    projects_store: IdbObjectStore,
    file: StoredFile,
    base_revision: u64,
    upserted_manifest: Option<ProjectManifest>,
    result_cell: TransactionResultHandle<u64>,
) -> Result<(), StoreError> {
    let key = js_sys::Array::of2(&JsValue::from_str(&file.project), &JsValue::from_str(&file.path));
    let request = files_store
        .get(&key)
        .map_err(|error| StoreError::Backend(format!("file get error: {error:?}")))?;
    let transaction = files_store.transaction();
    let callback_cell: CallbackCell = Rc::new(RefCell::new(None));
    let callback_clone = callback_cell.clone();

    let callback = Closure::wrap(Box::new(move |event: Event| {
        let saved = extract_request_target_and_result(&event).and_then(|(_, value)| {
            let stored = stored_revision(&value, &file)?;
            if stored != base_revision {
                return Err(StoreError::StaleRevision { stored, base: base_revision });
            }
            if let Some(manifest) = &upserted_manifest {
                projects_store
                    .put(&to_javascript_value(manifest)?)
                    .map_err(|error| StoreError::Backend(format!("manifest put error: {error:?}")))?;
            }
            let updated_file = StoredFile { revision: base_revision + 1, ..file.clone() };
            files_store
                .put(&to_javascript_value(&updated_file)?)
                .map_err(|error| StoreError::Backend(format!("file put error: {error:?}")))?;
            *result_cell.borrow_mut() = Some(Ok(updated_file.revision));
            Ok(())
        });
        if let Err(error) = saved {
            fail_transaction(&transaction, &result_cell, error);
        }
        let _ = callback_clone.borrow_mut().take();
    }) as Box<dyn FnMut(Event)>);

    attach_request_callback(&request, &callback_cell, callback);
    Ok(())
}

/// The revision of the record at the file's path, 0 with none.
fn stored_revision(value: &JsValue, file: &StoredFile) -> Result<u64, StoreError> {
    if value.is_null() || value.is_undefined() {
        return Ok(0);
    }
    from_javascript_value::<StoredFile>(value).map(|stored| stored.revision).map_err(|error| {
        StoreError::Backend(format!(
            "refusing to write over the stored record {}/{}, which cannot be decoded: {error}",
            file.project, file.path
        ))
    })
}
