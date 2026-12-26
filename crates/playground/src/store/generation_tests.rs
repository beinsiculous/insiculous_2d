//! The generation fence, over every store: a page that booted before an import, a reset or
//! a creation saves nothing into what followed it.

use crate::projects::{ProjectManifest, ProjectOrigin};
use crate::store::{CreateOutcome, ProjectStore, StoreError, StoredFile};

fn saved(slug: &str, path: &str, bytes: &[u8]) -> StoredFile {
    StoredFile {
        project: slug.to_string(),
        path: path.to_string(),
        bytes: bytes.to_vec(),
        revision: 0,
        bundle_version: "v1".to_string(),
        deleted: false,
    }
}

fn bundled(slug: &str) -> ProjectManifest {
    ProjectManifest::new(slug, slug, "v1", "", ProjectOrigin::Bundled)
}

/// The manifest a page booting now saves with.
async fn booted(store: &dyn ProjectStore, slug: &str) -> ProjectManifest {
    let list = store.manifests().await.expect("manifests read");
    let stored = list.manifests.iter().find(|manifest| manifest.slug == slug);
    let removed = list.removed.iter().find(|record| record.slug == slug);
    let mut manifest = stored.cloned().unwrap_or_else(|| bundled(slug));
    manifest.generation = stored.or(removed).map_or(0, |record| record.generation);
    manifest
}

async fn assert_fenced(store: &dyn ProjectStore, page: &ProjectManifest, stored: u64) {
    let before = store.source_snapshot(&page.slug).await.expect("snapshot");
    let refusal = Err(StoreError::StaleGeneration { stored, held: page.generation });
    assert_eq!(store.put(saved(&page.slug, "new.rhai", b"stale"), 0, page).await, refusal, "a file created anew");
    assert_eq!(store.put(saved(&page.slug, "main.ron", b"stale"), 1, page).await, refusal, "a file it loaded");
    assert_eq!(store.remove_file(&page.slug, "main.ron", 1, page).await, refusal, "a removal");
    assert_eq!(store.source_snapshot(&page.slug).await.expect("snapshot"), before, "nothing was written");
}

pub async fn run_generation_contract(store: &dyn ProjectStore) {
    // Two pages open the bundled project, and the first saves it into being.
    let first = booted(store, "fenced").await;
    assert_eq!(store.put(saved("fenced", "main.ron", b"one"), 0, &first).await, Ok(1));
    assert_eq!(store.put(saved("fenced", "second.ron", b"two"), 0, &first).await, Ok(1), "its own save fences nobody");

    // An import: the page before it is refused, a page booted after it saves.
    let import = || vec![saved("fenced", "main.ron", b"imported")];
    store.replace_project("fenced", import(), bundled("fenced")).await.expect("import");
    assert_fenced(store, &first, 1).await;
    let after_import = booted(store, "fenced").await;
    assert_eq!(store.put(saved("fenced", "new.rhai", b"new"), 0, &after_import).await, Ok(1));

    // A reset, then another import: no file record is left to stamp above, and the page
    // from the first import is refused at each step.
    store.remove_project("fenced").await.expect("reset");
    let list = store.manifests().await.expect("manifests read");
    assert!(list.manifests.iter().all(|manifest| manifest.slug != "fenced"), "a removed project is not listed");
    assert_eq!(store.source_snapshot("fenced").await.expect("snapshot").manifest, None);
    assert_fenced(store, &after_import, 2).await;
    let after_reset = booted(store, "fenced").await;
    store.replace_project("fenced", import(), bundled("fenced")).await.expect("second import");
    assert_eq!(store.load_project("fenced").await.expect("load")[0].revision, 1, "the revision started over");
    assert_fenced(store, &after_import, 3).await;
    assert_fenced(store, &after_reset, 3).await;

    // An import with no files leaves no record either.
    let before_empty = booted(store, "fenced").await;
    store.replace_project("fenced", Vec::new(), bundled("fenced")).await.expect("empty import");
    assert_fenced(store, &before_empty, 4).await;

    // A reset project is saved into being again by a page that booted after the reset.
    store.remove_project("fenced").await.expect("reset");
    let revived = booted(store, "fenced").await;
    assert_eq!(store.put(saved("fenced", "main.ron", b"again"), 0, &revived).await, Ok(1));
    let manifest = store.source_snapshot("fenced").await.expect("snapshot").manifest.expect("a project again");
    assert_eq!((manifest.generation, manifest.origin), (5, ProjectOrigin::Saved));

    // A creation at a removed slug follows the removal too.
    store.remove_project("fenced").await.expect("reset");
    let before_creation = booted(store, "fenced").await;
    let created = store.create_project_if_absent(import(), bundled("fenced")).await;
    assert_eq!(created, Ok(CreateOutcome::Created));
    assert_fenced(store, &before_creation, 7).await;
    assert_eq!(
        store.create_project_if_absent(import(), bundled("fenced")).await,
        Ok(CreateOutcome::AlreadyExists)
    );

    // The interrupted-import removal leaves a project with a record alone.
    assert_eq!(store.remove_interrupted_import("fenced").await, Ok(false));
    assert_eq!(store.load_project("fenced").await.expect("load").len(), 1);
    assert_eq!(store.remove_interrupted_import("never-stored").await, Ok(true));
}

#[cfg(test)]
mod native {
    use super::*;
    use crate::migration::Baseline;
    use crate::store::boot::{plan_boot, BootPlan};
    use crate::store::memory::MemoryStore;

    #[test]
    fn a_page_from_before_an_import_a_reset_or_a_creation_saves_nothing_into_the_memory_store() {
        pollster::block_on(run_generation_contract(&MemoryStore::new()));
    }

    #[test]
    fn a_page_from_before_an_import_a_reset_or_a_creation_saves_nothing_into_the_directory_store() {
        let (_directory, store) = crate::persist::tests::temp_directory_store();
        pollster::block_on(run_generation_contract(&store));
    }

    fn boot(store: &MemoryStore, slug: &str) -> BootPlan {
        let read = |_: &str, _: &str| None;
        let baseline = Baseline::new(&read);
        let bundle = [bundled("pong")];
        pollster::block_on(plan_boot(store, &bundle, Some(slug), &[], &baseline, "v1")).expect("the boot plans")
    }

    fn open_slug(store: &MemoryStore, slug: &str) -> crate::store::boot::OpenedProject {
        match boot(store, slug) {
            BootPlan::Open(opened) => *opened,
            other => panic!("the boot opens {slug}: {other:?}"),
        }
    }

    fn open(store: &MemoryStore) -> crate::store::boot::OpenedProject {
        open_slug(store, "pong")
    }

    #[test]
    fn an_imported_project_an_older_release_saves_after_its_reset_is_opened_and_listed() {
        let store = MemoryStore::new();
        pollster::block_on(async {
            let files = vec![saved("mine", "main.ron", b"imported")];
            store.replace_project("mine", files, bundled("mine")).await.unwrap();
            store.remove_project("mine").await.unwrap();
        });
        assert!(
            matches!(boot(&store, "mine"), BootPlan::Redirect(slug) if slug == "pong"),
            "with no files a removed project is unknown"
        );
        store.write_file_alone(saved("mine", "main.ron", b"older release"));

        let opened = open_slug(&store, "mine");

        assert_eq!(opened.stored_files[0].bytes, b"older release");
        assert!(opened.stored_manifests.iter().any(|manifest| manifest.slug == "mine"), "the picker lists it");
        let mut manifest = opened.stored_manifest.expect("a manifest to save with");
        manifest.generation = opened.generation;
        let revision = pollster::block_on(store.put(saved("mine", "new.rhai", b"new"), 0, &manifest));
        assert_eq!(revision, Ok(1));
        assert!(!pollster::block_on(store.manifests()).unwrap().manifests.is_empty(), "a project again");
    }

    #[test]
    fn a_reset_that_cannot_remove_the_files_still_fences_the_pages_before_it() {
        let (_directory, store) = crate::persist::tests::temp_directory_store();
        pollster::block_on(async {
            store.put(saved("mine", "main.ron", b"one"), 0, &bundled("mine")).await.unwrap();
            // A plain file where the records' folder was cannot be removed as a folder.
            let files = store.project_directory("mine").join("files");
            std::fs::remove_dir_all(&files).unwrap();
            std::fs::write(&files, b"in the way").unwrap();
            assert!(store.remove_project("mine").await.is_err());
            let stale = store.put(saved("mine", "new.rhai", b"stale"), 0, &bundled("mine")).await;
            assert_eq!(stale, Err(StoreError::StaleGeneration { stored: 1, held: 0 }));
        });
    }

    #[test]
    fn a_first_save_landing_between_the_boots_reads_is_opened_and_not_removed() {
        let store = MemoryStore::new();
        store.save_after_manifest_read(saved("pong", "main.ron", b"first save"), bundled("pong"));

        let opened = open(&store);

        assert_eq!(opened.stored_files.len(), 1, "the other page's save is opened");
        assert!(opened.stored_manifest.is_some());
        assert_eq!(pollster::block_on(store.load_project("pong")).unwrap().len(), 1, "and still stored");
    }

    #[test]
    fn a_boot_after_a_reset_opens_the_bundle_and_saves_at_the_resets_generation() {
        let store = MemoryStore::new();
        pollster::block_on(async {
            store.put(saved("pong", "main.ron", b"edited"), 0, &bundled("pong")).await.unwrap();
            store.remove_project("pong").await.unwrap();
        });

        let opened = open(&store);

        assert!(opened.stored_manifest.is_none() && opened.stored_files.is_empty());
        assert!(opened.stored_manifests.is_empty(), "the picker lists no removed project");
        assert_eq!(opened.generation, 1);
    }

    /// A page of a release that carries no generation takes a removal record for the
    /// project's manifest and writes its file beside it.
    #[test]
    fn a_file_saved_beside_a_removal_record_is_opened_and_not_removed() {
        let store = MemoryStore::new();
        pollster::block_on(async {
            store.put(saved("pong", "main.ron", b"edited"), 0, &bundled("pong")).await.unwrap();
            store.remove_project("pong").await.unwrap();
        });
        store.write_file_alone(saved("pong", "main.ron", b"older release"));

        assert_eq!(open(&store).stored_files[0].bytes, b"older release");
        assert_eq!(pollster::block_on(store.load_project("pong")).unwrap().len(), 1);
    }
}
