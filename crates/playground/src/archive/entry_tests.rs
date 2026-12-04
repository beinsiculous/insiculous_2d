use super::{import_project, ArchiveError};
use crate::projects::{ProjectManifest, ProjectOrigin};

fn manifest_with_entry_scene(entry_scene: &str) -> String {
    let mut manifest = ProjectManifest::new("entry-test", "Test", "v1", "", ProjectOrigin::Bundled);
    manifest.entry_scene = Some(entry_scene.to_string());
    ron::ser::to_string_pretty(&manifest, ron::ser::PrettyConfig::default()).unwrap()
}

fn archive_with(entry_scene: &str, scene_bytes: &[u8]) -> Vec<u8> {
    let manifest = manifest_with_entry_scene(entry_scene);
    super::tests::create_test_zip(&[
        ("project.ron", manifest.as_bytes()),
        ("assets/scenes/main.ron", scene_bytes),
    ])
}

#[test]
fn an_absolute_parent_relative_or_sidecar_entry_scene_is_refused() {
    for entry_scene in [
        "/playground/v8/assets/projects/examples/assets/scenes/x.scene.ron",
        "assets/../other.scene.ron",
        "assets\\scenes\\x.scene.ron",
        "assets/scripts/x.scene.ron",
        "assets/scenes/hero.sheet.ron",
        "assets/scenes/song.MID.RON",
    ] {
        let zip_bytes = archive_with(entry_scene, b"SceneData(name: \"main\", entities: [])");
        assert!(
            matches!(import_project(&zip_bytes, "v1"), Err(ArchiveError::InvalidManifest(_))),
            "{entry_scene} must be refused as a manifest"
        );
    }
}

#[test]
fn nested_ron_and_sidecar_backups_remain_inert() {
    let manifest = manifest_with_entry_scene("assets/scenes/main.scene.ron");
    let zip_bytes = super::tests::create_test_zip(&[
        ("project.ron", manifest.as_bytes()),
        (
            "assets/scenes/main.scene.ron",
            b"SceneData(name: \"main\", entities: [])",
        ),
        ("assets/scenes/backup/old_layout.ron", b"not a scene"),
        ("assets/scenes/HERO.SHEET.RON", b"not a sheet"),
    ]);
    let (_, files) = import_project(&zip_bytes, "v1").expect("inert backups survive the round trip");
    assert_eq!(files.len(), 3);
}
