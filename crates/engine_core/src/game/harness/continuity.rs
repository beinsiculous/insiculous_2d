//! Local session actions never start a provider or transfer attachments.
use super::bridge::{Chat, MAX_MESSAGE_BYTES};

pub(super) fn visible_path(path: &std::path::Path) -> String {
    let mut result = String::new();
    for letter in path.to_string_lossy().chars() {
        if letter.is_control() || super::context::hidden(letter) {
            result.extend(letter.escape_unicode());
        } else {
            result.push(letter);
        }
    }
    result
}

impl Chat {
    pub fn recovered(&mut self) {
        self.recovery = self.next_recovery.take();
        self.error = self
            .recovery
            .as_ref()
            .map(|_| "Another draft is parked. F5 then F4 after clearing this draft.");
    }

    pub fn assistant(&self) -> &'static str {
        if self.claude { "Claude" } else { "Codex" }
    }

    pub fn can_switch(&self, other: &Chat) -> bool {
        [self, other]
            .iter()
            .all(|chat| !chat.pending && chat.attachment.is_none() && chat.library.is_none())
    }

    pub fn chooser(&self, other: &Chat, root: &str, index: Option<usize>) -> String {
        let exchange = index.map_or_else(
            || "latest".to_string(),
            |number| format!("turn {}", number + 1),
        );
        let recovery = if self.next_recovery.is_some() {
            "\nF4    Recover first of two drafts to continue"
        } else if self.recovery.is_some() {
            "\nF4    Recover my previous project draft here"
        } else {
            ""
        };
        format!(
            "{}   ·   {} of 4 turns   ·   oldest expires\n{}\n\nF1    Switch to {} without sharing\nF2    Preview {exchange} for {}\nF3    Reuse question from {exchange}{recovery}\n\nCodex can read project files. Claude gets text.\nHistory is local until sent or manually saved.",
            self.assistant(),
            self.transcript.len(),
            root,
            other.assistant(),
            other.assistant()
        )
    }

    pub fn transfer(&self, other: &Chat, index: Option<usize>) -> Result<String, &'static str> {
        if !self.can_switch(other)
            || self.claude == other.claude
            || !other.draft.is_empty()
            || other.recovery.is_some()
            || !other.transcript.is_empty()
            || other.recall_depth != 0
        {
            return Err("Destination needs empty history, draft and recovery. F1 to inspect.");
        }
        let turn = self.turn(index)?;
        let exchange = self.transcript[turn]
            .replace("\r\n", "\n")
            .replace('\t', "    ");
        let message = format!("Continue this conversation.\n\n{exchange}");
        if message.len() > MAX_MESSAGE_BYTES
            || !message
                .chars()
                .all(|letter| letter == '\n' || letter.is_ascii_graphic() || letter == ' ')
        {
            return Err("Transfer needs printable ASCII up to 8192 bytes. F1 switches privately.");
        }
        Ok(message)
    }

    pub fn transfer_preview(&self, message: &str) -> String {
        let destination = if self.claude {
            "Claude · text only"
        } else {
            "Codex · project read access"
        };
        format!(
            "Draft for {destination}. Check for secrets.\nAnswers may quote attachments. F3 copies without sending.\n\n{message}"
        )
    }

    fn turn(&self, index: Option<usize>) -> Result<usize, &'static str> {
        index
            .or_else(|| self.transcript.len().checked_sub(1))
            .filter(|index| *index < self.transcript.len())
            .ok_or("No completed exchange yet.")
    }

    pub fn reuse(
        &self,
        index: Option<usize>,
        draft: &str,
        recover: bool,
    ) -> Result<String, &'static str> {
        if !draft.is_empty()
            || self.recall_depth != 0
            || self.pending
            || self.attachment.is_some()
            || self.library.is_some()
        {
            return Err("Clear the current draft and attachments first.");
        }
        let text = if recover {
            self.recovery.as_ref()
        } else {
            self.questions.get(self.turn(index)?)
        };
        text.filter(|value| !value.is_empty() && (recover || value.len() <= MAX_MESSAGE_BYTES))
            .cloned()
            .ok_or("No reusable draft within 8192 bytes.")
    }

    pub fn reset_preview(&self, root: &str, bytes: usize) -> String {
        let results =
            usize::from(self.retained.is_some()) + usize::from(self.verification.is_some());
        let previous = self.recovery.as_ref().map_or(0, String::len)
            + self.next_recovery.as_ref().map_or(0, String::len);
        format!(
            "Reset {} for this project?\n{root}\n\nDiscard draft ({bytes} bytes) and recovery ({previous} bytes)\n{} turns, {} staged items, {results} results, {} undo entries\nForget Git selection and subject. Staging stays in Git.\nSaved checkpoints and the other chat stay intact.\n\nF6    Confirm reset    Esc    Cancel",
            self.assistant(),
            self.transcript.len(),
            self.items().count(),
            self.undo.len()
        )
    }

    pub fn change_project(&mut self, draft: String) {
        let pending = self.pending;
        let mut previous = self.recovery.take();
        let mut next = self.next_recovery.take();
        // With two parked drafts both composers require recovery before new input.
        if !draft.is_empty() {
            if previous.is_none() {
                previous = Some(draft);
            } else {
                next = Some(draft);
            }
        }
        self.cancel();
        self.send(true);
        self.recovery = previous;
        self.next_recovery = next;
        self.error = Some(if pending {
            "Project changed. Reply cancelled. Question may have been sent. F5 then F4 to recover."
        } else if self.recovery.is_some() {
            "Project changed. F5 then F4 recovers your draft."
        } else {
            "Project changed. Started a separate chat."
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selected_exchange_isolated_from_history_and_recall() {
        let mut source = Chat::default();
        let mut other = Chat::default();
        other.claude = true;
        source.record("first".into(), "answer");
        source.record("secret".into(), "private");
        let message = source.transfer(&other, Some(0)).unwrap();
        assert_eq!(
            message,
            "Continue this conversation.\n\nYou\nfirst\n\nAssistant\nanswer"
        );
        other.draft = message;
        assert!(source.transfer(&other, None).is_err());
        other.change_project("parked".into());
        assert!(source.transfer(&other, None).is_err());
        assert_eq!(other.reuse(None, "", true).unwrap(), "parked");
        assert!(other.reuse(None, " ", true).is_err());
        assert!(!other.pending);
    }
    #[test]
    fn question_reuse_preserves_bytes_without_overwriting() {
        let mut chat = Chat::default();
        let mut original = "π\r\n\t\n\n".to_owned();
        original.push_str(&" ".repeat(MAX_MESSAGE_BYTES - original.len()));
        chat.record(original.clone(), "ok");
        chat.record("other".into(), "ok");
        assert_eq!(chat.reuse(Some(0), "", false).unwrap(), original);
        assert!(chat.reuse(Some(0), " ", false).is_err());
        chat.recall_depth = 1;
        assert!(chat.reuse(Some(0), "", false).is_err());
        chat.recall_depth = 0;
        chat.record(format!("{original}x"), "ok");
        assert!(chat.reuse(None, "", false).is_err());
    }
    #[test]
    fn recovery_allows_editing_not_sending_oversized_text() {
        let mut chat = Chat::default();
        let draft = "x".repeat(MAX_MESSAGE_BYTES + 1);
        chat.change_project(draft.clone());
        assert!(chat.reuse(None, "", true).is_ok_and(|text| text == draft));
        chat.draft = draft;
        chat.send(false);
        assert!(!chat.pending);
    }
    #[test]
    fn changing_projects_twice_must_keep_the_first_draft() {
        let mut chat = Chat::default();
        chat.change_project("first".into());
        chat.change_project("second".into());
        assert_eq!(chat.reuse(None, "", true).unwrap(), "first");
        chat.recovered();
        assert_eq!(chat.reuse(None, "", true).unwrap(), "second");
    }
    #[test]
    fn pending_question_is_marked_as_potentially_delivered() {
        let mut chat = Chat::default();
        chat.pending = true;
        chat.change_project("submitted".into());
        assert!(!chat.pending);
        assert!(chat.error.unwrap().contains("sent"));
    }
}
