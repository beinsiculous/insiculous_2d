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
    Diagnostics(Arc<()>),
}

#[derive(Clone)]
pub(super) struct Attachment {
    pub selection: Option<Selection>,
    pub summary: String,
    pub png_hex: Option<Arc<str>>,
}

struct Question {
    text: String,
    attachments: Vec<Attachment>,
}

impl Question {
    fn frame(&self, identifier: u32) -> Value {
        let mut frame = serde_json::json!({"id":identifier, "message":self.text});
        if self.attachments.len() > 1 && self.attachments.iter().all(|item| item.target().is_some())
        {
            frame["edits"] = Value::Array(
                self.attachments
                    .iter()
                    .map(|item| Value::from(item.summary.as_str()))
                    .collect(),
            );
            return frame;
        }
        if self.attachments.len() > 1 {
            frame["combined"] = Value::Bool(true);
        }
        for attachment in &self.attachments {
            if matches!(attachment.selection, Some(Selection::Diagnostics(_))) {
                frame["diagnostics"] = Value::from(attachment.summary.as_str());
                continue;
            }
            if let Some(Selection::Source(source)) = &attachment.selection {
                frame["source"] =
                    serde_json::json!({"text":attachment.summary,"propose":source.propose});
                continue;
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
    pub recovery: Option<String>,
    pub next_recovery: Option<String>,
    pub draft: String,
    // Keep the original text because a question can contain the transcript's delimiters.
    pub questions: std::collections::VecDeque<String>,
    pub recall_depth: usize,
    pub reading: Option<usize>,
    pub code: Option<usize>,
    pub undo: Vec<super::proposal::Undo>,
    pub git_selection: super::changes::Selection,
    pub verification: Option<Box<super::retained::Retained>>,
    pub retained: Option<Box<super::retained::Retained>>,
    pub library: Option<super::library::Library>,
    pub attachment: Option<Attachment>,
    pub context: super::context::Context,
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
        if let Err(error) = self.validate_send() {
            self.error = Some(error);
            return;
        }
        self.recall_depth = 0;
        self.select_reply(None);
        self.error = None;
        let question = Question {
            text: self.draft.clone(),
            attachments: self.request_items(),
        };
        let history = self.history();
        match Bridge::start(
            self.project.clone(),
            self.claude,
            question,
            history,
            self.context.origin.clone(),
        ) {
            Ok(bridge) => {
                self.bridge = Some(bridge);
                self.pending = true;
            }
            Err(error) => {
                self.context.invalidate();
                self.error = Some(error);
            }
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
            self.clear_items();
        }
    }
    fn finish(&mut self, answer: Answer) {
        self.bridge = None;
        self.partial.clear();
        self.pending = false;

        match answer {
            Ok(reply) => {
                if self.editing() {
                    match super::proposal::Workflow::propose(
                        self.request_items(),
                        &reply,
                        self.draft.clone(),
                    ) {
                        Ok(review) => {
                            self.library = Some(super::library::Library::Review(Box::new(review)))
                        }
                        Err(error) => {
                            self.error = Some(error);
                            return;
                        }
                    }
                }
                self.clear_items();
                let question = std::mem::take(&mut self.draft);
                self.record(question, &reply);
            }
            Err(error) => {
                self.context.invalidate();
                self.error = Some(error);
            }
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
        origin: Option<super::context::Origin>,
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
                if let Some(error) = question
                    .attachments
                    .iter()
                    .filter_map(Attachment::target)
                    .find_map(|target| target.current().err())
                {
                    let _ = outgoing.send(Update::Finished(Err(error)));
                    return;
                }
                let mut request = question.frame(0);
                request["history"] = Value::Array(history);
                if origin.as_ref().is_some_and(|origin| !origin.current()) {
                    let _ = outgoing.send(Update::Finished(Err("Project changed. Nothing sent.")));
                    return;
                }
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
    let rejected_frame =
        response.get("id") == Some(&Value::Null) && response["error"] == "frame_too_large";
    if (!rejected_frame && response["id"] != identifier)
        || response.as_object().map(|fields| fields.len()) != Some(2)
    {
        return Err(DISCONNECTED);
    }
    if let Some(code) = response["error"].as_str() {
        return Err(match code {
            "invalid_image" => "Image rejected. Remove it or capture again.",
            "invalid_context" => "Context rejected. Review attachments and sizes.",
            "invalid_request" | "frame_too_large" => {
                "Request rejected. Review the draft and attachments."
            }
            "empty_reply" => "Empty reply. Retry or switch assistants.",
            "provider_failed" => "Provider failed. Retry or check CLI login.",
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
#[path = "bridge_tests.rs"]
mod tests;
