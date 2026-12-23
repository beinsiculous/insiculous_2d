use super::super::{bridge::Chat, library::Library};
use super::*;
use std::fs;

fn write(root: &Path, name: &str, text: &str) {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn git(root: &Path, args: &[&str]) {
    assert!(
        Command::new("git")
            .current_dir(root)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("HOME", root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args(["-c", "core.hooksPath=disabled"])
            .args(args)
            .status()
            .unwrap()
            .success()
    );
}

fn worktree() -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    git(temp.path(), &["init", "--quiet"]);
    temp
}

#[test]
fn git_scope_obeys_standard_exclusions_and_keeps_untracked_source() {
    let temp = worktree();
    let root = temp.path();
    write(root, "other.rs", "outside");
    write(root, ".gitignore", "ignored.rs\n");
    for name in [
        "linked.rs",
        "ignored.rs",
        "file name.rs",
        "untracked.rs",
        "target/lib.rs",
        "credentials.toml",
        "config.js",
        ".hidden.rs",
        "private/x.md",
    ] {
        write(root, &format!("app/{name}"), "hello");
    }
    git(root, &["add", "app/file name.rs"]);
    fs::hard_link(root.join("app/linked.rs"), root.join("other-link.rs")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(root.join("other.rs"), root.join("app/alias.rs")).unwrap();
    let project = Project::inspect(root.join("app")).unwrap();
    assert!(project.git);
    assert_eq!(
        &*list(&project, &Budget::new()).unwrap().paths,
        ["file name.rs", "untracked.rs"]
    );
    write(root, "app/untracked.rs", "changed");
    assert!(inspect_file(&project, "linked.rs").is_err());
}

#[test]
fn plain_scan_stops_at_ignore_boundaries_and_rechecks_root_identity() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("app");
    for name in [
        "src/π.rs",
        "dist/output.js",
        "nested/.gitignore",
        "nested/hidden.rs",
        "child/.git/config",
        "child/main.rs",
        "secret.md",
    ] {
        write(&root, name, "needle");
    }
    // Sandbox mounts may put Git metadata above the test directory.
    let ancestors = || root.ancestors().take(2);
    let project = Project {
        requested: root.clone(),
        root: root.canonicalize().unwrap(),
        identity: directory_identity(&root).unwrap(),
        git: Project::uses_git(ancestors()).unwrap(),
    };
    assert!(!project.git);
    assert_eq!(
        plain_names(&project, &Budget::new(), &mut 0).unwrap(),
        ["src/π.rs"]
    );
    for name in [
        "../file.rs",
        "/file.rs",
        "file\n.rs",
        "nested/hidden.rs",
        "child/main.rs",
        "src/.env",
        "target/foo.rs",
        "secret.md",
    ] {
        assert!(inspect_file(&project, name).is_err());
    }
    write(temp.path(), ".gitignore", "*.rs");
    assert!(Project::uses_git(ancestors()).is_err());
}

#[test]
fn changed_root_invalidates_approved_worktree() {
    let temp = worktree();
    let root = temp.path().join("app");
    write(&root, "src/π.rs", "original");
    let project = Project::inspect(root.clone()).unwrap();
    fs::rename(&root, temp.path().join("old")).unwrap();
    write(&root, "src/π.rs", "replacement");
    assert!(list(&project, &Budget::new()).is_err());
}

#[test]
fn hit_validation_rejects_stale_content_and_changed_links() {
    let temp = worktree();
    let root = temp.path();
    write(root, "src/test.rs", "first\r\nπ.end\r\n");
    write(root, "src/binary.rs", "π.end\0");
    write(root, "skip.rs", "π.end");
    write(root, "big.rs", &"x".repeat(source::LIMIT as usize + 1));
    let project = Project::inspect(root.into()).unwrap();
    let budget = Budget::new();
    let paths = list(&project, &budget).unwrap().paths;
    assert_eq!(paths.len(), 3);
    let results = search(&project, &paths, "src/", "π.", &budget).unwrap();
    assert_eq!(results.hits.len(), 1);
    assert!(results.notice.contains("1 files skipped"));
    let hit = &results.hits[0];
    assert_eq!(hit.target.line, 2);
    assert!(open(&project, &hit.target, Some(hit), "π.").is_ok());
    assert!(open(&project, &hit.target, Some(hit), "different").is_err());
    fs::rename(root.join("src/test.rs"), root.join("old.rs")).unwrap();
    write(root, "src/test.rs", "first\nπ.end\n");
    assert!(open(&project, &hit.target, Some(hit), "π.").is_err());
    fs::hard_link(root.join("src/test.rs"), root.join("copy.rs")).unwrap();
    assert!(open(&project, &hit.target, None, "").is_err());
}

#[test]
fn search_reports_limits_and_skips_blank_or_cancelled_requests() {
    let temp = worktree();
    write(
        temp.path(),
        "test.rs",
        &format!("{}x\n{}", "π".repeat(512), "x\n".repeat(MAX_HITS)),
    );
    let project = Project::inspect(temp.path().into()).unwrap();
    let budget = Budget::new();
    let paths = list(&project, &budget).unwrap().paths;
    let results = search(&project, &paths, "", "x", &budget).unwrap();
    assert!(results.hits[0].clipped);
    assert_eq!(results.hits.len(), MAX_HITS);
    assert!(results.notice.contains("limit"));
    assert!(search(&project, &paths, "", "  ", &budget).is_err());
    budget.cancel.store(true, Ordering::Relaxed);
    assert!(search(&project, &paths, "", "x", &budget).is_err());
    let mut expired = Budget::new();
    expired.deadline = Instant::now();
    assert!(list(&project, &expired).is_err());
}

fn wait(chat: &mut Chat) {
    let start = Instant::now();
    while !chat.poll_project() {
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn preview_needs_approval_and_back_preserves_search_without_attaching() {
    let temp = worktree();
    let root = temp.path().join("p".repeat(105));
    write(&root, "example.rs", "one\ntwo\ntwo\n");
    let mut chat = Chat::default();
    chat.draft = "keep".into();
    chat.browse_project(Some(root.clone()));
    wait(&mut chat);
    let Some(Library::Project(browser)) = &mut chat.library else {
        panic!()
    };
    browser.activate();
    assert!(browser.confirming());
    while browser.approval_label().starts_with("Next") {
        browser.confirm();
        assert!(!browser.busy());
    }
    browser.confirm();
    wait(&mut chat);
    let Some(Library::Project(browser)) = &mut chat.library else {
        panic!()
    };
    browser.set_query("example".into());
    browser.toggle();
    browser.set_query("two".into());
    browser.set_query("a".repeat(257));
    assert_eq!(browser.query(), "two");
    browser.activate();
    wait(&mut chat);
    let Some(Library::Project(browser)) = &mut chat.library else {
        panic!()
    };
    browser.step(true, false);
    browser.activate();
    wait(&mut chat);
    let Some(Library::Source(viewer)) = &mut chat.library else {
        panic!()
    };
    assert!(viewer.body().contains("selected 3–3"));
    viewer.select_row(1, false);
    viewer.select_row(2, true);
    assert!(viewer.body().contains("selected 2–3"));
    chat.close_source();
    let Some(Library::Project(browser)) = &mut chat.library else {
        panic!()
    };
    assert_eq!(browser.query(), "two");
    assert_eq!(browser.selected, 1);
    write(&root, "example.rs", "one\ntwo\nthree\n");
    browser.activate();
    wait(&mut chat);
    let Some(Library::Project(browser)) = &mut chat.library else {
        panic!()
    };
    assert!(browser.needs_search() && browser.rows().is_empty());
    browser.activate();
    wait(&mut chat);
    let Some(Library::Project(browser)) = &mut chat.library else {
        panic!()
    };
    assert_eq!(browser.rows().len(), 1);
    browser.set_query("one".into());
    assert!(browser.rows().is_empty());
    browser.refresh();
    wait(&mut chat);
    assert!(matches!(&chat.library,Some(Library::Project(browser)) if browser.confirming()));
    assert!(chat.attachment.is_none());
    assert_eq!(chat.draft, "keep");
}

#[test]
fn common_rust_names_are_visible_but_sensitive_data_is_filtered() {
    for name in [
        "keys.rs",
        "monkey.rs",
        "auth.rs",
        "tokenizer.rs",
        "secretary.rs",
        "config.rs",
    ] {
        assert!(eligible(name), "{name}");
    }
    for name in [
        "auth.toml",
        "privateKey.rs",
        "accessToken.rs",
        "db_secret.toml",
        "config.js",
        "key.ron",
        "config/settings.rs",
        "credentials.rs",
    ] {
        assert!(!eligible(name), "{name}");
    }
}

#[cfg(unix)]
#[test]
fn non_utf8_names_are_counted_and_never_lossily_converted() {
    use std::os::unix::ffi::OsStrExt;
    let temp = worktree();
    let root = temp.path();
    write(root, "readable.rs", "hi");
    fs::write(root.join(std::ffi::OsStr::from_bytes(b"not\xff.rs")), "hi").unwrap();
    let mut project = Project::inspect(root.into()).unwrap();
    let listing = list(&project, &Budget::new()).unwrap();
    assert_eq!(&*listing.paths, ["readable.rs"]);
    assert_eq!(listing.omitted, 1);
    project.git = false;
    let mut omitted = 0;
    let plain = plain_names(&project, &Budget::new(), &mut omitted).unwrap();
    assert_eq!(plain, ["readable.rs"]);
    assert_eq!(omitted, 2);
}
