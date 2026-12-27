//! IndexedDB implementation of [`ProjectStore`] for wasm targets.
//!
//! Stores project records in database `beinsiculous.playground` (version 1)
//! with object stores:
//! - `files` keyed by compound path `["project", "path"]`
//! - `projects` keyed by `slug`, a removed project's record included

pub mod cursors;
mod record;
mod removal;
mod save;
mod sweep;

use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    Event, IdbDatabase, IdbOpenDbRequest, IdbTransaction, IdbTransactionMode,
    IdbVersionChangeEvent,
};

use crate::projects::ProjectManifest;
use crate::store::idb_transaction::IdbTransactionFuture;
use crate::store::indexed_db::cursors::EventClosure;
use crate::store::{
    CreateOutcome, Fut, ManifestList, ProjectStore, SourceSnapshot, StoredFile, StoreError,
};

const DB_NAME: &str = "beinsiculous.playground";
const DB_VERSION: u32 = 1;
const STORE_FILES: &str = "files";
const STORE_PROJECTS: &str = "projects";

type OpenDbState = (Option<Result<(), StoreError>>, Option<std::task::Waker>);
type OpenDbStateCell = Rc<RefCell<OpenDbState>>;

/// IndexedDB-backed project store.
#[derive(Clone)]
pub struct IndexedDbStore {
    database: IdbDatabase,
}

impl IndexedDbStore {
    /// Open the IndexedDB database, creating object stores on upgrade.
    pub async fn open() -> Result<Self, StoreError> {
        let window = web_sys::window().ok_or(StoreError::Unavailable)?;
        let factory = window
            .indexed_db()
            .map_err(|error| StoreError::Backend(format!("{error:?}")))?
            .ok_or(StoreError::Unavailable)?;

        let open_request: IdbOpenDbRequest = factory
            .open_with_u32(DB_NAME, DB_VERSION)
            .map_err(|error| StoreError::Backend(format!("{error:?}")))?;

        let (database_cell, open_future) = open_request_future(&open_request);
        open_future.await?;
        let database = database_cell.borrow_mut().take().ok_or_else(|| {
            StoreError::Backend("database open completed without result".to_string())
        })?;

        Ok(Self { database })
    }

    fn transaction(&self, store_names: &[&str], mode: IdbTransactionMode) -> Result<IdbTransaction, StoreError> {
        let store_names_array = js_sys::Array::new();
        for name in store_names {
            store_names_array.push(&JsValue::from_str(name));
        }
        self.database
            .transaction_with_str_sequence_and_mode(&store_names_array, mode)
            .map_err(|error| StoreError::Backend(format!("transaction creation failed: {error:?}")))
    }
}

fn open_request_future(
    open_request: &IdbOpenDbRequest,
) -> (Rc<RefCell<Option<IdbDatabase>>>, impl std::future::Future<Output = Result<(), StoreError>>) {
    let database_cell = Rc::new(RefCell::new(None));
    let state_cell: OpenDbStateCell = Rc::new(RefCell::new((None, None)));

    let database_cell_upgrade = database_cell.clone();
    let state_upgrade = state_cell.clone();
    let onupgradeneeded = Closure::wrap(Box::new(move |event: IdbVersionChangeEvent| {
        let target: IdbOpenDbRequest = match event.target() {
            Some(target_val) => target_val.unchecked_into(),
            None => {
                let mut state_guard = state_upgrade.borrow_mut();
                state_guard.0 = Some(Err(StoreError::Backend("missing upgrade event target".to_string())));
                if let Some(waker) = state_guard.1.take() {
                    waker.wake();
                }
                return;
            }
        };

        let database: IdbDatabase = match target.result() {
            Ok(result_val) => result_val.unchecked_into(),
            Err(error) => {
                let mut state_guard = state_upgrade.borrow_mut();
                state_guard.0 = Some(Err(StoreError::Backend(format!("upgrade result error: {error:?}"))));
                if let Some(waker) = state_guard.1.take() {
                    waker.wake();
                }
                return;
            }
        };

        // 1. Files store with keyPath ["project", "path"]
        let key_path = js_sys::Array::new();
        key_path.push(&JsValue::from_str("project"));
        key_path.push(&JsValue::from_str("path"));
        let params = web_sys::IdbObjectStoreParameters::new();
        params.set_key_path(&key_path);
        if let Err(error) = database.create_object_store_with_optional_parameters(STORE_FILES, &params) {
            let mut state_guard = state_upgrade.borrow_mut();
            state_guard.0 = Some(Err(StoreError::Backend(format!("create files store error: {error:?}"))));
            if let Some(waker) = state_guard.1.take() {
                waker.wake();
            }
            return;
        }

        // 2. Projects store with keyPath "slug"
        let project_params = web_sys::IdbObjectStoreParameters::new();
        project_params.set_key_path(&JsValue::from_str("slug"));
        if let Err(error) = database.create_object_store_with_optional_parameters(STORE_PROJECTS, &project_params) {
            let mut state_guard = state_upgrade.borrow_mut();
            state_guard.0 = Some(Err(StoreError::Backend(format!("create projects store error: {error:?}"))));
            if let Some(waker) = state_guard.1.take() {
                waker.wake();
            }
            return;
        }

        *database_cell_upgrade.borrow_mut() = Some(database);
    }) as Box<dyn FnMut(IdbVersionChangeEvent)>);

    let database_cell_success = database_cell.clone();
    let state_success = state_cell.clone();
    let onsuccess = Closure::wrap(Box::new(move |event: Event| {
        let target: IdbOpenDbRequest = match event.target() {
            Some(target_val) => target_val.unchecked_into(),
            None => {
                let mut state_guard = state_success.borrow_mut();
                state_guard.0 = Some(Err(StoreError::Backend("missing open success target".to_string())));
                if let Some(waker) = state_guard.1.take() {
                    waker.wake();
                }
                return;
            }
        };

        let database: IdbDatabase = match target.result() {
            Ok(result_val) => result_val.unchecked_into(),
            Err(error) => {
                let mut state_guard = state_success.borrow_mut();
                state_guard.0 = Some(Err(StoreError::Backend(format!("open result error: {error:?}"))));
                if let Some(waker) = state_guard.1.take() {
                    waker.wake();
                }
                return;
            }
        };

        *database_cell_success.borrow_mut() = Some(database);
        let mut state_guard = state_success.borrow_mut();
        state_guard.0 = Some(Ok(()));
        if let Some(waker) = state_guard.1.take() {
            waker.wake();
        }
    }) as Box<dyn FnMut(Event)>);

    let state_error = state_cell.clone();
    let onerror = Closure::wrap(Box::new(move |event: Event| {
        let mut state_guard = state_error.borrow_mut();
        state_guard.0 = Some(Err(StoreError::Backend(format!("open DB error: {event:?}"))));
        if let Some(waker) = state_guard.1.take() {
            waker.wake();
        }
    }) as Box<dyn FnMut(Event)>);

    open_request.set_onupgradeneeded(Some(onupgradeneeded.as_ref().unchecked_ref()));
    open_request.set_onsuccess(Some(onsuccess.as_ref().unchecked_ref()));
    open_request.set_onerror(Some(onerror.as_ref().unchecked_ref()));

    struct OpenFuture {
        state: OpenDbStateCell,
        _onupgrade: Closure<dyn FnMut(IdbVersionChangeEvent)>,
        _onsuccess: EventClosure,
        _onerror: EventClosure,
    }
    impl std::future::Future for OpenFuture {
        type Output = Result<(), StoreError>;
        fn poll(self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<Self::Output> {
            let mut state_guard = self.state.borrow_mut();
            if let Some(result) = state_guard.0.take() {
                std::task::Poll::Ready(result)
            } else {
                state_guard.1 = Some(cx.waker().clone());
                std::task::Poll::Pending
            }
        }
    }

    (database_cell, OpenFuture {
        state: state_cell,
        _onupgrade: onupgradeneeded,
        _onsuccess: onsuccess,
        _onerror: onerror,
    })
}

impl ProjectStore for IndexedDbStore {
    fn load_project(&self, project_slug: &str) -> Fut<Result<Vec<StoredFile>, StoreError>> {
        let transaction = match self.transaction(&[STORE_FILES], IdbTransactionMode::Readonly) {
            Ok(transaction) => transaction,
            Err(error) => return Box::pin(async move { Err(error) }),
        };

        let (result_cell, future) = IdbTransactionFuture::new(&transaction);
        let files_store = match transaction.object_store(STORE_FILES) {
            Ok(store) => store,
            Err(error) => return Box::pin(async move { Err(StoreError::Backend(format!("{error:?}"))) }),
        };

        if let Err(error) = cursors::load_project_cursor(&files_store, project_slug, result_cell) {
            return Box::pin(async move { Err(error) });
        }

        Box::pin(future)
    }

    fn put(
        &self,
        file: StoredFile,
        base_revision: u64,
        manifest: &ProjectManifest,
    ) -> Fut<Result<u64, StoreError>> {
        let transaction = match self.transaction(&[STORE_FILES, STORE_PROJECTS], IdbTransactionMode::Readwrite) {
            Ok(transaction) => transaction,
            Err(error) => return Box::pin(async move { Err(error) }),
        };

        let (result_cell, future) = IdbTransactionFuture::new(&transaction);
        let files_store = match transaction.object_store(STORE_FILES) {
            Ok(store) => store,
            Err(error) => return Box::pin(async move { Err(StoreError::Backend(format!("{error:?}"))) }),
        };
        let projects_store = match transaction.object_store(STORE_PROJECTS) {
            Ok(store) => store,
            Err(error) => return Box::pin(async move { Err(StoreError::Backend(format!("{error:?}"))) }),
        };

        if let Err(error) = save::save_file(
            &files_store,
            &projects_store,
            file,
            base_revision,
            manifest.clone(),
            result_cell,
        ) {
            return Box::pin(async move { Err(error) });
        }

        Box::pin(future)
    }

    fn remove_file(
        &self,
        slug: &str,
        path: &str,
        base_revision: u64,
        manifest: &ProjectManifest,
    ) -> Fut<Result<u64, StoreError>> {
        self.put(
            StoredFile {
                project: slug.to_string(),
                path: path.to_string(),
                bytes: Vec::new(),
                revision: 0,
                bundle_version: manifest.bundle_version.clone(),
                deleted: true,
            },
            base_revision,
            manifest,
        )
    }

    fn replace_project(
        &self,
        project_slug: &str,
        stored_files: Vec<StoredFile>,
        project_manifest: ProjectManifest,
    ) -> Fut<Result<(), StoreError>> {
        let transaction = match self.transaction(&[STORE_FILES, STORE_PROJECTS], IdbTransactionMode::Readwrite) {
            Ok(transaction) => transaction,
            Err(error) => return Box::pin(async move { Err(error) }),
        };

        let (result_cell, future) = IdbTransactionFuture::new(&transaction);
        let files_store = match transaction.object_store(STORE_FILES) {
            Ok(store) => store,
            Err(error) => return Box::pin(async move { Err(StoreError::Backend(format!("{error:?}"))) }),
        };
        let projects_store = match transaction.object_store(STORE_PROJECTS) {
            Ok(store) => store,
            Err(error) => return Box::pin(async move { Err(StoreError::Backend(format!("{error:?}"))) }),
        };

        if let Err(error) = cursors::replace_project_cursor(
            &files_store,
            &projects_store,
            project_slug,
            stored_files,
            project_manifest,
            result_cell,
        ) {
            return Box::pin(async move { Err(error) });
        }

        Box::pin(future)
    }

    fn remove_project(&self, project_slug: &str) -> Fut<Result<(), StoreError>> {
        let transaction = match self.transaction(&[STORE_FILES, STORE_PROJECTS], IdbTransactionMode::Readwrite) {
            Ok(transaction) => transaction,
            Err(error) => return Box::pin(async move { Err(error) }),
        };

        let (result_cell, future) = IdbTransactionFuture::new(&transaction);
        let files_store = match transaction.object_store(STORE_FILES) {
            Ok(store) => store,
            Err(error) => return Box::pin(async move { Err(StoreError::Backend(format!("{error:?}"))) }),
        };
        let projects_store = match transaction.object_store(STORE_PROJECTS) {
            Ok(store) => store,
            Err(error) => return Box::pin(async move { Err(StoreError::Backend(format!("{error:?}"))) }),
        };

        if let Err(error) = removal::remove_project(
            &files_store,
            &projects_store,
            project_slug,
            result_cell,
        ) {
            return Box::pin(async move { Err(error) });
        }

        Box::pin(future)
    }

    fn remove_interrupted_import(&self, project_slug: &str) -> Fut<Result<bool, StoreError>> {
        let transaction = match self.transaction(&[STORE_FILES, STORE_PROJECTS], IdbTransactionMode::Readwrite) {
            Ok(transaction) => transaction,
            Err(error) => return Box::pin(async move { Err(error) }),
        };

        let (result_cell, future) = IdbTransactionFuture::new(&transaction);
        let files_store = match transaction.object_store(STORE_FILES) {
            Ok(store) => store,
            Err(error) => return Box::pin(async move { Err(StoreError::Backend(format!("{error:?}"))) }),
        };
        let projects_store = match transaction.object_store(STORE_PROJECTS) {
            Ok(store) => store,
            Err(error) => return Box::pin(async move { Err(StoreError::Backend(format!("{error:?}"))) }),
        };

        if let Err(error) = removal::remove_interrupted_import(
            &files_store,
            &projects_store,
            project_slug,
            result_cell,
        ) {
            return Box::pin(async move { Err(error) });
        }

        Box::pin(future)
    }

    fn source_snapshot(&self, project_slug: &str) -> Fut<Result<SourceSnapshot, StoreError>> {
        let transaction = match self.transaction(&[STORE_FILES, STORE_PROJECTS], IdbTransactionMode::Readonly) {
            Ok(transaction) => transaction,
            Err(error) => return Box::pin(async move { Err(error) }),
        };

        let (result_cell, future) = IdbTransactionFuture::new(&transaction);
        let files_store = match transaction.object_store(STORE_FILES) {
            Ok(store) => store,
            Err(error) => return Box::pin(async move { Err(StoreError::Backend(format!("{error:?}"))) }),
        };
        let projects_store = match transaction.object_store(STORE_PROJECTS) {
            Ok(store) => store,
            Err(error) => return Box::pin(async move { Err(StoreError::Backend(format!("{error:?}"))) }),
        };

        if let Err(error) = cursors::source_snapshot_cursor(
            &files_store,
            &projects_store,
            project_slug,
            result_cell,
        ) {
            return Box::pin(async move { Err(error) });
        }

        Box::pin(future)
    }

    fn create_project_if_absent(
        &self,
        stored_files: Vec<StoredFile>,
        project_manifest: ProjectManifest,
    ) -> Fut<Result<CreateOutcome, StoreError>> {
        let transaction = match self.transaction(&[STORE_FILES, STORE_PROJECTS], IdbTransactionMode::Readwrite) {
            Ok(transaction) => transaction,
            Err(error) => return Box::pin(async move { Err(error) }),
        };

        let (result_cell, future) = IdbTransactionFuture::new(&transaction);
        let files_store = match transaction.object_store(STORE_FILES) {
            Ok(store) => store,
            Err(error) => return Box::pin(async move { Err(StoreError::Backend(format!("{error:?}"))) }),
        };
        let projects_store = match transaction.object_store(STORE_PROJECTS) {
            Ok(store) => store,
            Err(error) => return Box::pin(async move { Err(StoreError::Backend(format!("{error:?}"))) }),
        };

        if let Err(error) = cursors::create_project_if_absent_cursor(
            &files_store,
            &projects_store,
            stored_files,
            project_manifest,
            result_cell,
        ) {
            return Box::pin(async move { Err(error) });
        }

        Box::pin(future)
    }

    fn update_manifest(
        &self,
        expected: ProjectManifest,
        project_manifest: ProjectManifest,
    ) -> Fut<Result<(), StoreError>> {
        let transaction = match self.transaction(&[STORE_PROJECTS], IdbTransactionMode::Readwrite) {
            Ok(transaction) => transaction,
            Err(error) => return Box::pin(async move { Err(error) }),
        };

        let (result_cell, future) = IdbTransactionFuture::new(&transaction);
        let projects_store = match transaction.object_store(STORE_PROJECTS) {
            Ok(store) => store,
            Err(error) => return Box::pin(async move { Err(StoreError::Backend(format!("{error:?}"))) }),
        };
        if let Err(error) = cursors::update_manifest_cursor(
            &projects_store,
            expected,
            project_manifest,
            result_cell,
        ) {
            return Box::pin(async move { Err(error) });
        }

        Box::pin(future)
    }

    fn manifests(&self) -> Fut<Result<ManifestList, StoreError>> {
        let transaction = match self.transaction(&[STORE_PROJECTS], IdbTransactionMode::Readonly) {
            Ok(transaction) => transaction,
            Err(error) => return Box::pin(async move { Err(error) }),
        };

        let (result_cell, future) = IdbTransactionFuture::new(&transaction);
        let projects_store = match transaction.object_store(STORE_PROJECTS) {
            Ok(store) => store,
            Err(error) => return Box::pin(async move { Err(StoreError::Backend(format!("{error:?}"))) }),
        };

        if let Err(error) = cursors::manifests_cursor(&projects_store, result_cell) {
            return Box::pin(async move { Err(error) });
        }

        Box::pin(future)
    }

    fn sweep_orphans(
        &self,
        known: &[String],
        protected_prefixes: &[String],
    ) -> Fut<Result<(), StoreError>> {
        let transaction = match self.transaction(&[STORE_FILES, STORE_PROJECTS], IdbTransactionMode::Readwrite) {
            Ok(transaction) => transaction,
            Err(error) => return Box::pin(async move { Err(error) }),
        };

        let (result_cell, future) = IdbTransactionFuture::new(&transaction);
        let files_store = match transaction.object_store(STORE_FILES) {
            Ok(store) => store,
            Err(error) => return Box::pin(async move { Err(StoreError::Backend(format!("{error:?}"))) }),
        };
        let projects_store = match transaction.object_store(STORE_PROJECTS) {
            Ok(store) => store,
            Err(error) => return Box::pin(async move { Err(StoreError::Backend(format!("{error:?}"))) }),
        };

        if let Err(error) = sweep::sweep_orphans_cursor(
            &files_store,
            &projects_store,
            known,
            protected_prefixes,
            result_cell,
        ) {
            return Box::pin(async move { Err(error) });
        }

        Box::pin(future)
    }
}
