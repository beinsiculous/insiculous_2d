//! Mirrored in midi-evil app/harness/bridge.rs and insiculous_2d game/harness/bridge.rs.
//! A private child pipe owned by one worker. No provider work runs on the frame thread.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};

use serde_json::Value;

const SCRIPT: &str = include_str!("harness_bridge.py");
const DISCONNECTED: &str = "Bridge disconnected. Context cleared. Retry to reconnect.";
const OFFLINE: &str = "Bridge offline. Check Python and your CLI login.";

type Answer = Result<String, &'static str>;

#[derive(Clone)]
pub(super) struct Attachment {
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
    pub attachment: Option<Attachment>,
    pub transcript: std::collections::VecDeque<String>,
    pub error: Option<&'static str>,
    pub pending: bool,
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
            // Dropping the idle pipe also discards the provider history, even if offline.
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
        if self.draft.len() > 8192 {
            self.error = Some("Shorten your message to 8192 bytes.");
            return;
        }
        self.recall_depth = 0;
        self.error = None;
        let question = Question {
            text: self.draft.clone(),
            attachment: self.attachment.clone(),
        };
        let question = if let Some(bridge) = &self.bridge {
            match bridge.requests.send(question) {
                Ok(()) => {
                    self.pending = true;
                    return;
                }
                Err(failed) => failed.0,
            }
        } else {
            question
        };
        self.bridge = None;
        self.transcript.clear();
        self.questions.clear();
        match Bridge::start(self.project.clone(), self.claude) {
            Ok(bridge) if bridge.requests.send(question).is_ok() => {
                self.bridge = Some(bridge);
                self.pending = true;
            }
            _ => self.error = Some(DISCONNECTED),
        }
    }

    pub fn poll(&mut self) -> bool {
        if !self.pending {
            return false;
        }
        let Some(answer) = self.bridge.as_ref().and_then(Bridge::poll) else {
            return false;
        };
        self.finish(answer);
        true
    }

    fn finish(&mut self, answer: Answer) {
        self.pending = false;
        if answer.is_ok() {
            self.attachment = None;
        }
        match answer {
            Ok(reply) => {
                if self.transcript.len() == 4 {
                    self.transcript.pop_front();
                    self.questions.pop_front();
                }
                self.transcript
                    .push_back(format!("You\n{}\n\nAssistant\n{reply}", self.draft));
                self.questions.push_back(std::mem::take(&mut self.draft));
            }
            Err(error) => {
                if error == DISCONNECTED {
                    self.bridge = None;
                    self.transcript.clear();
                    self.questions.clear();
                }
                self.error = Some(error);
            }
        }
    }
}

struct Bridge {
    requests: Sender<Question>,
    answers: Receiver<Answer>,
}

impl Bridge {
    fn start(project: Option<std::path::PathBuf>, claude: bool) -> Result<Self, &'static str> {
        let mut command = Command::new(if cfg!(windows) { "python" } else { "python3" });
        command.args(["-I", "-c", SCRIPT, "--panel"]);
        if let Some(root) = project {
            command.current_dir(root);
        }
        if claude {
            command.arg("--claude");
        }
        let (requests, incoming) = mpsc::channel();
        let (outgoing, answers) = mpsc::channel();
        std::thread::Builder::new()
            .name("harness".into())
            .spawn(move || {
                if run(command, incoming, &outgoing).is_err() {
                    let _ = outgoing.send(Err(DISCONNECTED));
                }
            })
            .map_err(|_| OFFLINE)?;
        Ok(Self { requests, answers })
    }

    fn poll(&self) -> Option<Answer> {
        match self.answers.try_recv() {
            Ok(answer) => Some(answer),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(DISCONNECTED)),
        }
    }
}

fn run(
    mut command: Command,
    incoming: Receiver<Question>,
    outgoing: &Sender<Answer>,
) -> std::io::Result<()> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let result = (|| {
        let Some(mut input) = child.stdin.take() else {
            return Err(std::io::ErrorKind::BrokenPipe.into());
        };
        let Some(output) = child.stdout.take() else {
            return Err(std::io::ErrorKind::BrokenPipe.into());
        };
        let mut lines = BufReader::new(output).lines();
        for (identifier, message) in (0_u32..).zip(incoming) {
            let request = message.frame(identifier);
            writeln!(input, "{request}")?;
            let Some(line) = lines.next() else {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            };
            let response = decode(&line?, identifier);
            let disconnected = response == Err(DISCONNECTED);
            if outgoing.send(response).is_err() || disconnected {
                break;
            }
        }
        Ok(())
    })();
    let _ = child.wait();
    result
}

fn decode(line: &str, identifier: u32) -> Answer {
    let response: Value = serde_json::from_str(line).map_err(|_| DISCONNECTED)?;
    if response["id"] != identifier || response.as_object().map(|fields| fields.len()) != Some(2) {
        return Err(DISCONNECTED);
    }
    if let Some(code) = response["error"].as_str() {
        return Err(match code {
            "timeout" => "Request timed out.",
            "reply_too_large" => "Ask for a shorter reply.",
            "message_too_large" => "Shorten your message.",
            "claude_unavailable" => "Claude CLI missing. Install it or switch to Codex.",
            "claude_failed" => "Claude failed. Retry or check your login or API key.",
            _ => OFFLINE,
        });
    }
    response["reply"]
        .as_str()
        .filter(|text| !text.trim().is_empty())
        .map(str::to_owned)
        .ok_or(DISCONNECTED)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recall_keeps_only_the_four_most_recent_answers_and_returns_to_blank() {
        let mut chat = Chat::default();
        for number in 1..=5 {
            chat.draft = number.to_string();
            chat.finish(Ok("answer".into()));
        }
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
        let (requests, incoming) = mpsc::channel();
        let (outgoing, answers) = mpsc::channel();
        drop((incoming, outgoing));
        let mut chat = Chat {
            bridge: Some(Bridge { requests, answers }),
            pending: true,
            ..Default::default()
        };
        chat.transcript.push_back("previous".into());
        chat.questions.push_back("previous".into());
        chat.draft.push_str("retry");
        assert!(chat.poll());
        assert!(chat.bridge.is_none() && chat.transcript.is_empty());
        assert!(chat.questions.is_empty());
        assert_eq!(chat.draft, "retry");
        chat.send(true);
        assert!(chat.draft.is_empty() && chat.error.is_none() && chat.bridge.is_none());
    }

    #[test]
    fn replies_must_match_the_request_and_kind() {
        let line = r#"{"id":2,"reply":"save"}"#;
        assert_eq!(decode(line, 2), Ok("save".into()));
        assert_eq!(decode(line, 1), Err(DISCONNECTED));
        for malformed in [
            "{",
            r#"{"id":2,"reset":true}"#,
            r#"{"id":2,"reply":""}"#,
            r#"{"id":2,"reply":"ok","error":"timeout"}"#,
        ] {
            assert_eq!(decode(malformed, 2), Err(DISCONNECTED));
        }
        assert_eq!(
            decode(r#"{"id":2,"error":"timeout"}"#, 2),
            Err("Request timed out.")
        );
    }
}
