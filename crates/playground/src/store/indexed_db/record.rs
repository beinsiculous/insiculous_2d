//! The project record of the `projects` store, read inside the transaction that acts on it.

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsValue;
use web_sys::{Event, IdbObjectStore};

use crate::projects::ProjectManifest;
use crate::store::generation::RecordedGeneration;
use crate::store::idb_transaction::{from_javascript_value, TransactionResultHandle};
use crate::store::StoreError;

use super::cursors::{
    attach_request_callback, extract_request_target_and_result, fail_transaction, CallbackCell,
};

/// The stored value at a project's slug, decoded only as far as its reader needs.
pub(super) struct ProjectRecord(JsValue);

impl ProjectRecord {
    pub(super) fn is_absent(&self) -> bool {
        self.0.is_null() || self.0.is_undefined()
    }

    /// The record, a removal's included, or an `Err` when it will not decode.
    pub(super) fn decode(&self) -> Result<Option<ProjectManifest>, StoreError> {
        if self.is_absent() {
            return Ok(None);
        }
        from_javascript_value(&self.0).map(Some).map_err(|error| {
            StoreError::Backend(format!("the stored project record cannot be decoded: {error}"))
        })
    }

    /// Whether a project is stored. A record that will not decode is one all the same.
    pub(super) fn is_project(&self) -> bool {
        match self.decode() {
            Ok(record) => record.is_some_and(|record| !record.removed),
            Err(_) => true,
        }
    }

    /// The project's generation, 0 with no record or one that carries none to read.
    pub(super) fn generation(&self) -> u64 {
        from_javascript_value::<RecordedGeneration>(&self.0).unwrap_or_default().generation
    }
}

/// Read the record of `project_slug` and hand it to `then`, still inside the transaction.
/// An `Err` from either aborts it, so nothing it wrote is kept.
pub(super) fn with_project_record<T: 'static>(
    projects_store: &IdbObjectStore,
    project_slug: &str,
    result_cell: TransactionResultHandle<T>,
    then: impl FnOnce(ProjectRecord) -> Result<(), StoreError> + 'static,
) -> Result<(), StoreError> {
    let request = projects_store
        .get(&JsValue::from_str(project_slug))
        .map_err(|error| StoreError::Backend(format!("project record get error: {error:?}")))?;
    let transaction = projects_store.transaction();
    let callback_cell: CallbackCell = Rc::new(RefCell::new(None));
    let callback_clone = callback_cell.clone();
    let mut then = Some(then);

    let callback = Closure::wrap(Box::new(move |event: Event| {
        let step = extract_request_target_and_result(&event)
            .and_then(|(_, value)| then.take().map_or(Ok(()), |then| then(ProjectRecord(value))));
        if let Err(error) = step {
            fail_transaction(&transaction, &result_cell, error);
        }
        let _ = callback_clone.borrow_mut().take();
    }) as Box<dyn FnMut(Event)>);

    attach_request_callback(&request, &callback_cell, callback);
    Ok(())
}
