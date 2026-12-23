//! Mirrored in MIDI Evil and the engine. Presentation never rewrites stored replies.
use super::replies::{Block, blocks};
use std::fmt;

#[derive(Debug, PartialEq)]
pub(super) enum Line<'a> {
    Heading(&'a str),
    Bullet(&'a str),
    Quote(&'a str),
    Plain(&'a str),
}

pub(super) fn style(line: &str) -> Line<'_> {
    let rest = line.trim_start_matches('#');
    if let Some(title) = rest
        .strip_prefix(' ')
        .filter(|_| (1..=6).contains(&(line.len() - rest.len())))
    {
        return Line::Heading(title);
    }
    if let Some(title) = line
        .strip_prefix("**")
        .and_then(|text| text.strip_suffix("**"))
        .filter(|text| !text.contains("**"))
    {
        return Line::Heading(title);
    }
    if let Some(body) = line.strip_prefix("> ") {
        return Line::Quote(body);
    }
    for prefix in ["- ", "* ", "+ "] {
        if let Some(item) = line.strip_prefix(prefix) {
            return Line::Bullet(item);
        }
    }
    Line::Plain(line)
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub(super) struct Reference {
    pub path: String,
    pub line: usize,
}

impl fmt::Display for Reference {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}:{}", self.path, self.line)
    }
}

fn parse(word: &str) -> Option<Reference> {
    let token = word
        .trim_start_matches(['`', '*', '"', '\'', '(', '['])
        .trim_end_matches(['`', '*', '"', '\'', ')', ']', ',', ';', '!', '.', ':', '?']);
    let token = token.strip_prefix("./").unwrap_or(token);
    let (path, line) =
        if let Some((path, number)) = token.split_once("#L").or_else(|| token.split_once(':')) {
            let line = if let Some((start, end)) = number.split_once('-') {
                let last = end.strip_prefix('L').unwrap_or(end).parse::<usize>().ok()?;
                let first = start.parse::<usize>().ok()?;
                if last < first {
                    return None;
                }
                first
            } else if let Some((line, column)) = number.split_once(':') {
                if column.parse::<usize>().ok()? == 0 {
                    return None;
                }
                line.parse().ok()?
            } else {
                number.parse().ok()?
            };
            (path, line)
        } else {
            (token, 1)
        };
    if path.contains(' ') {
        return None;
    }
    project_reference(path, line)
}

pub(super) fn project_reference(path: &str, line: usize) -> Option<Reference> {
    if line == 0
        || path.len() > 512
        || path
            .split('/')
            .any(|part| part.is_empty() || part.starts_with('.'))
        || !path
            .chars()
            .all(|letter| letter.is_alphanumeric() || "_-/. ".contains(letter))
    {
        return None;
    }
    let (_, extension) = path.rsplit_once('.')?;
    if !matches!(
        extension,
        "rs" | "py"
            | "md"
            | "toml"
            | "ron"
            | "wgsl"
            | "sh"
            | "js"
            | "ts"
            | "tsx"
            | "jsx"
            | "css"
            | "html"
            | "c"
            | "h"
            | "cpp"
            | "hpp"
            | "lua"
    ) {
        return None;
    }
    Some(Reference {
        path: path.into(),
        line,
    })
}

/// Show the actual destination separately, even for a misleading Markdown label.
pub(super) fn references(answer: &str) -> Vec<Reference> {
    let mut found = Vec::new();
    for block in blocks(answer) {
        let Block::Prose(text) = block else { continue };
        for line in text.lines() {
            let mut rest = line;
            while let Some((prefix, after)) = rest.split_once("](") {
                let Some((destination, suffix)) = after.split_once(')') else {
                    break;
                };
                if let Some((before, _)) = prefix.rsplit_once('[') {
                    collect(
                        before
                            .split_whitespace()
                            .chain(std::iter::once(destination)),
                        &mut found,
                    );
                } else {
                    collect(prefix.split_whitespace(), &mut found);
                }
                rest = suffix;
            }
            collect(rest.split_whitespace(), &mut found);
            if found.len() == 16 {
                return found;
            }
        }
    }
    found
}

fn collect<'a>(tokens: impl Iterator<Item = &'a str>, found: &mut Vec<Reference>) {
    for token in tokens {
        if found.len() == 16 {
            break;
        }
        if let Some(reference) = parse(token).filter(|target| !found.contains(target)) {
            found.push(reference)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compiler_columns_ranges_and_link_labels_resolve_to_the_start() {
        let refs = references(
            "src/main.rs:12:8 `src/lib.rs:4-8`? [see decoy.rs here](real.rs#L9-L12). `Cargo.toml`: file.rs? bad.rs:9-2",
        );
        assert_eq!(
            refs.iter().map(ToString::to_string).collect::<Vec<_>>(),
            [
                "src/main.rs:12",
                "src/lib.rs:4",
                "real.rs:9",
                "Cargo.toml:1",
                "file.rs:1"
            ]
        );
    }

    #[test]
    fn prose_styles_require_explicit_markers() {
        assert_eq!(style("## Overview"), Line::Heading("Overview"));
        assert_eq!(style("**Result**"), Line::Heading("Result"));
        assert_eq!(style("* item"), Line::Bullet("item"));
        assert_eq!(style("> caution"), Line::Quote("caution"));
        assert_eq!(style("#[derive]"), Line::Plain("#[derive]"));
    }
    #[test]
    fn only_prose_paths_are_links_and_labels_never_replace_destinations() {
        let source = "Read `src/lib.rs:42`, [other file](docs/notes.md#L3). src/lib.rs:42\n```\nsecret.rs\n```\nhttps://elsewhere/test.rs /etc/test.rs ../user.md .git/info.md x/../test.rs C:\\file.rs app.rs:0 file.rs:bad";
        assert_eq!(
            references(source),
            [
                Reference {
                    path: "src/lib.rs".into(),
                    line: 42
                },
                Reference {
                    path: "docs/notes.md".into(),
                    line: 3
                }
            ]
        );
    }
}
