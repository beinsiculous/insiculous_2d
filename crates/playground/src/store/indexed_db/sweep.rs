//! The orphan sweep's cursor pass and the key readers it needs.

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Event, IdbCursor, IdbObjectStore, IdbRequest, IdbTransaction};

use crate::store::idb_transaction::TransactionResultHandle;
use crate::store::StoreError;

use super::cursors::{
    attach_request_callback, continue_cursor, extract_request_target_and_result,
    fail_transaction, CallbackCell,
};

/// Delete the files of every project not in `known` that has no manifest record now.
///
/// The record keys are read in this same transaction, decoded or not, so an import
/// another tab committed after this boot read its manifests is never taken for an
/// orphan. Each file's project comes from its key, never its value. Every failure
/// aborts the transaction, so a sweep that fails part-way deletes nothing.
pub fn sweep_orphans_cursor(
    files_store: &IdbObjectStore,
    projects_store: &IdbObjectStore,
    known: &[String],
    protected_prefixes: &[String],
    result_cell: TransactionResultHandle<()>,
) -> Result<(), StoreError> {
    let known_set: std::collections::HashSet<String> = known.iter().cloned().collect();
    let protected_prefixes: Vec<String> = protected_prefixes.to_vec();
    let keys_request = projects_store
        .get_all_keys()
        .map_err(|error| StoreError::Backend(format!("{error:?}")))?;

    let transaction = files_store.transaction();
    let inner_files_store = files_store.clone();
    let callback_cell: CallbackCell = Rc::new(RefCell::new(None));
    let callback_clone = callback_cell.clone();

    let callback = Closure::wrap(Box::new(move |event: Event| {
        let opened = extract_request_target_and_result(&event)
            .and_then(|(_, keys)| manifest_keys(&keys))
            .and_then(|manifest_keys| {
                let mut keep = known_set.clone();
                keep.extend(manifest_keys);
                let cursor_request = inner_files_store
                    .open_cursor()
                    .map_err(|error| StoreError::Backend(format!("open cursor error: {error:?}")))?;
                attach_sweep_callback(
                    &cursor_request,
                    keep,
                    protected_prefixes.clone(),
                    transaction.clone(),
                    result_cell.clone(),
                );
                Ok(())
            });
        if let Err(error) = opened {
            fail_transaction(&transaction, &result_cell, error);
        }
        let _ = callback_clone.borrow_mut().take();
    }) as Box<dyn FnMut(Event)>);

    attach_request_callback(&keys_request, &callback_cell, callback);
    Ok(())
}

fn attach_sweep_callback(
    cursor_request: &IdbRequest,
    keep: std::collections::HashSet<String>,
    protected_prefixes: Vec<String>,
    transaction: IdbTransaction,
    result_cell: TransactionResultHandle<()>,
) {
    let sweep_callback_cell: CallbackCell = Rc::new(RefCell::new(None));
    let sweep_callback_clone = sweep_callback_cell.clone();
    let sweep_callback = Closure::wrap(Box::new(move |cursor_event: Event| {
        let step = match extract_request_target_and_result(&cursor_event) {
            Err(error) => Err(error),
            Ok((_, cursor_result)) if cursor_result.is_null() || cursor_result.is_undefined() => {
                *result_cell.borrow_mut() = Some(Ok(()));
                let _ = sweep_callback_clone.borrow_mut().take();
                return;
            }
            Ok((_, cursor_result)) => {
                let cursor: IdbCursor = cursor_result.unchecked_into();
                record_project(&cursor).and_then(|project| {
                    let protected = protected_prefixes
                        .iter()
                        .any(|prefix| project.starts_with(prefix.as_str()));
                    if !keep.contains(&project) && !protected {
                        cursor
                            .delete()
                            .map_err(|error| StoreError::Backend(format!("orphan delete error: {error:?}")))?;
                    }
                    continue_cursor(&cursor)
                })
            }
        };
        if let Err(error) = step {
            fail_transaction(&transaction, &result_cell, error);
            let _ = sweep_callback_clone.borrow_mut().take();
        }
    }) as Box<dyn FnMut(Event)>);
    attach_request_callback(cursor_request, &sweep_callback_cell, sweep_callback);
}

/// The project a file record belongs to, from its `[project, path]` key.
fn record_project(cursor: &IdbCursor) -> Result<String, StoreError> {
    let key = cursor.key().map_err(|error| StoreError::Backend(format!("record key error: {error:?}")))?;
    key.dyn_ref::<js_sys::Array>()
        .and_then(|parts| parts.get(0).as_string())
        .ok_or_else(|| StoreError::Backend(format!("a file record's key names no project: {key:?}")))
}

/// Every manifest record's key, which is its slug; a key that is not text fails the read.
fn manifest_keys(keys: &JsValue) -> Result<Vec<String>, StoreError> {
    let keys = keys
        .dyn_ref::<js_sys::Array>()
        .ok_or_else(|| StoreError::Backend("the manifest keys are not a list".to_string()))?;
    keys.iter()
        .map(|key| {
            key.as_string()
                .ok_or_else(|| StoreError::Backend(format!("a manifest key is not text: {key:?}")))
        })
        .collect()
}
