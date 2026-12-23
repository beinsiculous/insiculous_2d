//! Bind the answer in request order before grouping changes by local file.
use super::{diff_rows, Excerpt, STALE};
use std::ops::Range;

const INVALID: &str = "Expected one JSON array with one string per target. Nothing changed.";

pub(super) struct Change {
    pub target: Excerpt,
    pub number: usize,
    pub bytes: Range<usize>,
    pub replacement: String,
    pub included: bool,
    rows: Vec<String>,
}

impl Excerpt {
    pub fn compatible(&self, other: &Self) -> Result<(), &'static str> {
        if self.root != other.root || !self.propose || !other.propose {
            return Err(STALE);
        }
        if self.original.path == other.original.path {
            if self.original.identity != other.original.identity
                || self.original.text != other.original.text
            {
                return Err(STALE);
            }
            if self.range.start() <= other.range.end() && other.range.start() <= self.range.end() {
                return Err("Edit ranges overlap. Select different lines.");
            }
        } else if self.original.identity == other.original.identity {
            return Err("Two paths refer to the same file.");
        }
        Ok(())
    }
}

impl Change {
    pub fn bind(
        target: Excerpt,
        number: usize,
        text: &str,
        deletion: bool,
    ) -> Result<Self, &'static str> {
        let text = if *target.range.start() == 0 && target.original.text.starts_with('\u{feff}') {
            text.strip_prefix('\u{feff}').unwrap_or(text)
        } else {
            text
        };
        if !target.propose
            || text.len() > 4096
            || text
                .chars()
                .any(|letter| letter.is_control() && !matches!(letter, '\n' | '\t'))
        {
            return Err("Invalid replacement. Check controls and the 4096-byte limit.");
        }
        let original = &target.original.text;
        let ending = if original.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let mut lines = original.split_inclusive('\n');
        let mut start: usize = lines
            .by_ref()
            .take(*target.range.start())
            .map(str::len)
            .sum();
        let end = start
            + lines
                .take(target.range.clone().count())
                .map(str::len)
                .sum::<usize>();
        if start == 0 && original.starts_with('\u{feff}') {
            start += '\u{feff}'.len_utf8();
        }
        let mut replacement = text.replace('\n', ending);
        if !deletion && original[start..end].ends_with('\n') {
            replacement.push_str(ending);
        }
        let mut rows = vec![format!(
            "Target {number}  lines {}–{}",
            target.range.start() + 1,
            target.range.end() + 1
        )];
        rows.extend(diff_rows(&original[start..end], &replacement));
        Ok(Self {
            rows,
            target,
            number,
            bytes: start..end,
            replacement,
            included: false,
        })
    }
    pub fn unchanged(&self) -> bool {
        self.target.original.text[self.bytes.clone()] == self.replacement
    }
    pub fn rows(&self) -> &[String] {
        &self.rows
    }
}

pub(super) fn parse(targets: Vec<Excerpt>, reply: &str) -> Result<Vec<Change>, &'static str> {
    if !(2..=4).contains(&targets.len()) || reply.len() > 32768 {
        return Err(INVALID);
    }
    let normalized = reply.replace("\r\n", "\n");
    let body = normalized.trim();
    let payload = body
        .strip_prefix("```json\n")
        .or_else(|| body.strip_prefix("```\n"))
        .and_then(|text| text.strip_suffix("\n```"))
        .unwrap_or(body);
    let answers: Vec<String> = serde_json::from_str(payload).map_err(|_| INVALID)?;
    if targets.len() != answers.len() || answers.iter().any(|answer| answer.len() > 4096) {
        return Err(INVALID);
    }
    for (index, target) in targets.iter().enumerate() {
        for earlier in &targets[..index] {
            target.compatible(earlier)?;
        }
    }
    targets
        .into_iter()
        .zip(answers)
        .enumerate()
        .map(|(index, (target, text))| {
            Change::bind(
                target,
                index + 1,
                &text.replace("\r\n", "\n"),
                text.is_empty(),
            )
        })
        .collect()
}

fn context(rows: &mut Vec<String>, line: &str) {
    // Context is local and bounded. Always distinguish it from replacement bytes.
    let escaped: String = line.escape_default().take(70).collect();
    let suffix = if line.escape_default().nth(70).is_some() {
        "…"
    } else {
        ""
    };
    for chunk in escaped.as_bytes().chunks(35) {
        rows.push(format!("  {}", String::from_utf8_lossy(chunk)));
    }
    if !suffix.is_empty() {
        rows.push("  … context shortened".into());
    }
}

pub(super) struct Composed {
    pub output: String,
    pub forward: Vec<String>,
    pub reverse: Vec<String>,
}

pub(super) fn compose(mut chosen: Vec<&Change>) -> Result<Composed, &'static str> {
    chosen.sort_by_key(|change| change.bytes.start);
    let first = chosen.first().ok_or("No changes selected.")?;
    let original = &first.target.original;
    let mut output = String::new();
    let mut forward = Vec::new();
    let mut reverse = Vec::new();
    let mut previous = 0;
    let chosen_count = chosen.len();
    for change in chosen {
        if change.target.original.path != original.path
            || change.target.original.identity != original.identity
            || change.bytes.start < previous
        {
            return Err(STALE);
        }
        let gap = &original.text[previous..change.bytes.start];
        output.push_str(gap);
        if let Some(line) = gap.split_inclusive('\n').next_back() {
            context(&mut forward, line);
            context(&mut reverse, line);
        }
        output.push_str(&change.replacement);
        forward.extend(
            change
                .rows()
                .iter()
                .skip(usize::from(chosen_count == 1))
                .cloned(),
        );
        if chosen_count > 1 {
            reverse.push(format!("Restore target {}", change.number));
        }
        reverse.extend(diff_rows(
            &change.replacement,
            &original.text[change.bytes.clone()],
        ));
        previous = change.bytes.end;
    }
    let tail = &original.text[previous..];
    output.push_str(tail);
    if let Some(line) = tail.split_inclusive('\n').next() {
        context(&mut forward, line);
        context(&mut reverse, line);
    }
    if output.len() > 512 * 1024 {
        return Err("Result exceeds preview limit.");
    }
    if output == original.text {
        return Err("No changes proposed.");
    }
    Ok(Composed {
        output,
        forward,
        reverse,
    })
}

#[cfg(test)]
mod tests {
    use super::super::super::{bridge::Selection, markdown::Reference, source::load};
    use super::*;
    use std::{fs, path::Path};
    fn target(root: &Path, path: &str, line: usize) -> Excerpt {
        let reference = Reference {
            path: path.into(),
            line,
        };
        let original = load(root, &reference).unwrap();
        let attachment = Excerpt::stage(original, reference, line - 1..=line - 1, true).unwrap();
        let Some(Selection::Source(excerpt)) = attachment.selection else {
            panic!()
        };
        excerpt
    }
    #[test]
    fn interleaved_targets_keep_order_and_untouched_bytes() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        fs::write(root.join("a.rs"), "\u{feff}first\r\nsecond\r\nend").unwrap();
        fs::write(root.join("b.rs"), "other\nunchanged\n").unwrap();
        let targets = vec![
            target(root, "a.rs", 2),
            target(root, "b.rs", 1),
            target(root, "a.rs", 1),
            target(root, "b.rs", 2),
        ];
        let changes = parse(targets, r#"["","  ✓","\tnew","unchanged"]"#).unwrap();
        assert!(changes[3].unchanged());
        let file = compose(vec![&changes[0], &changes[2]]).unwrap();
        assert_eq!(file.output, "\u{feff}\tnew\r\nend");
        assert_eq!(
            compose(vec![&changes[1]]).unwrap().output,
            "  ✓\nunchanged\n"
        );
        assert_eq!(
            compose(vec![&changes[2]]).unwrap().output,
            "\u{feff}\tnew\r\nsecond\r\nend"
        );
        assert_eq!(
            file.forward
                .iter()
                .filter(|row| row.contains("second"))
                .count(),
            1
        );
        assert!(file.reverse.iter().any(|row| row.contains("second")));
        assert!(compose(vec![&changes[0], &changes[1]]).is_err());
    }
    #[test]
    fn one_fence_and_crlf_preserve_interior_signature_characters() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        fs::write(root.join("a.rs"), "one\u{feff}x\r\ntwo").unwrap();
        let targets = vec![target(root, "a.rs", 1), target(root, "a.rs", 2)];
        let reply = "```json\r\n[\"a\\ufeffb\\r\\nc\",\"two\"]\r\n```";
        let changes = parse(targets.clone(), reply).unwrap();
        assert_eq!(changes[0].replacement, "a\u{feff}b\r\nc\r\n");
        assert!(parse(targets.clone(), &format!("{reply}\nextra")).is_err());
        assert!(parse(targets, &format!("{reply}\n{reply}")).is_err());
    }

    #[test]
    fn refuse_invalid_arrays_and_overlaps_before_writing() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        fs::write(root.join("a.rs"), "first\nsecond\nthird\nfourth").unwrap();
        let targets: Vec<_> = (1..=4).map(|line| target(root, "a.rs", line)).collect();
        for reply in [
            "null",
            "[]",
            r#"["a",1,"c","d"]"#,
            r#"["a","b","c","d"] extra"#,
        ] {
            assert!(parse(targets.clone(), reply).is_err());
        }
        assert!(parse(vec![targets[0].clone(); 2], r#"["a","b"]"#).is_err());
        let escaped = serde_json::to_string(&vec!["\t".repeat(4096); 4]).unwrap();
        assert_eq!(escaped.len(), 32781);
        assert!(parse(targets, &escaped).is_err());
    }
}
