//! Playground crate: web entry, IndexedDB project store, and bridge for the editor in the browser.

pub mod archive;
pub mod bridge;
pub mod legacy_paths;
pub mod migration;
pub mod persist;
pub mod preview;
pub mod projects;
pub mod store;
pub mod upload;

#[cfg(target_arch = "wasm32")]
pub mod preview_entry;
#[cfg(target_arch = "wasm32")]
pub mod web_entry;
