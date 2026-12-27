//! Project manifests, discovery, and path construction for the playground.

use serde::{Deserialize, Serialize};

/// Origin of a project in the playground.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectOrigin {
    /// Pre-packaged with the engine bundle.
    Bundled,
    /// Created or modified locally by user saves.
    Saved,
    /// Imported from an archive zip.
    Imported,
}

/// Metadata describing a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectManifest {
    /// Unique project identifier, matching `^[a-z0-9_-]{1,32}$`.
    pub slug: String,
    /// User-facing project title.
    pub title: String,
    /// Bundle version under which this manifest was written (e.g. "v1").
    pub bundle_version: String,
    /// Content hash computed by the bundle script (or empty for user projects).
    pub content_hash: String,
    /// Project provenance.
    pub origin: ProjectOrigin,
    /// The project's files stand alone: boot removes any bundled root before laying them.
    /// Portable, so an archive keeps it; absent means false, and every stored-only slug is
    /// treated as self-contained whether this says so or a v8 writer dropped it.
    #[serde(default)]
    pub self_contained: bool,
    /// The scene the project starts on, project-relative (`assets/scenes/…`). `None`, or a
    /// scene that is no longer live, leaves the sorted first scene.
    #[serde(default)]
    pub entry_scene: Option<String>,
    /// Local migration bookkeeping. It describes this browser's relationship to a bundled
    /// source project, so an archive strips it; a missing value disables automatic source
    /// comparison and leaves only an explicit recover-as-copy.
    #[serde(default)]
    pub compatibility: Option<ProjectCompatibility>,
    /// Counts the imports, creations and removals of this slug in this browser. The store
    /// advances it and refuses a save that carries another; an archive strips it.
    #[serde(default, skip_serializing_if = "is_first_generation")]
    pub generation: u64,
    /// The record of a removed project, kept for its generation alone. A store hands it out
    /// only in [`crate::store::ManifestList::removed`], never as a project's manifest.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub removed: bool,
}

fn is_first_generation(generation: &u64) -> bool {
    *generation == 0
}

impl ProjectManifest {
    /// A manifest with no self-containment, entry scene or compatibility metadata.
    pub fn new(
        slug: impl Into<String>,
        title: impl Into<String>,
        bundle_version: impl Into<String>,
        content_hash: impl Into<String>,
        origin: ProjectOrigin,
    ) -> Self {
        Self {
            slug: slug.into(),
            title: title.into(),
            bundle_version: bundle_version.into(),
            content_hash: content_hash.into(),
            origin,
            self_contained: false,
            entry_scene: None,
            compatibility: None,
            generation: 0,
            removed: false,
        }
    }
}

/// One project's local migration bookkeeping against a bundled source project.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectCompatibility {
    /// The bundled project this one was migrated or recovered from.
    pub source_slug: String,
    /// The source stamp this project was created from. `None` means it was never compared.
    #[serde(default)]
    pub consumed: Option<SourceStamp>,
    /// The source stamp a recovery copy last carried. A notice clears when this equals the
    /// source's current stamp, without pretending the copy merged into this project.
    #[serde(default)]
    pub recovered: Option<SourceStamp>,
    /// An explicit reset writes this marker: the source never auto-migrates again, and the
    /// project is not offered as an automatic picker row.
    #[serde(default)]
    pub suppressed: bool,
}

/// An exact source-change test: the sorted `(path, revision, deleted)` records of a project.
///
/// Store mutations advance revisions, so equality means the source held the same records at
/// the same revisions. There is no hash and no file content: a manifest schema addition
/// cannot make two otherwise identical sources look different.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceStamp {
    /// Sorted by path.
    pub records: Vec<SourceStampRecord>,
}

/// One `(path, revision, deleted)` record of a [`SourceStamp`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceStampRecord {
    pub path: String,
    pub revision: u64,
    #[serde(default)]
    pub deleted: bool,
}

impl SourceStamp {
    /// Build a stamp from records, sorted by path so equal source states compare equal.
    pub fn from_records(records: impl IntoIterator<Item = SourceStampRecord>) -> Self {
        let mut records: Vec<SourceStampRecord> = records.into_iter().collect();
        records.sort_by(|first, second| first.path.cmp(&second.path));
        Self { records }
    }
}

/// Merged project entry for display in the playground UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectEntry {
    /// Active manifest (stored manifest wins over bundled if modified).
    pub manifest: ProjectManifest,
    /// Whether this project slug exists in the bundled package.
    pub is_bundled: bool,
    /// Whether this project has saved files in local storage.
    pub has_stored_files: bool,
    /// Whether stored content hash or bundle version differs from the bundled one.
    pub differs_from_bundle: bool,
    /// The migration relationship this row carries, when it has one. The page renders the
    /// row from these fields rather than rederiving store rules.
    #[serde(default)]
    pub migration: Option<MigrationStatus>,
}

/// The picker's view of one bundled compatibility relationship.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationStatus {
    /// The preserved project's stored slug (`pong-classic`).
    pub target: String,
    /// The fresh independent project (`tong`).
    pub fresh: String,
    /// Saved source data exists and no target does: opening the target migrates.
    pub needs_migration: bool,
    /// The source changed since this project consumed or recovered it.
    pub recovery_available: bool,
    /// An explicit reset suppressed automatic migration.
    pub suppressed: bool,
    /// Why automatic migration or recovery cannot run, when it cannot.
    pub unavailable_reason: Option<String>,
}

/// Replace only the `project` parameter of a query string, preserving every other
/// parameter in its position. A query without one gains `project` at the end; duplicate
/// `project` keys are dropped. Values are already validated slugs, so no encoding is
/// needed for the replacement.
pub fn with_project_parameter(query: &str, project: &str) -> String {
    let mut replaced = false;
    let mut parts = Vec::new();
    for part in query.split('&').filter(|part| !part.is_empty()) {
        let is_project = part == "project" || part.starts_with("project=");
        if is_project {
            if !replaced {
                parts.push(format!("project={project}"));
                replaced = true;
            }
        } else {
            parts.push(part.to_string());
        }
    }
    if !replaced {
        parts.push(format!("project={project}"));
    }
    parts.join("&")
}

/// Validate that a slug matches `^[a-z0-9_-]{1,32}$`.
pub fn validate_slug(slug: &str) -> bool {
    if slug.is_empty() || slug.len() > 32 {
        return false;
    }
    slug.bytes().all(|byte| {
        byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_' || byte == b'-'
    })
}

/// Compute the base-joined canonical VFS project root.
pub fn project_root(base: &str, slug: &str) -> String {
    let base = base.trim_end_matches('/');
    format!("{base}/projects/{slug}")
}

/// Compute the asset base path under a project root.
pub fn project_asset_base(root: &str) -> String {
    let root = root.trim_end_matches('/');
    format!("{root}/assets")
}

/// Merge bundled project manifests with stored project manifests.
///
/// If a project exists in both, the stored manifest takes precedence.
/// Returns entries in bundled order first, followed by any stored-only
/// projects sorted by slug.
pub fn list_projects(
    bundled: &[ProjectManifest],
    stored: &[ProjectManifest],
) -> Vec<ProjectEntry> {
    let mut entries = Vec::new();
    let mut handled_slugs = std::collections::HashSet::new();

    for bundled_manifest in bundled {
        handled_slugs.insert(bundled_manifest.slug.clone());
        if let Some(stored_manifest) = stored.iter().find(|manifest| manifest.slug == bundled_manifest.slug) {
            let differs = stored_manifest.content_hash != bundled_manifest.content_hash || stored_manifest.bundle_version != bundled_manifest.bundle_version;
            entries.push(ProjectEntry {
                manifest: stored_manifest.clone(),
                is_bundled: true,
                has_stored_files: true,
                differs_from_bundle: differs,
                migration: None,
            });
        } else {
            entries.push(ProjectEntry {
                manifest: bundled_manifest.clone(),
                is_bundled: true,
                has_stored_files: false,
                differs_from_bundle: false,
                migration: None,
            });
        }
    }

    let mut stored_only: Vec<&ProjectManifest> = stored
        .iter()
        .filter(|stored_manifest| !handled_slugs.contains(&stored_manifest.slug))
        .collect();
    stored_only.sort_by(|first, second| first.slug.cmp(&second.slug));

    for stored_manifest in stored_only {
        entries.push(ProjectEntry {
            manifest: (*stored_manifest).clone(),
            is_bundled: false,
            has_stored_files: true,
            differs_from_bundle: false,
            migration: None,
        });
    }

    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_slug_accepts_valid_and_rejects_invalid() {
        assert!(validate_slug("pong"));
        assert!(validate_slug("my-game_123"));
        assert!(validate_slug("a"));
        assert!(validate_slug("12345678901234567890123456789012")); // 32 chars

        assert!(!validate_slug("")); // empty
        assert!(!validate_slug("123456789012345678901234567890123")); // 33 chars
        assert!(!validate_slug("Pong")); // uppercase
        assert!(!validate_slug("my/game")); // slash
        assert!(!validate_slug("my game")); // space
        assert!(!validate_slug("game!")); // symbol
    }

    #[test]
    fn test_with_project_parameter_replaces_only_the_project_and_keeps_order() {
        assert_eq!(
            with_project_parameter("project=pong&move=1&note=x", "tong"),
            "project=tong&move=1&note=x"
        );
        assert_eq!(
            with_project_parameter("move=1&project=pong", "tong"),
            "move=1&project=tong",
            "unrelated parameters keep their positions"
        );
        assert_eq!(
            with_project_parameter("move=1", "tong"),
            "move=1&project=tong",
            "a query without a project gains one at the end"
        );
        assert_eq!(with_project_parameter("", "tong"), "project=tong");
        assert_eq!(
            with_project_parameter("project=pong&project=old&move=1", "tong"),
            "project=tong&move=1",
            "a duplicate project key is dropped, never duplicated"
        );
    }

    #[test]
    fn test_project_paths_formatting() {
        assert_eq!(
            project_root("/playground/v1/assets", "pong"),
            "/playground/v1/assets/projects/pong"
        );
        assert_eq!(
            project_asset_base("/playground/v1/assets/projects/pong"),
            "/playground/v1/assets/projects/pong/assets"
        );
    }

    #[test]
    fn test_list_projects_merging() {
        let bundled = vec![
            ProjectManifest::new("examples", "Examples", "v1", "hash_orig", ProjectOrigin::Bundled),
            ProjectManifest::new("pong", "Pong", "v1", "hash_pong", ProjectOrigin::Bundled),
        ];

        let stored = vec![
            ProjectManifest::new("examples", "Examples Modified", "v1", "hash_new", ProjectOrigin::Saved),
            ProjectManifest::new("custom", "Custom Project", "v1", "", ProjectOrigin::Imported),
        ];

        let entries = list_projects(&bundled, &stored);
        assert_eq!(entries.len(), 3);

        // First is examples: shadowed by stored, differs_from_bundle is true
        assert_eq!(entries[0].manifest.slug, "examples");
        assert_eq!(entries[0].manifest.title, "Examples Modified");
        assert!(entries[0].is_bundled);
        assert!(entries[0].has_stored_files);
        assert!(entries[0].differs_from_bundle);

        // Second is pong: untouched bundled
        assert_eq!(entries[1].manifest.slug, "pong");
        assert!(entries[1].is_bundled);
        assert!(!entries[1].has_stored_files);
        assert!(!entries[1].differs_from_bundle);

        // Third is custom: stored only
        assert_eq!(entries[2].manifest.slug, "custom");
        assert!(!entries[2].is_bundled);
        assert!(entries[2].has_stored_files);
        assert!(!entries[2].differs_from_bundle);
    }
}

#[cfg(test)]
mod compatibility_tests {
    use super::*;

    #[test]
    fn a_v8_manifest_decodes_from_json_and_ron_with_the_new_fields_defaulted() {
        let json = r#"{"slug":"pong","title":"Pong","bundle_version":"v8","content_hash":"h","origin":"bundled"}"#;
        let from_json: ProjectManifest = serde_json::from_str(json).expect("v8 JSON");
        assert!(!from_json.self_contained);
        assert_eq!(from_json.entry_scene, None);
        assert_eq!(from_json.compatibility, None);

        let ron = r#"(slug: "pong", title: "Pong", bundle_version: "v8", content_hash: "h", origin: bundled)"#;
        let from_ron: ProjectManifest = ron::from_str(ron).expect("v8 RON");
        assert_eq!(from_ron, from_json);

        let with_metadata = ProjectManifest {
            self_contained: true,
            entry_scene: Some("assets/scenes/main.scene.ron".to_string()),
            compatibility: Some(ProjectCompatibility {
                source_slug: "pong".to_string(),
                consumed: Some(SourceStamp::from_records([SourceStampRecord {
                    path: "assets/scenes/main.scene.ron".to_string(),
                    revision: 2,
                    deleted: false,
                }])),
                recovered: None,
                suppressed: false,
            }),
            ..ProjectManifest::new("pong-classic", "Pong Classic", "v9", "", ProjectOrigin::Saved)
        };
        let round_trip: ProjectManifest =
            ron::from_str(&ron::ser::to_string(&with_metadata).unwrap()).unwrap();
        assert_eq!(round_trip, with_metadata);
    }
}
