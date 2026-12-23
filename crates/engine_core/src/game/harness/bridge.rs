//! Mirrored in midi-evil app/harness/bridge.rs and insiculous_2d game/harness/bridge.rs.
//! A private child pipe owned by one worker. No provider work runs on the frame thread.

use std::process::{ChildStdin, Command, Stdio};
use std::{
    io::{BufRead, BufReader, Write},
    sync::Arc,
};

use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};

use serde_json::Value;

pub(super) const MAX_MESSAGE_BYTES: usize = 8192;
pub(super) const MAX_REPLY_BYTES: usize = 32768;
pub(super) const SCRIPT: &str = include_str!("harness_bridge.py");
const DISCONNECTED: &str = "Bridge disconnected. Retry to reconnect.";
const OFFLINE: &str = "Bridge offline. Check Python and your CLI login.";

type Answer = Result<String, &'static str>;

#[derive(Debug, PartialEq)]
enum Update {
    Delta(String),
    Finished(Answer),
}

#[derive(Clone)]
pub(super) enum Selection {
    Source(super::proposal::Excerpt),
    Diagnostics,
}

#[derive(Clone)]
pub(super) struct Attachment {
    pub selection: Option<Selection>,
    pub summary: String,
    pub png_hex: Option<Arc<str>>,
}

struct Question {
    text: String,
    attachment: Option<Attachment>,
}

impl Question {
    fn frame(&self, identifier: u32) -> Value {
        let mut frame = serde_json::json!({"id":identifier, "message":self.text});
        if let Some(attachment) = &self.attachment {
            if matches!(attachment.selection, Some(Selection::Diagnostics)) {
                frame["diagnostics"] = Value::from(attachment.summary.as_str());
                return frame;
            }
            if let Some(Selection::Source(source)) = &attachment.selection {
                frame["source"] =
                    serde_json::json!({"text":attachment.summary,"propose":source.propose});
                return frame;
            }
            frame["context"] = Value::from(attachment.summary.as_str());
            if let Some(image) = &attachment.png_hex {
                frame["png_hex"] = Value::from(image.as_ref());
            }
        }
        frame
    }
}

/// One pending question at a time. A failed turn leaves the draft available to retry.
#[derive(Default)]
pub(super) struct Chat {
    pub project: Option<std::path::PathBuf>,
    pub claude: bool,
    pub draft: String,
    // Keep the original text because a question can contain the transcript's delimiters.
    pub questions: std::collections::VecDeque<String>,
    pub recall_depth: usize,
    pub reading: Option<usize>,
    pub code: Option<usize>,
    pub undo: Option<Box<super::proposal::Undo>>,
    pub retained: Option<Box<super::retained::Retained>>,
    pub library: Option<super::library::Library>,
    pub attachment: Option<Attachment>,
    pub transcript: std::collections::VecDeque<String>,
    pub error: Option<&'static str>,
    pub pending: bool,
    pub partial: String,
    bridge: Option<Bridge>,
}

impl Chat {
    /// Depth zero restores the empty prompt. Only unedited recalls may be replaced.
    pub fn recall(&mut self, depth: usize) -> Option<String> {
        if self.pending || depth > self.questions.len() || depth == self.recall_depth {
            return None;
        }
        self.recall_depth = depth;
        Some(
            self.questions
                .get(self.questions.len() - depth)
                .cloned()
                .unwrap_or_default(),
        )
    }

    pub fn send(&mut self, reset: bool) {
        if self.pending {
            return;
        }
        if reset {
            *self = Self {
                project: self.project.take(),
                claude: self.claude,
                ..Self::default()
            };
            return;
        }
        if self.draft.trim().is_empty() {
            return;
        }
        if self.draft.len() > MAX_MESSAGE_BYTES {
            self.error = Some("Shorten your message to 8192 bytes.");
            return;
        }
        self.recall_depth = 0;
        self.select_reply(None);
        self.error = None;
        let question = Question {
            text: self.draft.clone(),
            attachment: self.attachment.clone(),
        };
        let history = self.history();
        match Bridge::start(self.project.clone(), self.claude, question, history) {
            Ok(bridge) => {
                self.bridge = Some(bridge);
                self.pending = true;
            }
            Err(error) => self.error = Some(error),
        }
    }

    pub fn history(&self) -> Vec<Value> {
        self.questions
            .iter()
            .zip(&self.transcript)
            .filter_map(|(question, turn)| {
                let answer = reply_text(question, turn)?;
                Some(serde_json::json!({"question":question, "answer":answer}))
            })
            .collect()
    }

    pub fn cancel(&mut self) {
        if self.pending {
            self.finish(Err("Cancelled. Draft kept."));
        }
    }

    /// Only completion may release the draft or trigger a reply announcement.
    pub fn poll(&mut self) -> bool {
        let Some(bridge) = &self.bridge else {
            return false;
        };
        let answer = loop {
            match bridge.answers.try_recv() {
                Ok(Update::Delta(text)) => self.partial.push_str(&text),
                Ok(Update::Finished(answer)) => break answer,
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => break Err(DISCONNECTED),
            }
        };
        self.finish(answer);
        true
    }

    pub fn record(&mut self, question: String, reply: &str) {
        if self.transcript.len() == 4 {
            self.transcript.pop_front();
            self.questions.pop_front();
        }
        self.transcript
            .push_back(format!("You\n{question}\n\nAssistant\n{reply}"));
        self.questions.push_back(question);
    }

    pub fn hide_attachment(&mut self) {
        if !(self.pending && self.excerpt().is_some_and(|source| source.propose)) {
            self.attachment = None;
        }
    }
    fn finish(&mut self, answer: Answer) {
        self.bridge = None;
        self.partial.clear();
        self.pending = false;

        match answer {
            Ok(reply) => {
                if let Some(source) = self.excerpt().cloned().filter(|source| source.propose) {
                    match source.review(&reply) {
                        Ok(mut review) => {
                            review.verify();
                            self.library = Some(super::library::Library::Review(Box::new(review)))
                        }
                        Err(error) => {
                            self.error = Some(error);
                            return;
                        }
                    }
                }
                self.attachment = None;
                let question = std::mem::take(&mut self.draft);
                self.record(question, &reply);
            }
            Err(error) => self.error = Some(error),
        }
    }
}

// Match the entire original question because either side may contain headings.
pub(super) fn reply_text<'a>(question: &str, turn: &'a str) -> Option<&'a str> {
    turn.strip_prefix("You\n")?
        .strip_prefix(question)?
        .strip_prefix("\n\nAssistant\n")
}

struct Bridge {
    // Dropping the receiver closes stdin even while the worker is blocked reading stdout.
    _input: Receiver<ChildStdin>,
    answers: Receiver<Update>,
}

impl Bridge {
    fn start(
        project: Option<std::path::PathBuf>,
        claude: bool,
        question: Question,
        history: Vec<Value>,
    ) -> Result<Self, &'static str> {
        let mut command = Command::new(if cfg!(windows) { "python" } else { "python3" });
        command.args(["-I", "-c", SCRIPT, "--panel", "--stream"]);
        if let Some(root) = project {
            command.current_dir(root);
        }
        if claude {
            command.arg("--claude");
        }
        let (hold, input) = mpsc::channel();
        let (outgoing, answers) = mpsc::channel();
        std::thread::Builder::new()
            .name("harness".into())
            .spawn(move || {
                let mut request = question.frame(0);
                request["history"] = Value::Array(history);
                if run(command, request, hold, &outgoing).is_err() {
                    let _ = outgoing.send(Update::Finished(Err(DISCONNECTED)));
                }
            })
            .map_err(|_| OFFLINE)?;
        Ok(Self {
            _input: input,
            answers,
        })
    }
}

fn run(
    mut command: Command,
    request: Value,
    hold: Sender<ChildStdin>,
    outgoing: &Sender<Update>,
) -> std::io::Result<()> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let result: std::io::Result<()> = (|| {
        let Some(mut input) = child.stdin.take() else {
            return Err(std::io::ErrorKind::BrokenPipe.into());
        };
        let Some(output) = child.stdout.take() else {
            return Err(std::io::ErrorKind::BrokenPipe.into());
        };
        writeln!(input, "{request}")?;
        if hold.send(input).is_err() {
            return Ok(());
        }
        drop(hold);
        let mut remaining = MAX_REPLY_BYTES;
        for line in BufReader::new(output).lines() {
            let update = decode(&line?, 0);
            if let Update::Delta(text) = &update {
                if text.len() > remaining {
                    break;
                }
                remaining -= text.len();
            }
            let done = matches!(update, Update::Finished(_));
            if outgoing.send(update).is_err() || done {
                return Ok(());
            }
        }
        Err(std::io::ErrorKind::UnexpectedEof.into())
    })();
    if result.is_err() {
        let _ = outgoing.send(Update::Finished(Err(DISCONNECTED)));
    }
    child.wait().map(|_| ())
}

fn decode(line: &str, identifier: u32) -> Update {
    decode_frame(line, identifier).unwrap_or_else(|error| Update::Finished(Err(error)))
}

fn decode_frame(line: &str, identifier: u32) -> Result<Update, &'static str> {
    let response: Value = serde_json::from_str(line).map_err(|_| DISCONNECTED)?;
    if response["id"] != identifier || response.as_object().map(|fields| fields.len()) != Some(2) {
        return Err(DISCONNECTED);
    }
    if let Some(code) = response["error"].as_str() {
        return Err(match code {
            "invalid_history" => "History rejected. Reset this chat before retrying.",
            "timeout" => "Request timed out.",
            "reply_too_large" => "Ask for a shorter reply.",
            "message_too_large" => "Shorten your message.",
            "claude_unavailable" => "Claude CLI missing. Install it or switch to Codex.",
            "claude_failed" => "Claude failed. Retry or check your login or API key.",
            _ => OFFLINE,
        });
    }
    if let Some(text) = response["delta"].as_str().filter(|text| !text.is_empty()) {
        return Ok(Update::Delta(text.to_owned()));
    }
    response["reply"]
        .as_str()
        .filter(|text| !text.trim().is_empty() && text.len() <= MAX_REPLY_BYTES)
        .map(|text| Update::Finished(Ok(text.to_owned())))
        .ok_or(DISCONNECTED)
}

#[cfg(test)]
mod tests {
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
                attachment: chat.attachment.clone(),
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
            attachment: None,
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
            attachment: chat.attachment.clone(),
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
}
