use super::*;
#[test]
fn source_requests_send_only_selected_lines_and_only_explicit_edits_open_review() {
    use super::super::{library::Library, markdown::Reference};
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(
        directory.path().join("a.rs"),
        "private\nselected\nsecond\nsecret",
    )
    .unwrap();
    for (propose, closed) in [(false, false), (true, true), (true, false)] {
        let mut chat = Chat::default();
        chat.record("start".into(), "a.rs:2");
        chat.draft = "keep".into();
        chat.sources(
            Some(directory.path().into()),
            Some(&Reference {
                path: "a.rs".into(),
                line: 2,
            }),
            0,
        );
        for _ in 0..200 {
            if chat.poll_library() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let Some(Library::Source(viewer)) = &mut chat.library else {
            panic!()
        };
        assert!(viewer.step(true, true));
        assert!(chat.stage_source(propose));
        assert_eq!(chat.draft, "keep");
        let frame = Question {
            text: chat.draft.clone(),
            attachments: chat.items().cloned().collect(),
        }
        .frame(2);
        assert_eq!(
            frame,
            serde_json::json!({"id":2,"message":"keep","source":{"text":"a.rs:2-3\nselected\nsecond","propose":propose}})
        );
        chat.pending = true;
        chat.cancel();
        assert!(chat.excerpt().is_some());
        assert_eq!(chat.draft, "keep");
        if propose {
            chat.finish(Ok("malformed".into()));
            assert!(chat.excerpt().is_some() && chat.library.is_none());
            assert_eq!(chat.draft, "keep");
            assert_eq!(chat.history().len(), 1);
        }
        if closed {
            chat.pending = true;
            chat.hide_attachment();
        }
        chat.finish(Ok("```\nnew\n```".into()));
        assert_eq!(matches!(chat.library, Some(Library::Review(_))), propose);
        assert!(chat.attachment.is_none());
        let history = serde_json::to_string(&chat.history()).unwrap();
        assert!(!history.contains("selected"));
    }
}

#[test]
fn recall_keeps_only_the_four_most_recent_answers_and_returns_to_blank() {
    let mut chat = Chat::default();
    for number in 1..=5 {
        chat.draft = number.to_string();
        chat.finish(Ok(format!("answer {number}")));
    }
    assert_eq!(chat.answer(0), Some("answer 2"));
    assert_eq!(chat.answer(3), Some("answer 5"));
    assert_eq!(chat.recall(1).as_deref(), Some("5"));
    assert_eq!(chat.recall(4).as_deref(), Some("2"));
    assert_eq!(chat.recall(5), None);
    assert_eq!(chat.recall(0).as_deref(), Some(""));
    assert_eq!(chat.transcript.len(), 4);
}

#[test]
fn a_failure_preserves_the_draft_and_reset_forgets_the_conversation() {
    let mut chat = Chat::default();
    chat.draft.push_str("question");
    chat.finish(Err(OFFLINE));
    assert_eq!(chat.draft, "question");
    for number in 0..6 {
        chat.finish(Ok(number.to_string()));
    }
    assert_eq!(chat.transcript.len(), 4);
    chat.send(true);
    assert!(chat.transcript.is_empty());
}

#[test]
fn a_plain_turn_has_no_attachment_and_success_consumes_it() {
    let mut chat = Chat::default();
    let plain = Question {
        text: "hello".into(),
        attachments: Vec::new(),
    };
    assert_eq!(
        plain.frame(7),
        serde_json::json!({"id":7,"message":"hello"})
    );
    chat.attachment = Some(Attachment {
        selection: None,
        summary: "frame".into(),
        png_hex: Some("1234".into()),
    });
    let attached = Question {
        text: "here".into(),
        attachments: chat.items().cloned().collect(),
    };
    assert_eq!(attached.frame(8)["png_hex"], "1234");
    chat.finish(Err(OFFLINE));
    assert!(chat.attachment.is_some());
    chat.draft = "Why?\n\nAssistant\n♬".into();
    chat.finish(Ok("ok".into()));
    assert!(chat.attachment.is_none());
    assert_eq!(chat.questions.back().unwrap(), "Why?\n\nAssistant\n♬");
    assert!(chat.draft.is_empty());
    chat.draft = "next".into();
    chat.finish(Err(OFFLINE));
    assert_eq!(chat.questions.back().unwrap(), "Why?\n\nAssistant\n♬");
    chat.send(true);
    assert!(chat.questions.is_empty());
}

#[test]
fn a_dead_channel_is_forgotten_and_offline_reset_needs_no_python() {
    let (incoming, input) = mpsc::channel();
    let (outgoing, answers) = mpsc::channel();
    drop((incoming, outgoing));
    let mut chat = Chat {
        bridge: Some(Bridge {
            _input: input,
            answers,
        }),
        pending: true,
        ..Default::default()
    };
    chat.transcript.push_back("previous".into());
    chat.questions.push_back("previous".into());
    chat.draft.push_str("retry");
    assert!(chat.poll());
    assert!(chat.bridge.is_none() && chat.transcript.len() == 1);
    assert_eq!(chat.questions.len(), 1);
    assert_eq!(chat.draft, "retry");
    chat.send(true);
    assert!(chat.draft.is_empty() && chat.error.is_none() && chat.bridge.is_none());
}

#[cfg(unix)]
#[test]
fn cancellation_closes_stdin_even_when_the_worker_is_blocked_reading() {
    let mut command = Command::new("sh");
    command.args([
        "-c",
        r#"read -r request
echo '{"id":0,"delta":"ready"}'
read -r until_eof"#,
    ]);
    let (hold, input) = mpsc::channel();
    let (outgoing, answers) = mpsc::channel();
    let (finished, exit) = mpsc::channel();
    std::thread::spawn(move || {
        let result = run(command, Value::Null, hold, &outgoing);
        finished.send(result).unwrap();
    });
    let timeout = std::time::Duration::from_secs(3);
    assert_eq!(
        answers.recv_timeout(timeout).unwrap(),
        Update::Delta("ready".into())
    );
    drop(Bridge {
        _input: input,
        answers,
    });
    exit.recv_timeout(timeout).unwrap().unwrap();
}

#[test]
fn provisional_text_and_late_success_cannot_survive_cancellation() {
    let mut chat = Chat::default();
    chat.draft.push_str("first");
    chat.finish(Ok("confirmed".into()));
    chat.draft.push_str("second");
    chat.attachment = Some(Attachment {
        selection: None,
        summary: "private".into(),
        png_hex: None,
    });
    let (outgoing, answers) = mpsc::channel();
    chat.bridge = Some(Bridge {
        _input: mpsc::channel().1,
        answers,
    });
    chat.pending = true;
    outgoing
        .send(decode(r#"{"id":0,"delta":"working"}"#, 0))
        .unwrap();
    assert!(!chat.poll());
    assert_eq!(chat.partial, "working");
    assert!(chat.pending && chat.attachment.is_some());
    outgoing
        .send(Update::Finished(Ok("too late".into())))
        .unwrap();
    chat.cancel();
    assert!(!chat.poll() && !chat.pending && chat.partial.is_empty());
    assert_eq!(chat.draft, "second");
    assert!(chat.attachment.is_some());
    assert_eq!(chat.questions.len(), 1);
    assert_eq!(chat.transcript.len(), 1);
    assert_eq!(chat.questions[0], "first");
}

#[test]
fn replies_must_match_the_request_and_kind() {
    let line = r#"{"id":2,"reply":"save"}"#;
    assert_eq!(
        decode_frame(r#"{"id":2,"error":"invalid_history"}"#, 2),
        Err("History rejected. Reset this chat before retrying.")
    );
    assert_eq!(decode(line, 2), Update::Finished(Ok("save".into())));
    assert_eq!(decode_frame(line, 1), Err(DISCONNECTED));
    for malformed in [
        "{",
        r#"{"id":2,"reset":true}"#,
        r#"{"id":2,"reply":""}"#,
        r#"{"id":2,"reply":"ok","error":"timeout"}"#,
    ] {
        assert_eq!(decode_frame(malformed, 2), Err(DISCONNECTED));
    }
    assert_eq!(
        decode_frame(r#"{"id":2,"error":"timeout"}"#, 2),
        Err("Request timed out.")
    );
}

fn text_item(diagnostics: bool, body: &str) -> Attachment {
    Attachment {
        selection: diagnostics.then_some(Selection::Diagnostics(std::sync::Arc::new(()))),
        summary: body.into(),
        png_hex: None,
    }
}

#[test]
fn context_needs_each_current_preview_and_freezes_while_pending() {
    let mut chat = Chat {
        draft: "keep".into(),
        ..Chat::default()
    };
    chat.add_item(text_item(true, "some diagnostics")).unwrap();
    chat.add_item(text_item(false, "state")).unwrap();
    assert!(chat.add_item(text_item(false, "other")).is_err());
    chat.send(false);
    assert!(!chat.pending);
    chat.context.resize(540., 600., 1.);
    chat.context.show_range(2., 3., 3.);
    chat.review_item();
    assert!(!chat.active_reviewed());
    chat.context.show_range(0., 2., 3.);
    chat.context.show_range(2., 3., 3.);
    chat.review_item();
    assert!(!chat.approved());
    chat.context.show_range(0., 1., 1.);
    chat.review_item();
    assert!(chat.validate_send().is_ok());
    let frame = Question {
        text: chat.draft.clone(),
        attachments: chat.items().cloned().collect(),
    }
    .frame(3);
    assert_eq!(
        frame,
        serde_json::json!({"id":3,"message":"keep","context":"state","diagnostics":"some diagnostics","combined":true})
    );
    chat.context.resize(500., 600., 1.);
    assert!(chat.validate_send().is_err());
    chat.pending = true;
    chat.remove_item();
    chat.next_item();
    assert_eq!(chat.items().count(), 2);
    chat.cancel();
    assert_eq!(chat.items().count(), 2);
    assert_eq!(chat.draft, "keep");
    assert!(!chat.approved());
    chat.manifest(4);
    assert!(
        chat.library
            .as_ref()
            .unwrap()
            .instructions()
            .contains("4/8192")
    );
    chat.library_action(2);
    assert_eq!(chat.items().count(), 1);
    assert!(chat.validate_send().is_err());
    chat.context.show_range(0., 1., 1.);
    assert!(chat.validate_send().is_ok());
    chat.finish(Ok("advice".into()));
    assert_eq!(chat.items().count(), 0);
    assert!(!chat.history()[0].to_string().contains("some diagnostics"));
}

#[test]
fn context_rejects_hidden_controls_and_changed_project_or_provider() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("app");
    std::fs::create_dir(&root).unwrap();
    let mut chat = Chat {
        project: Some(root.clone()),
        ..Chat::default()
    };
    for body in ["abc\u{202e}def", "\u{200b}", "\u{feff}🧑‍💻"] {
        chat.add_item(text_item(true, body)).unwrap();
        let staged = chat.attachment.as_ref().unwrap();
        assert_eq!(staged.summary, body);
        assert!(staged.preview_text().contains("\\u{"));
        assert!(!staged.preview_text().contains(body));
        chat.clear_items();
    }
    for body in ["one\0two", "\x1b[31m"] {
        assert!(chat.add_item(text_item(true, body)).is_err());
    }
    chat.add_item(text_item(true, "π\nabc")).unwrap();
    chat.context.show_range(0., 1., 1.);
    assert!(chat.validate_send().is_ok());
    chat.claude = true;
    assert!(chat.validate_send().is_err());
    chat.claude = false;
    std::fs::rename(&root, dir.path().join("old")).unwrap();
    std::fs::create_dir(&root).unwrap();
    assert!(chat.validate_send().is_err());
    chat.hide_attachment();
    assert_eq!(chat.items().count(), 0);
}

#[test]
fn oversized_frames_have_no_identifier_but_never_succeed() {
    assert_eq!(
        decode(r#"{"id":null,"error":"frame_too_large"}"#, 0),
        Update::Finished(Err("Request rejected. Review the draft and attachments."))
    );
    assert_eq!(
        decode(r#"{"id":null,"answer":"ignored"}"#, 0),
        Update::Finished(Err(DISCONNECTED))
    );
}

#[test]
fn edit_targets_keep_request_order_and_need_independent_review() {
    use super::super::{markdown::Reference, proposal::Excerpt, source};
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    std::fs::write(root.join("test.rs"), "one\ntwo\nthree\nfour\nfive").unwrap();
    let target = |line: usize| {
        let reference = Reference {
            path: "test.rs".into(),
            line,
        };
        let original = source::load(root, &reference).unwrap();
        Excerpt::stage(original, reference, line - 1..=line - 1, true).unwrap()
    };
    let mut chat = Chat {
        project: Some(root.into()),
        ..Default::default()
    };
    for line in 1..=4 {
        chat.add_item(target(line)).unwrap();
        assert!(chat.add_item(target(line)).is_err());
    }
    assert!(chat.add_item(target(5)).is_err());
    for _ in 0..4 {
        chat.context.show_range(0., 1., 1.);
        assert!(chat.validate_send().is_err());
        chat.review_item();
    }
    assert!(chat.validate_send().is_ok());
    chat.next_item();
    let frame = Question {
        text: "go".into(),
        attachments: chat.request_items(),
    }
    .frame(0);
    assert_eq!(
        frame["edits"],
        serde_json::json!([
            "test.rs:1-1\none",
            "test.rs:2-2\ntwo",
            "test.rs:3-3\nthree",
            "test.rs:4-4\nfour"
        ])
    );
    chat.remove_item();
    assert!(!chat.approved());
}

#[test]
fn application_summary_is_checked_before_it_can_replace_anything() {
    let mut chat = Chat::default();
    for summary in [String::new(), "x".repeat(1025), "π".to_owned()] {
        assert!(
            chat.add_item(Attachment {
                summary,
                png_hex: None,
                selection: None
            })
            .is_err()
        );
        assert!(chat.attachment.is_none());
    }
    assert!(
        chat.add_item(Attachment {
            summary: "x".repeat(1024),
            png_hex: None,
            selection: None
        })
        .is_ok()
    );
}
