//! Shared by the engine and MIDI Evil. Only completed assistant text gets presentation markup.
use super::bridge::{Chat, reply_text};

impl Chat {
    pub fn answer(&self, index: usize) -> Option<&str> {
        reply_text(self.questions.get(index)?, self.transcript.get(index)?)
    }

    /// Enter from the newest answer. Advancing past it restores the whole transcript.
    pub fn browse(&mut self, older: bool) -> bool {
        let count = self.questions.len();
        if self.pending || self.attachment.is_some() || count == 0 {
            return false;
        }
        let next = match (self.reading, older) {
            (None, true) => Some(count - 1),
            (Some(index), true) => Some(index.saturating_sub(1)),
            (Some(index), false) if index + 1 < count => Some(index + 1),
            _ => None,
        };
        if self.reading == next || next.is_some_and(|index| self.answer(index).is_none()) {
            return false;
        }
        self.select_reply(next);
        true
    }

    pub fn select_reply(&mut self, index: Option<usize>) {
        self.reading = index;
        self.code = None;
    }

    pub fn cycle_code(&mut self) -> bool {
        let Some(answer) = self.reading.and_then(|index| self.answer(index)) else {
            return false;
        };
        let count = snippets(answer).count();
        if count == 0 {
            return false;
        }
        let next = self.code.map_or(0, |index| index + 1);
        self.code = (next < count).then_some(next);
        true
    }

    pub fn snippet(&self) -> Option<(&str, &str)> {
        let index = self.code?;
        snippets(self.answer(self.reading?)?).nth(index)
    }

    pub fn position(&self) -> Option<String> {
        let index = self.reading?;
        if let Some(code) = self.code {
            return Some(format!(
                "Reply {} / Code {} of {}",
                index + 1,
                code + 1,
                snippets(self.answer(index)?).count()
            ));
        }
        Some(format!("Reply {} of {}", index + 1, self.questions.len()))
    }
}

fn snippets(answer: &str) -> impl Iterator<Item = (&str, &str)> {
    blocks(answer).into_iter().filter_map(|block| match block {
        Block::Code { language, text } if !text.trim().is_empty() => Some((language, text)),
        _ => None,
    })
}

#[derive(Debug, PartialEq)]
pub(super) enum Block<'a> {
    Prose(&'a str),
    Code { language: &'a str, text: &'a str },
}

/// Keep the original slices for display. Unclosed fences stop at this answer's boundary.
pub(super) fn blocks(answer: &str) -> Vec<Block<'_>> {
    let mut blocks = Vec::new();
    let mut fence = None;
    let mut start = 0;
    let mut offset = 0;
    for line in answer.split_inclusive('\n') {
        let end = offset + line.len();
        let trimmed = line.trim_start_matches(' ');
        if line.len() - trimmed.len() <= 3 {
            if let Some((marker, length, language)) = fence {
                let rest = trimmed.trim_start_matches(marker);
                if trimmed.len() - rest.len() >= length && rest.trim().is_empty() {
                    blocks.push(Block::Code {
                        language,
                        text: &answer[start..offset],
                    });
                    start = end;
                    fence = None;
                }
            } else if let Some(marker @ ('`' | '~')) = trimmed.chars().next() {
                let rest = trimmed.trim_start_matches(marker);
                let length = trimmed.len() - rest.len();
                if length >= 3 && (marker != '`' || !rest.contains('`')) {
                    if start < offset {
                        blocks.push(Block::Prose(&answer[start..offset]));
                    }
                    fence = Some((
                        marker,
                        length,
                        rest.split_whitespace().next().unwrap_or_default(),
                    ));
                    start = end;
                }
            }
        }
        offset = end;
    }
    if let Some((_, _, language)) = fence {
        blocks.push(Block::Code {
            language,
            text: &answer[start..],
        });
    } else if start < answer.len() {
        blocks.push(Block::Prose(&answer[start..]));
    }
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_cycle_skips_empty_blocks_preserves_raw_bytes_and_resets() {
        let mut chat = Chat::default();
        for _ in 0..2 {
            chat.questions.push_back("q".into());
            chat.transcript.push_back(
                "You\nq\n\nAssistant\n~~~\n~~~\n```rust\n\tfirst\r\n```\n~~~\n  last".into(),
            );
        }
        assert!(chat.browse(true));
        assert!(chat.cycle_code());
        assert_eq!(chat.snippet(), Some(("rust", "\tfirst\r\n")));
        assert!(chat.cycle_code());
        assert_eq!(chat.snippet(), Some(("", "  last")));
        assert!(chat.cycle_code());
        assert_eq!(chat.snippet(), None);
        chat.cycle_code();
        chat.browse(true);
        assert_eq!(chat.code, None);
    }

    #[test]
    fn fences_preserve_whitespace_and_require_matching_closers() {
        let answer = "Hi ♬\n````rust example\r\n\tcall();\n```\n````\nafter\n~~~\n  end";
        assert_eq!(
            blocks(answer),
            [
                Block::Prose("Hi ♬\n"),
                Block::Code {
                    language: "rust",
                    text: "\tcall();\n```\n"
                },
                Block::Prose("after\n"),
                Block::Code {
                    language: "",
                    text: "  end"
                }
            ]
        );
        assert_eq!(blocks("inline ```a```"), [Block::Prose("inline ```a```")]);
    }

    #[test]
    fn browsing_keeps_recall_and_draft_separate_from_original_answers() {
        let mut chat = Chat::default();
        for number in 1..=4 {
            chat.questions.push_back("why\n\nAssistant\n?".into());
            chat.transcript.push_back(format!(
                "You\nwhy\n\nAssistant\n?\n\nAssistant\n{number}\n\nAssistant\n\t♬"
            ));
        }
        chat.recall_depth = 2;
        chat.draft.push_str("keep");
        for index in (0..4).rev() {
            assert!(chat.browse(true));
            assert_eq!(chat.reading, Some(index));
        }
        assert!(!chat.browse(true));
        assert_eq!(chat.answer(0), Some("1\n\nAssistant\n\t♬"));
        for _ in 0..4 {
            assert!(chat.browse(false));
        }
        assert_eq!(chat.reading, None);
        assert_eq!(chat.draft, "keep");
        assert_eq!(chat.recall_depth, 2);
        chat.pending = true;
        assert!(!chat.browse(true));
        chat.pending = false;
        chat.browse(true);
        chat.send(true);
        assert_eq!(chat.reading, None);
    }
}
