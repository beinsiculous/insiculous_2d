use super::*;
use std::fs;
fn selection(text: &str) -> (tempfile::TempDir, Excerpt) {
    let directory = tempfile::tempdir().unwrap();
    let target = Reference {
        path: "sample.rs".into(),
        line: 2,
    };
    fs::write(directory.path().join("sample.rs"), text).unwrap();
    let original = super::super::source::load(directory.path(), &target).unwrap();
    let attachment = Excerpt::stage(original, target, 1..=2, true).unwrap();
    assert_eq!(attachment.summary, "sample.rs:2-3\nold\ncode");
    let Some(super::super::bridge::Selection::Source(source)) = attachment.selection else {
        panic!()
    };
    (directory, source)
}
#[test]
fn editing_the_first_line_preserves_one_byte_order_mark() {
    let (_directory, mut excerpt) = selection("\u{feff}first\r\nold\r\ncode");
    excerpt.range = 0..=0;
    for replacement in ["new", "\u{feff}new"] {
        let reply = format!("\x60\x60\x60\n{replacement}\n\x60\x60\x60");
        assert_eq!(
            excerpt.clone().review(&reply).unwrap().output,
            "\u{feff}new\r\nold\r\ncode"
        );
    }
}
const ANSWER: &str = "```\n  new\n\tline\n```";
#[test]
fn only_a_separate_confirmation_after_review_can_save() {
    for ending in ["", "\r\n"] {
        let before = format!("private\r\nold\r\ncode{ending}");
        let (_directory, excerpt) = selection(&before);
        let path = excerpt.original.path.clone();
        let mut review = excerpt.review(ANSWER).unwrap();
        review.action(6);
        assert!(review.instructions().contains(r#"- "old\r\n""#));
        assert!(!review.busy());
        review.action(3);
        assert_eq!(fs::read_to_string(&path).unwrap(), before);
        assert!(review.instructions().contains("Replace selected"));
        review.action(6);
        for _ in 0..200 {
            if review.poll(&mut None) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(review.instructions().contains("saved"));
        assert_eq!(
            fs::read_to_string(path).unwrap(),
            format!("private\r\n  new\r\n\tline{ending}")
        );
    }
}
#[test]
fn deletion_and_a_new_final_newline_have_distinct_reviews() {
    let (_directory, excerpt) = selection("private\nold\ncode");
    let deletion = excerpt.clone().review("```\n```").unwrap();
    assert_eq!(deletion.output, "private\n");
    assert!(deletion.instructions().contains("delete selected lines"));
    let newline = excerpt.review("```\nold\ncode\n\n```").unwrap();
    assert!(newline.instructions().contains(r#"- "code""#));
    assert!(newline.instructions().contains(r#"+ "code\n""#));
}
#[test]
fn reject_malformed_replies_and_outside_edits() {
    let (directory, excerpt) = selection("private\nold\ncode\ntail");
    for answer in [
        "```\nx",
        "```\nx\n```\ntext",
        "```\nx\n```\n```\ny\n```",
        "```\nold\ncode\n```",
    ] {
        assert!(excerpt.clone().review(answer).is_err());
    }
    let review = excerpt.review(ANSWER).unwrap();
    let path = directory.path().join("sample.rs");
    assert_eq!(review.output, "private\n  new\n\tline\ntail");
    fs::write(&path, "changed\nold\ncode\ntail").unwrap();
    assert_eq!(
        review.excerpt.write(&review.output, false).unwrap_err(),
        STALE
    );
    assert!(fs::read_to_string(&path).unwrap().starts_with("changed"));
}
fn wait(review: &mut Review, undo: &mut Option<Box<Undo>>) {
    for _ in 0..200 {
        if review.poll(undo) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("Review did not finish")
}

#[test]
fn undo_checks_the_saved_file_and_requires_a_new_confirmation() {
    for answer in [ANSWER, "```\n```"] {
        let before = "private\r\nold\r\ncode";
        let (directory, excerpt) = selection(before);
        let path = directory.path().join("sample.rs");
        let mut change = excerpt.review(answer).unwrap();
        let mut undo = None;
        change.action(3);
        change.action(6);
        wait(&mut change, &mut undo);
        let mut reverse = undo.as_ref().unwrap().review();
        wait(&mut reverse, &mut undo);
        assert!(reverse.instructions().contains("Undo edit"));
        reverse.action(6);
        assert_ne!(fs::read_to_string(&path).unwrap(), before);
        reverse.action(3);
        reverse.action(6);
        wait(&mut reverse, &mut undo);
        assert_eq!(fs::read_to_string(path).unwrap(), before);
        assert!(undo.is_none());
    }
}

#[test]
fn undo_does_not_overwrite_an_intervening_edit() {
    let (directory, excerpt) = selection("private\nold\ncode");
    let path = directory.path().join("sample.rs");
    let mut change = excerpt.review(ANSWER).unwrap();
    let mut undo = None;
    change.action(3);
    change.action(6);
    wait(&mut change, &mut undo);
    let mut reverse = undo.as_ref().unwrap().review();
    wait(&mut reverse, &mut undo);
    fs::write(&path, "outside").unwrap();
    reverse.action(3);
    reverse.action(6);
    wait(&mut reverse, &mut undo);
    assert_eq!(reverse.result, Some(STALE));
    assert_eq!(fs::read_to_string(path).unwrap(), "outside");
}

#[test]
fn replaced_and_linked_files_cannot_be_overwritten() {
    let (directory, excerpt) = selection("private\nold\ncode");
    let path = directory.path().join("sample.rs");
    fs::hard_link(&path, directory.path().join("alias.rs")).unwrap();
    assert_eq!(excerpt.current(), Err(STALE));
    fs::remove_file(&path).unwrap();
    fs::write(&path, &excerpt.original.text).unwrap();
    assert_eq!(excerpt.current(), Err(STALE));
}

fn wait_for_file(review: &mut Workflow, undo: &mut Vec<Undo>) {
    for _ in 0..200 {
        if review.poll(undo) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("File operation did not complete");
}

fn two_targets(root: &std::path::Path) -> Vec<Attachment> {
    let mut items = Vec::new();
    for path in ["first.rs", "second.rs"] {
        fs::write(root.join(path), "old\r\n").unwrap();
        let reference = Reference {
            path: path.into(),
            line: 1,
        };
        let original = super::super::source::load(root, &reference).unwrap();
        items.push(Excerpt::stage(original, reference, 0..=0, true).unwrap());
    }
    items
}

#[test]
fn omitted_files_and_skipped_single_edits_can_be_revised() {
    let directory = tempfile::tempdir().unwrap();
    let items = two_targets(directory.path());
    let mut review = Workflow::propose(items, r#"["first","second"]"#, "change".into()).unwrap();
    let mut undo = Vec::new();
    review.action(2, &undo);
    review.action(3, &undo);
    wait_for_file(&mut review, &mut undo);
    review.action(3, &undo);
    review.action(6, &undo);
    wait_for_file(&mut review, &mut undo);
    assert_eq!(review.controls(), &["F1 Revise remaining"]);
    let (remaining, question) = review.revision().unwrap();
    assert_eq!(remaining.len(), 1);
    assert!(remaining[0].summary.starts_with("second.rs"));
    let mut single = Workflow::propose(remaining, ANSWER, question).unwrap();
    wait_for_file(&mut single, &mut undo);
    single.action(2, &undo);
    assert_eq!(single.controls(), &["F1 Revise"]);
    assert_eq!(single.revision().unwrap().1, "change");
    assert_eq!(undo.len(), 1);
}

#[test]
fn file_approval_resets_and_a_conflict_preserves_earlier_undo() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let items = two_targets(root);
    let mut review = Workflow::propose(items, r#"["first","second"]"#, "change".into()).unwrap();
    let mut undo = Vec::new();
    review.action(6, &undo);
    assert!(!review.busy());
    review.action(2, &undo);
    review.action(2, &undo);
    wait_for_file(&mut review, &mut undo);
    review.action(3, &undo);
    review.action(4, &undo);
    review.action(4, &undo);
    review.action(6, &undo);
    assert!(!review.busy());
    assert_eq!(fs::read(root.join("first.rs")).unwrap(), b"old\r\n");
    review.action(2, &undo);
    review.action(2, &undo);
    wait_for_file(&mut review, &mut undo);
    review.action(3, &undo);
    review.action(6, &undo);
    assert!(review.saving());
    assert!(review.revision().is_none());
    wait_for_file(&mut review, &mut undo);
    assert_eq!(undo.len(), 1);
    assert_eq!(fs::read(root.join("first.rs")).unwrap(), b"first\r\n");
    let (remaining, question) = review.revision().unwrap();
    assert_eq!(question, "change");
    assert_eq!(remaining.len(), 1);
    assert!(remaining[0].summary.starts_with("second.rs"));
    review.action(3, &undo);
    wait_for_file(&mut review, &mut undo);
    review.action(3, &undo);
    fs::write(root.join("second.rs"), "external").unwrap();
    review.action(6, &undo);
    wait_for_file(&mut review, &mut undo);
    assert!(review.instructions().contains(STALE));
    assert_eq!(fs::read(root.join("second.rs")).unwrap(), b"external");
    assert_eq!(undo.len(), 1);
    let mut restore = Workflow::undo(&undo, 0);
    wait_for_file(&mut restore, &mut undo);
    assert_eq!(restore.controls(), &["F3 Next"]);
    restore.action(3, &undo);
    restore.action(6, &undo);
    wait_for_file(&mut restore, &mut undo);
    assert_eq!(fs::read(root.join("first.rs")).unwrap(), b"old\r\n");
    assert!(undo.is_empty());
}

#[test]
fn back_returns_to_the_last_decision_and_crosses_unchanged_targets() {
    let directory = tempfile::tempdir().unwrap();
    let mut review = Workflow::propose(
        two_targets(directory.path()),
        r#"["first","old"]"#,
        "edit".into(),
    )
    .unwrap();
    let mut undo = Vec::new();
    assert!(!review.controls().contains(&"F4 Back"));
    review.action(2, &undo);
    assert!(review.instructions().contains("Unchanged"));
    review.action(3, &undo);
    wait_for_file(&mut review, &mut undo);
    review.action(4, &undo);
    assert!(review.instructions().contains("Edit 2 of 2"));
    review.action(4, &undo);
    assert!(review.instructions().contains("Edit 1 of 2"));
}

#[test]
fn final_write_requires_edit_permission_and_recoverable_text() {
    let (_directory, mut excerpt) = selection("first\nold\ncode");
    excerpt.propose = false;
    assert_eq!(excerpt.write("safe", false).unwrap_err(), INVALID);
    excerpt.propose = true;
    for output in [
        "bad\0".into(),
        "bad\r".into(),
        "a".repeat(super::super::source::LIMIT as usize + 1),
    ] {
        assert_eq!(excerpt.write(&output, false).unwrap_err(), INVALID);
    }
    assert_eq!(
        fs::read_to_string(&excerpt.original.path).unwrap(),
        "first\nold\ncode"
    );
    let review = excerpt.review("```\nnew\n```").unwrap();
    fs::write(&review.excerpt.original.path, "stale").unwrap();
    let mut workflow = Workflow::single(review, Vec::new(), String::new());
    while workflow.busy() {
        workflow.poll(&mut Vec::new());
        std::thread::yield_now();
    }
    assert!(workflow.instructions().contains(STALE));
    assert!(workflow.instructions().contains("Esc returns to source"));
}
