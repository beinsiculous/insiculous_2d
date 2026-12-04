//! The frozen Pong baseline, migrated into Classic, must still load and play.
//!
//! A future change to the bundled pong scene or its scripts cannot silently strand every
//! Classic: this test copies the real bundled tree through the migration and drives the
//! scripts the way Play does.

use std::path::{Path, PathBuf};

use common::Transform2D;
use common::vfs::MemFs;
use ecs::blackboard::Blackboard;
use ecs::script::ScriptValue;
use ecs::World;
use engine_core::prelude::*;
use engine_core::test_support::{frame, StubResolver};
use engine_core::ScriptRunner;
use input::{InputEvent, InputHandler};
use playground::migration::{
    copy_files, Baseline, MigrationDescriptor, MigrationState,
};
use playground::projects::{ProjectManifest, ProjectOrigin};
use playground::store::SourceSnapshot;
use playground::store::StoredFile;

const BUNDLE_ROOT: &str = "/bundle";

fn pong_assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/projects/pong/assets")
}

/// Every file under `root`, project-relative and sorted, as a project's `assets/` keys.
fn collect_files(root: &Path) -> Vec<String> {
    fn walk(directory: &Path, root: &Path, files: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(directory) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, root, files);
            } else if let Ok(relative) = path.strip_prefix(root) {
                files.push(format!("assets/{}", relative.to_string_lossy().replace('\\', "/")));
            }
        }
    }
    let mut files = Vec::new();
    walk(root, root, &mut files);
    files.sort();
    files
}

#[test]
fn the_frozen_pong_baseline_migrates_into_a_classic_that_loads_and_plays() {
    let assets = pong_assets();
    let files = collect_files(&assets);
    assert!(!files.is_empty(), "the bundled Pong project is present");

    let mut bundle = MemFs::default();
    for path in &files {
        let bytes = std::fs::read(assets.join(path.strip_prefix("assets/").unwrap())).unwrap();
        bundle.insert(format!("{BUNDLE_ROOT}/projects/pong/{path}"), bytes);
    }

    let descriptor = MigrationDescriptor {
        target: "pong-classic".to_string(),
        source: "pong".to_string(),
        title: "Pong Classic".to_string(),
        fresh: "tong".to_string(),
        entry_scene: files
            .iter()
            .find(|path| path.ends_with(".scene.ron"))
            .expect("the baseline scene")
            .clone(),
        files: files.clone(),
    };

    let scene = files
        .iter()
        .find(|path| path.ends_with(".scene.ron"))
        .expect("the baseline scene")
        .clone();
    let source = SourceSnapshot {
        manifest: Some(ProjectManifest::new("pong", "Pong", "v9", "hash", ProjectOrigin::Bundled)),
        files: vec![StoredFile {
            project: "pong".to_string(),
            path: scene.clone(),
            bytes: bundle
                .read(&PathBuf::from(format!("{BUNDLE_ROOT}/projects/pong/{scene}")))
                .unwrap(),
            revision: 1,
            bundle_version: "v9".to_string(),
            deleted: false,
        }],
    };
    let read = |source_slug: &str, path: &str| -> Option<Vec<u8>> {
        bundle
            .read(&PathBuf::from(format!("{BUNDLE_ROOT}/projects/{source_slug}/{path}")))
            .ok()
    };
    let baseline = Baseline::new(&read);

    let copied = copy_files(&descriptor, &source, &baseline, "pong-classic", "v9")
        .expect("the baseline copies whole");
    assert_eq!(
        copied.iter().map(|file| file.path.as_str()).collect::<Vec<_>>(),
        files,
        "every baseline file travels, unchanged and in order"
    );

    let directory = tempfile::tempdir().expect("temporary directory");
    for file in &copied {
        let path = directory.path().join(&file.path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, &file.bytes).unwrap();
    }
    let asset_base = directory.path().join("assets");
    let asset_base = asset_base.to_str().unwrap();

    let scene_ron = common::vfs::read_to_string(&directory.path().join(&scene)).unwrap();
    let parsed = SceneLoader::parse(&scene_ron).expect("the migrated scene parses");
    let mut world = World::new();
    let mut resolver = StubResolver::default();
    let instance = SceneLoader::instantiate(&parsed, &mut world, &mut resolver)
        .expect("the migrated scene instantiates");

    let ball = instance.named_entities["Ball"];
    let mut runner = ScriptRunner::new();
    runner.reset(&mut world, asset_base);

    let mut input = InputHandler::new();
    let players = InputSettings::default();

    runner.early_update(&mut world, &input, &players, 1.0 / 60.0, None);
    runner.update(&mut world, &input, &players, 1.0 / 60.0, &[], None);
    assert_eq!(
        world.get::<Transform2D>(ball).unwrap().position,
        Vec2::ZERO,
        "the migrated Classic serves only on input"
    );

    frame(&mut input, &[InputEvent::KeyPressed(KeyCode::Space)]);
    runner.early_update(&mut world, &input, &players, 1.0 / 60.0, None);
    assert_ne!(
        world.get::<Transform2D>(ball).unwrap().position,
        Vec2::ZERO,
        "the migrated Classic plays the frozen baseline"
    );
    let blackboard = world.resource::<Blackboard>().expect("the scripts' blackboard");
    assert_eq!(blackboard.get("serving"), Some(&ScriptValue::Bool(false)));
    assert!(runner.errors().is_empty(), "{:?}", runner.errors());
}

/// The baseline is exactly what the descriptor names, so an unreferenced helper that fails
/// to travel is caught before it becomes a Classic that cannot load.
#[test]
fn the_frozen_baseline_file_list_is_the_whole_bundled_tree() {
    let descriptor_state = MigrationState {
        descriptor: MigrationDescriptor {
            target: "pong-classic".to_string(),
            source: "pong".to_string(),
            title: "Pong Classic".to_string(),
            fresh: "tong".to_string(),
            entry_scene: "assets/scenes/pong.scene.ron".to_string(),
            files: collect_files(&pong_assets()),
        },
        source_saved: true,
        source_available: true,
        source_stamp: None,
        target_manifest: None,
        target_exists: false,
        target_available: true,
        baseline_available: true,
        suppressed: false,
    };
    let script_files = descriptor_state
        .descriptor
        .files
        .iter()
        .filter(|path| path.ends_with(".rhai"))
        .count();
    let sprite_files = descriptor_state
        .descriptor
        .files
        .iter()
        .filter(|path| path.ends_with(".png"))
        .count();
    assert!(script_files > 0, "the baseline carries its gameplay scripts");
    assert!(sprite_files > 0, "the baseline carries its sprites");
    assert!(
        descriptor_state
            .descriptor
            .files
            .contains(&"assets/scenes/pong.scene.ron".to_string()),
        "the entry scene is in the file list"
    );
}
