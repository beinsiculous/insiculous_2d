//! Two read-only questions the page asks around moving the editor to its own window:
//! whether this page's edits outlive it, and which project an archive would import as.
//! Neither changes anything.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

#[cfg(any(target_arch = "wasm32", test))]
use crate::migration::MigrationDescriptor;
#[cfg(any(target_arch = "wasm32", test))]
use crate::projects::ProjectManifest;
#[cfg(any(target_arch = "wasm32", test))]
use crate::store::ProjectStore;

/// The slug an archive imports as, through the importer's whole validation and the same
/// asynchronous destination selection the import itself uses: an archive the import would
/// refuse has no slug to fence, and the refusal is the import's own.
#[cfg(any(target_arch = "wasm32", test))]
async fn archive_slug(
    bytes: &[u8],
    bundle_version: &str,
    store: &dyn ProjectStore,
    bundled: &[ProjectManifest],
    descriptors: &[MigrationDescriptor],
) -> Result<String, String> {
    let (manifest, _) = crate::archive::import_project(bytes, bundle_version)
        .map_err(|error| error.to_string())?;
    crate::migration::archive_destination(store, &manifest.slug, bundled, descriptors).await
}

/// Whether the store the engine chose at boot keeps edits past this page. False for a
/// page that fell back to memory, whose only copy of its edits would go with it.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn playground_storage_persists() -> bool {
    crate::web_entry::storage_persists()
}

/// The project an archive would import as, read before anything is written, so the page
/// can take that project's lock first. The selection reads the store, so the page awaits
/// it; the importer uses the same selection.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn playground_archive_slug(bytes: Vec<u8>) -> js_sys::Promise {
    wasm_bindgen_futures::future_to_promise(async move {
        let store = crate::web_entry::active_store()
            .ok_or_else(|| JsValue::from_str("no active project store"))?;
        let slug = archive_slug(
            &bytes,
            crate::web_entry::BUNDLE_VERSION,
            store.as_ref(),
            &crate::web_entry::bundled_manifests(),
            &crate::web_entry::migrations(),
        )
        .await
        .map_err(|error| JsValue::from_str(&error))?;
        Ok(JsValue::from_str(&slug))
    })
}

#[cfg(test)]
mod tests {
    use super::archive_slug;
    use crate::migration::MigrationDescriptor;
    use crate::projects::{ProjectManifest, ProjectOrigin};
    use crate::store::memory::MemoryStore;
    use crate::store::{ProjectStore, StoredFile};

    fn descriptors() -> Vec<MigrationDescriptor> {
        vec![MigrationDescriptor {
            target: "pong-classic".to_string(),
            source: "pong".to_string(),
            title: "Pong Classic".to_string(),
            fresh: "tong".to_string(),
            entry_scene: "assets/scenes/main.scene.ron".to_string(),
            files: vec!["assets/scenes/main.scene.ron".to_string()],
        }]
    }

    fn bundled() -> Vec<ProjectManifest> {
        vec![
            ProjectManifest::new("pong", "Pong", "v9", "", ProjectOrigin::Bundled),
            ProjectManifest::new("tong", "Tong", "v9", "", ProjectOrigin::Bundled),
        ]
    }

    fn pong_archive() -> Vec<u8> {
        let directory = tempfile::tempdir().expect("temporary directory");
        common::vfs::write(
            &directory.path().join("assets/scenes/main.scene.ron"),
            b"SceneData(name: \"x\")",
        )
        .expect("scene written");
        let manifest = ProjectManifest::new("pong", "Pong", "v6", "", ProjectOrigin::Bundled);
        crate::archive::export_project(directory.path(), &manifest).expect("exported")
    }

    fn occupy(store: &MemoryStore, slug: &str) {
        pollster::block_on(store.put(
            StoredFile {
                project: slug.to_string(),
                path: "assets/scenes/main.scene.ron".to_string(),
                bytes: b"an occupant".to_vec(),
                revision: 0,
                bundle_version: "v9".to_string(),
                deleted: false,
            },
            0,
            &ProjectManifest::new(slug, slug, "v9", "", ProjectOrigin::Saved),
        ))
        .expect("occupied");
    }

    #[test]
    fn an_exported_archive_names_its_slug_and_a_refused_one_names_the_refusal() {
        let directory = tempfile::tempdir().expect("temporary directory");
        common::vfs::write(&directory.path().join("assets/scenes/main.scene.ron"), b"SceneData(name: \"x\")")
            .expect("scene written");
        let manifest = ProjectManifest::new("my-game", "My Game", "v6", "", ProjectOrigin::Imported);
        let archive = crate::archive::export_project(directory.path(), &manifest).expect("exported");
        let store = MemoryStore::new();

        assert_eq!(
            pollster::block_on(archive_slug(&archive, "v6", &store, &[], &[])),
            Ok("my-game".to_string())
        );
        assert!(
            pollster::block_on(archive_slug(b"not a zip", "v6", &store, &[], &[])).is_err(),
            "an archive the import refuses names no project"
        );
    }

    #[test]
    fn the_fenced_slug_is_the_exact_destination_the_import_uses() {
        let store = MemoryStore::new();
        occupy(&store, "pong-classic");
        let bundled = bundled();
        let descriptors = descriptors();
        let archive = pong_archive();

        let fenced =
            pollster::block_on(archive_slug(&archive, "v9", &store, &bundled, &descriptors)).unwrap();
        assert_eq!(fenced, "pong-recovered", "an existing Classic is never overwritten");
        assert_eq!(
            fenced,
            pollster::block_on(crate::migration::archive_destination(
                &store,
                "pong",
                &bundled,
                &descriptors
            ))
            .unwrap(),
            "the page's lock names the very slug the import writes"
        );
    }

    #[test]
    fn a_manifest_less_occupant_is_taken_not_selected_again() {
        let store = MemoryStore::new();
        occupy(&store, "pong-classic");
        store.lose_manifest("pong-classic");
        occupy(&store, "pong-recovered");
        store.lose_manifest("pong-recovered");

        assert_eq!(
            pollster::block_on(archive_slug(&pong_archive(), "v9", &store, &bundled(), &descriptors())),
            Ok("pong-recovered-2".to_string()),
            "a file/tombstone-only occupant is occupied"
        );
    }
}
