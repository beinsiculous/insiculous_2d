//! Persistence seam for player saves (achievements, input bindings, high
//! scores): read/write string documents by slot. The roadmap-H6 store.
//!
//! A **slot** is a filesystem path natively and a localStorage key on
//! `wasm32-unknown-unknown` — `GameConfig`'s save-path strings flow through
//! unchanged, so native builds keep their JSON files byte-identical while web
//! builds persist the same JSON under keys like
//! `beinsiculous.games.tong.achievements` (see `docs/WEB_SAVES.md` for the
//! site contract).
//!
//! Semantics shared by both targets:
//! - [`read`] returns `Ok(None)` for an absent slot (missing file / no such
//!   key) — absence is not an error.
//! - [`write`] is atomic natively (tmp file + rename, parents created); on
//!   the web each successful localStorage write also dispatches a
//!   [`SAVE_EVENT`] `CustomEvent` on `window` so the hosting page can react
//!   (same-tab writes never fire the browser's own `storage` event).
//! - When localStorage is unavailable (private browsing, storage blocked),
//!   the web backend warns once and degrades to an in-memory [`MemoryStore`] —
//!   session-local persistence, no events.
//!
//! Errors are `std::io::Error` on every target (browser failures such as
//! quota map via `io::Error::other`), so callers keep their existing
//! `Io`-variant error enums. Slots are `Path`s: native IO uses them as-is
//! (arbitrary OS paths work); the wasm backend renders them to the string
//! key with `to_string_lossy` (lossless — the contract keys are ASCII).

mod json_slot;

pub use json_slot::{unix_seconds, JsonSaveSlot, MergeOnLoad, SaveError};

use std::collections::HashMap;
use std::io;
use std::path::Path;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(not(target_arch = "wasm32"))]
static NEXT_TEMP_NONCE: AtomicU64 = AtomicU64::new(0);

/// Name of the `CustomEvent` dispatched on `window` after every successful
/// localStorage persist (wasm only). `event.detail` is the storage key.
pub const SAVE_EVENT: &str = "insiculous-save";

/// Whether writes through this store currently reach durable storage (filesystem
/// natively, browser `localStorage` on wasm) rather than the session-only
/// in-memory fallback.
#[must_use]
pub fn is_durable() -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        true
    }
    #[cfg(target_arch = "wasm32")]
    {
        BACKEND.with(|backend| matches!(&*backend.borrow(), WebBackend::Local(_)))
    }
}

/// Run `action` while holding an exclusive non-blocking advisory lock on
/// `<slot>.lock` (native) so overlapping cross-process read-validate-merge-write
/// transactions serialize cleanly without ever stalling the caller's frame loop.
///
/// Returns `io::ErrorKind::WouldBlock` when another writer currently holds the
/// lock. On `wasm32`, `localStorage` is synchronous on the single-threaded JS
/// event loop with no synchronous cross-tab lock, so `action` runs directly.
pub fn with_slot_lock<T, E>(
    slot: &Path,
    action: impl FnOnce() -> Result<T, E>,
) -> Result<T, E>
where
    E: From<io::Error>,
{
    #[cfg(not(target_arch = "wasm32"))]
    {
        let lock_file = try_lock_slot_file(slot)?;
        let result = action();
        drop(lock_file);
        result
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = slot;
        action()
    }
}

/// Like [`with_slot_lock`], retrying briefly up to `max_wait` on contention so
/// a clean shutdown flush can wait out a momentary concurrent write without
/// hanging indefinitely on a stalled peer process.
pub fn with_slot_lock_bounded<T, E>(
    slot: &Path,
    max_wait: std::time::Duration,
    action: impl FnOnce() -> Result<T, E>,
) -> Result<T, E>
where
    E: From<io::Error>,
{
    #[cfg(not(target_arch = "wasm32"))]
    {
        let deadline = std::time::Instant::now() + max_wait;
        let lock_file = loop {
            match try_lock_slot_file(slot) {
                Ok(file) => break file,
                Err(error)
                    if error.kind() == io::ErrorKind::WouldBlock
                        && std::time::Instant::now() < deadline =>
                {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                Err(error) => return Err(E::from(error)),
            }
        };
        let result = action();
        drop(lock_file);
        result
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (slot, max_wait);
        action()
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn ensure_parent_dir(slot: &Path) -> io::Result<()> {
    if let Some(parent) = slot.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn try_lock_slot_file(slot: &Path) -> io::Result<std::fs::File> {
    ensure_parent_dir(slot)?;
    let mut lock_name = slot.as_os_str().to_os_string();
    lock_name.push(".lock");
    let lock_path = std::path::PathBuf::from(lock_name);
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&lock_path)?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(std::fs::TryLockError::WouldBlock) => {
            Err(io::Error::new(io::ErrorKind::WouldBlock, "slot lock is busy"))
        }
        Err(std::fs::TryLockError::Error(error)) => Err(error),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn create_unique_temp_file(slot: &Path) -> io::Result<(std::path::PathBuf, std::fs::File)> {
    let process_id = std::process::id();
    for _ in 0..64 {
        let nonce = NEXT_TEMP_NONCE.fetch_add(1, Ordering::Relaxed);
        let mut temp_name = slot.as_os_str().to_os_string();
        temp_name.push(format!(".{process_id}.{nonce}.tmp"));
        let temp_path = std::path::PathBuf::from(temp_name);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
        {
            Ok(file) => return Ok((temp_path, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not allocate a unique temporary save file",
    ))
}

/// Read a slot's contents. `Ok(None)` means the slot doesn't exist.
pub fn read(slot: &Path) -> io::Result<Option<String>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        match std::fs::read_to_string(slot) {
            Ok(contents) => Ok(Some(contents)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        let key = slot.to_string_lossy();
        BACKEND.with(|b| match &*b.borrow() {
            WebBackend::Local(storage) => storage
                .get_item(&key)
                .map_err(|e| io::Error::other(format!("localStorage read failed: {e:?}"))),
            WebBackend::Mem(mem) => Ok(mem.read(&key)),
        })
    }
}

/// Write a slot's contents, replacing any previous value.
///
/// Native: parent directories are created, and the write is atomic — contents
/// go to an exclusively created, process-unique sibling `.tmp` file first, then
/// rename over the target (a failed write or rename removes only that writer's
/// temp file and reports the error). Consequences: the save *directory* must be
/// writable, and a symlinked slot becomes a regular file after the first save.
pub fn write(slot: &Path, contents: &str) -> io::Result<()> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::io::Write as _;
        ensure_parent_dir(slot)?;
        let (temp_path, mut temp_file) = create_unique_temp_file(slot)?;
        if let Err(error) = temp_file.write_all(contents.as_bytes()).and_then(|()| temp_file.flush()) {
            drop(temp_file);
            let _ = std::fs::remove_file(&temp_path);
            return Err(error);
        }
        drop(temp_file);
        std::fs::rename(&temp_path, slot).inspect_err(|_| {
            let _ = std::fs::remove_file(&temp_path);
        })
    }
    #[cfg(target_arch = "wasm32")]
    {
        let key = slot.to_string_lossy();
        BACKEND.with(|b| match &mut *b.borrow_mut() {
            WebBackend::Local(storage) => {
                storage
                    .set_item(&key, contents)
                    .map_err(|e| io::Error::other(format!("localStorage write failed: {e:?}")))?;
                dispatch_save_event(&key);
                Ok(())
            }
            WebBackend::Mem(mem) => {
                mem.write(&key, contents);
                Ok(())
            }
        })
    }
}

#[cfg(target_arch = "wasm32")]
enum WebBackend {
    /// Real browser localStorage — writes persist and fire [`SAVE_EVENT`].
    Local(web_sys::Storage),
    /// Fallback when storage is unavailable — session-local, no events.
    Mem(MemoryStore),
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static BACKEND: std::cell::RefCell<WebBackend> = std::cell::RefCell::new(pick_backend());
}

#[cfg(target_arch = "wasm32")]
fn pick_backend() -> WebBackend {
    match web_sys::window().map(|w| w.local_storage()) {
        Some(Ok(Some(storage))) => WebBackend::Local(storage),
        _ => {
            log::warn!(
                "localStorage unavailable (private browsing or storage blocked) — \
                 saves are in-memory for this session"
            );
            WebBackend::Mem(MemoryStore::default())
        }
    }
}

/// Fire the [`SAVE_EVENT`] `CustomEvent` on `window` with the storage key as
/// `detail`. Best-effort: the persist already succeeded, so a missing window
/// or a dispatch failure is a silent no-op (same posture as
/// `web::set_boot_status`).
#[cfg(target_arch = "wasm32")]
fn dispatch_save_event(key: &str) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let init = web_sys::CustomEventInit::new();
    init.set_detail(&wasm_bindgen::JsValue::from_str(key));
    if let Ok(event) = web_sys::CustomEvent::new_with_event_init_dict(SAVE_EVENT, &init) {
        let _ = window.dispatch_event(&event);
    }
}

/// The in-memory backend the web falls back to when localStorage is
/// unavailable. Compiled (and unit tested) on every target so its exact
/// semantics are covered by the native suite, mirroring `common::vfs::MemFs`.
#[derive(Default)]
pub struct MemoryStore {
    map: HashMap<String, String>,
}

impl MemoryStore {
    /// The stored value for `slot`, if any.
    pub fn read(&self, slot: &str) -> Option<String> {
        self.map.get(slot).cloned()
    }

    /// Store `contents` under `slot`, replacing any previous value.
    pub fn write(&mut self, slot: &str, contents: &str) {
        self.map.insert(slot.to_string(), contents.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_write_then_read_round_trips_and_leaves_no_temp_file() -> Result<(), std::io::Error> {
        let dir = tempfile::tempdir()?;
        // Parent directories are created on demand (`saves/` on first run).
        let slot = dir.path().join("deep/nested/save.json");
        assert_eq!(read(&slot)?, None, "a missing slot reads as None, not an error");

        write(&slot, "{\"a\":1}")?;

        assert_eq!(read(&slot)?.as_deref(), Some("{\"a\":1}"));
        let leftover_temps = std::fs::read_dir(slot.parent().expect("parent dir"))?
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
            .count();
        assert_eq!(leftover_temps, 0, "temp file must be renamed away");

        write(&slot, "new")?;
        assert_eq!(read(&slot)?.as_deref(), Some("new"), "a write replaces the previous contents");
        assert!(is_durable(), "native save_store is durable");
        Ok(())
    }

    #[test]
    fn test_with_slot_lock_returns_would_block_under_contention_and_serializes_transactions() -> Result<(), std::io::Error> {
        let dir = tempfile::tempdir()?;
        let slot = dir.path().join("shared_settings.json");

        with_slot_lock(&slot, || -> Result<(), io::Error> {
            let second = with_slot_lock(&slot, || -> Result<(), io::Error> { Ok(()) });
            assert_eq!(
                second.expect_err("second writer must not block").kind(),
                io::ErrorKind::WouldBlock
            );
            Ok(())
        })?;

        // Overlapping multi-thread read-merge-write transactions serialize via bounded lock.
        write(&slot, r#"{"a":0,"b":0}"#)?;
        std::thread::scope(|scope| {
            let slot_a = &slot;
            let slot_b = &slot;
            let handle_a = scope.spawn(move || {
                for _ in 0..20 {
                    with_slot_lock_bounded(slot_a, std::time::Duration::from_secs(2), || -> Result<(), io::Error> {
                        let raw = read(slot_a)?.unwrap_or_default();
                        let mut value: serde_json::Value = serde_json::from_str(&raw)
                            .map_err(io::Error::other)?;
                        let next = value["a"].as_u64().unwrap_or(0) + 1;
                        value["a"] = serde_json::json!(next);
                        write(slot_a, &value.to_string())
                    })
                    .expect("thread A transaction");
                }
            });
            let handle_b = scope.spawn(move || {
                for _ in 0..20 {
                    with_slot_lock_bounded(slot_b, std::time::Duration::from_secs(2), || -> Result<(), io::Error> {
                        let raw = read(slot_b)?.unwrap_or_default();
                        let mut value: serde_json::Value = serde_json::from_str(&raw)
                            .map_err(io::Error::other)?;
                        let next = value["b"].as_u64().unwrap_or(0) + 1;
                        value["b"] = serde_json::json!(next);
                        write(slot_b, &value.to_string())
                    })
                    .expect("thread B transaction");
                }
            });
            handle_a.join().expect("join A");
            handle_b.join().expect("join B");
        });

        let final_raw = read(&slot)?.expect("slot exists");
        let final_value: serde_json::Value = serde_json::from_str(&final_raw).expect("valid json");
        assert_eq!(final_value["a"].as_u64(), Some(20));
        assert_eq!(final_value["b"].as_u64(), Some(20));
        Ok(())
    }

    #[test]
    fn test_memory_store_matches_slot_semantics() {
        let mut store = MemoryStore::default();
        assert_eq!(store.read("k"), None, "absent slot reads as None");
        store.write("k", "v1");
        assert_eq!(store.read("k").as_deref(), Some("v1"));
        store.write("k", "v2");
        assert_eq!(store.read("k").as_deref(), Some("v2"), "write replaces");
    }
}
