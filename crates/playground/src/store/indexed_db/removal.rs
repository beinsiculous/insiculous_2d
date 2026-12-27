//! The two removals of a project's files: a reset, and an interrupted import's.

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{Event, IdbCursor, IdbObjectStore};

use crate::store::generation::removal_record;
use crate::store::idb_transaction::{to_javascript_value, TransactionResultHandle};
use crate::store::StoreError;

use super::cursors::{
    attach_request_callback, continue_cursor, extract_request_target_and_result, fail_transaction,
    project_range, CallbackCell,
};
use super::record::with_project_record;

/// Remove the project's files and leave its removal record, one generation on.
pub(super) fn remove_project(
    files_store: &IdbObjectStore,
    projects_store: &IdbObjectStore,
    project_slug: &str,
    result_cell: TransactionResultHandle<()>,
) -> Result<(), StoreError> {
    let files_store = files_store.clone();
    let inner_projects_store = projects_store.clone();
    let slug = project_slug.to_string();
    with_project_record(projects_store, project_slug, result_cell.clone(), move |record| {
        inner_projects_store
            .put(&to_javascript_value(&removal_record(record.generation(), &slug))?)
            .map_err(|error| StoreError::Backend(format!("removal record put error: {error:?}")))?;
        remove_files(&files_store, &slug, (), result_cell)
    })
}

/// Remove the files of a slug that has no record in this transaction, answering whether it
/// had none.
pub(super) fn remove_interrupted_import(
    files_store: &IdbObjectStore,
    projects_store: &IdbObjectStore,
    project_slug: &str,
    result_cell: TransactionResultHandle<bool>,
) -> Result<(), StoreError> {
    let files_store = files_store.clone();
    let slug = project_slug.to_string();
    with_project_record(projects_store, project_slug, result_cell.clone(), move |record| {
        if record.is_absent() {
            remove_files(&files_store, &slug, true, result_cell)
        } else {
            *result_cell.borrow_mut() = Some(Ok(false));
            Ok(())
        }
    })
}

/// Delete every file record of the project, decodable or not, then answer `answer`.
fn remove_files<T: Copy + 'static>(
    files_store: &IdbObjectStore,
    project_slug: &str,
    answer: T,
    result_cell: TransactionResultHandle<T>,
) -> Result<(), StoreError> {
    let range = project_range(project_slug)?;
    let cursor_request = files_store
        .open_cursor_with_range(&range)
        .map_err(|error| StoreError::Backend(format!("open cursor error: {error:?}")))?;
    let transaction = files_store.transaction();
    let callback_cell: CallbackCell = Rc::new(RefCell::new(None));
    let callback_clone = callback_cell.clone();

    let callback = Closure::wrap(Box::new(move |event: Event| {
        let step = match extract_request_target_and_result(&event) {
            Err(error) => Err(error),
            Ok((_, result)) if result.is_null() || result.is_undefined() => {
                *result_cell.borrow_mut() = Some(Ok(answer));
                let _ = callback_clone.borrow_mut().take();
                return;
            }
            Ok((_, result)) => {
                let cursor: IdbCursor = result.unchecked_into();
                cursor
                    .delete()
                    .map_err(|error| StoreError::Backend(format!("record delete error: {error:?}")))
                    .and_then(|_| continue_cursor(&cursor))
            }
        };
        if let Err(error) = step {
            fail_transaction(&transaction, &result_cell, error);
            let _ = callback_clone.borrow_mut().take();
        }
    }) as Box<dyn FnMut(Event)>);

    attach_request_callback(&cursor_request, &callback_cell, callback);
    Ok(())
}
