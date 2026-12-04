//! The migration rules over real store backends and an in-memory bundle baseline.

use std::path::PathBuf;

use common::vfs::MemFs;

use super::*;
use crate::projects::{ProjectCompatibility, ProjectManifest, ProjectOrigin};
use crate::store::memory::MemoryStore;
use crate::store::{ProjectStore, SourceSnapshot, StoredFile};

const SCENE: &str = "assets/scenes/pong.scene.ron";
const PADDLE_SCRIPT: &str = "assets/scripts/paddle.rhai";
const BALL_SPRITE: &str = "assets/sprites/ball_8px.png";
const PADDLE_SPRITE: &str = "assets/sprites/paddle_16px.png";
const BUNDLE_ROOT: &str = "/bundle";

fn descriptor() -> MigrationDescriptor {
    MigrationDescriptor {
        target: "pong-classic".to_string(),
        source: "pong".to_string(),
        title: "Pong Classic".to_string(),
        fresh: "tong".to_string(),
        entry_scene: SCENE.to_string(),
        files: vec![
            BALL_SPRITE.to_string(),
            PADDLE_SCRIPT.to_string(),
            PADDLE_SPRITE.to_string(),
            SCENE.to_string(),
        ],
    }
}

fn baseline_files() -> MemFs {
    let mut files = MemFs::default();
    insert_bundle_file(
        &mut files,
        "assets/scenes/pong.scene.ron",
        b"SceneData(name: \"pong\", entities: [])",
    );
    insert_bundle_file(
        &mut files,
        "assets/scripts/paddle.rhai",
        b"fn update(me, view, params, cmd, dt) {}",
    );
    insert_bundle_file(&mut files, "assets/sprites/ball_8px.png", b"bundle ball");
    insert_bundle_file(&mut files, "assets/sprites/paddle_16px.png", b"bundle paddle");
    files
}

/// The keys the wasm boot's VFS holds: `{root}/projects/{source}/{path}`.
fn insert_bundle_file(files: &mut MemFs, path: &str, bytes: &[u8]) {
    files.insert(format!("{BUNDLE_ROOT}/projects/pong/{path}"), bytes.to_vec());
}

/// A reader over one source project in `files`, keyed as the wasm boot's VFS keys are.
fn baseline_reader<'a>(
    files: &'a MemFs,
    root: &'a str,
) -> impl Fn(&str, &str) -> Option<Vec<u8>> + 'a {
    move |source, path| {
        files
            .read(&PathBuf::from(format!("{root}/projects/{source}/{path}")))
            .ok()
    }
}

fn source_manifest() -> ProjectManifest {
    ProjectManifest::new("pong", "Pong", "v9", "hash", ProjectOrigin::Bundled)
}

fn bundled() -> Vec<ProjectManifest> {
    vec![
        ProjectManifest::new("examples", "Examples", "v9", "h1", ProjectOrigin::Bundled),
        source_manifest(),
        ProjectManifest::new("tong", "Tong", "v9", "h2", ProjectOrigin::Bundled),
    ]
}

fn stored(path: &str, bytes: &str, revision: u64, deleted: bool) -> StoredFile {
    StoredFile {
        project: "pong".to_string(),
        path: path.to_string(),
        bytes: bytes.as_bytes().to_vec(),
        revision,
        bundle_version: "v9".to_string(),
        deleted,
    }
}

fn save_source(store: &MemoryStore, files: Vec<StoredFile>) {
    pollster::block_on(async {
        for file in files {
            store
                .put(file, 0, &source_manifest())
                .await
                .expect("source saved");
        }
    });
}

fn source_after_edit() -> Vec<StoredFile> {
    vec![
        stored(
            SCENE,
            "saved scene naming images/ball_8px.png and images/paddle_16px.png",
            0,
            false,
        ),
        stored(PADDLE_SCRIPT, "saved paddle", 0, false),
        stored(BALL_SPRITE, "", 0, true),
    ]
}

fn files_of(snapshot: &SourceSnapshot) -> Vec<String> {
    snapshot.files.iter().map(|file| file.path.clone()).collect()
}

fn occupy(store: &MemoryStore, slug: &str) {
    pollster::block_on(store.put(
        StoredFile {
            project: slug.to_string(),
            path: SCENE.to_string(),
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

mod boot;
mod copy;
mod laydown;
mod picker;
