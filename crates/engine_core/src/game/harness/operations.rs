//! Closed list of local Cargo operations. The launcher independently validates every argument.
use super::{retained::Roots, test_runner::launcher_path};
use std::time::Instant;

pub(super) const LABELS: [&str; 6] = [
    "Workspace tests",
    "Filtered tests",
    "Check",
    "Build",
    "Clippy · strict",
    "Formatting check",
];
const NAMES: [&str; 6] = ["test", "filtered", "check", "build", "clippy", "fmt"];

#[derive(Default)]
pub(super) struct Operation {
    pub choosing: bool,
    previous: Option<(usize, String, usize)>,
    pub choice: usize,
    pub filter: String,
    pub suggestion: String,
    pub started: Option<Instant>,
    pub page: usize,
}

impl Operation {
    pub fn menu_start(&mut self) {
        self.previous = Some((self.choice, self.filter.clone(), self.page));
        if self.filter.is_empty() {
            self.filter.clone_from(&self.suggestion);
        }
        self.choosing = true;
    }
    pub fn menu_cancel(&mut self) {
        if let Some((choice, filter, page)) = self.previous.take() {
            self.choice = choice;
            self.filter = filter;
            self.page = page;
        }
        self.choosing = false;
    }
    pub fn workspace_tests(&self) -> bool {
        self.choice == 0
    }
    pub fn label(&self) -> String {
        if self.choice == 1 {
            format!("Filtered tests · {}", self.filter)
        } else {
            LABELS[self.choice].into()
        }
    }
    pub fn menu(&self) -> String {
        let mut text = String::from("Development commands   /   Up or Down\n\n");
        for (index, label) in LABELS.iter().enumerate() {
            text.push_str(if index == self.choice { "> " } else { "  " });
            text.push_str(label);
            text.push('\n');
        }
        if self.choice == 1 {
            text.push_str(&format!(
                "\nName filter · {} / 96 bytes\n{}\nUse letters, digits, _ and ::",
                self.filter.len(),
                self.filter
            ));
        }
        if self.choice == 1 && self.filter.len() > 96 {
            text.push_str("\nToo long. Shorten the filter to 96 bytes.");
        } else if self.valid() {
            text.push_str("\nEnter previews the operation. No source rewrite.");
        } else {
            text.push_str("\nInvalid filter. Edit before previewing.");
        }
        text
    }
    pub fn choose(&mut self, forward: bool) {
        self.choice = if forward {
            (self.choice + 1) % LABELS.len()
        } else {
            (self.choice + LABELS.len() - 1) % LABELS.len()
        };
    }
    pub fn valid(&self) -> bool {
        self.choice < LABELS.len()
            && (self.choice != 1
                || self.filter.len() <= 96
                    && self.filter.split("::").all(|part| {
                        !part.is_empty()
                            && part
                                .bytes()
                                .all(|letter| letter.is_ascii_alphanumeric() || letter == b'_')
                    }))
    }
    pub fn accept(&mut self) -> bool {
        if !self.valid() {
            return false;
        }
        if self.choice != 1 {
            self.filter.clear();
        }
        self.previous = None;
        self.page = 0;
        self.choosing = false;
        true
    }
    pub fn args(&self) -> Vec<&str> {
        let name = NAMES[self.choice];
        if name == "fmt" {
            return vec!["cargo", "fmt", "--all", "--", "--check", "--color", "never"];
        }
        let mut args = vec![
            "cargo",
            if self.choice == 1 { "test" } else { name },
            "--workspace",
            "--locked",
            "--offline",
            "--color",
            "never",
        ];
        match name {
            "filtered" => args.push(&self.filter),
            "clippy" => args.extend(["--all-targets", "--", "-D", "warnings"]),
            "build" if cfg!(windows) => args.extend(["--target-dir", "target/f8-build"]),
            _ => {}
        }
        args
    }
    pub fn request(&self, roots: &Roots) -> String {
        serde_json::json!([
            NAMES[self.choice],
            self.filter,
            launcher_path(roots.workspace.clone()),
            launcher_path(roots.project.clone()),
            roots.workspace_identity,
            roots.project_identity,
            self.args()
        ])
        .to_string()
    }
    pub fn pages(&self, roots: &Roots) -> Vec<String> {
        let directory = launcher_path(roots.workspace.clone());
        let path = directory.to_string_lossy().escape_default().to_string();
        let mut pages = Vec::new();
        if path.len() > 80 {
            let mut part = String::new();
            for letter in directory.to_string_lossy().chars() {
                let escaped = letter.escape_default().to_string();
                if part.len() + escaped.len() > 140 {
                    pages.push(format!("Working directory · escaped, continued\n{part}"));
                    part.clear();
                }
                part.push_str(&escaped);
            }
            pages.push(format!("Working directory · escaped, continued\n{part}"));
        }
        let directory = if pages.is_empty() {
            path
        } else {
            "As reviewed on previous pages".into()
        };
        let seconds = match self.choice {
            2..=4 => 1800,
            5 => 180,
            _ => 600,
        };
        let command = self.args().join(" ");
        let preflight = "cargo locate-project --workspace --locked --offline";
        let warning = "Trusted code can write files and use network. Output stays local. Build artifacts may change.";
        if command.len() > 92 {
            pages.push(format!("Review arguments\n{command}"));
        }
        let command = if command.len() > 92 {
            format!("{} · arguments reviewed", LABELS[self.choice])
        } else {
            command
        };
        pages.push(format!("{command}\n{directory}\n\nFirst: {preflight}\nCARGO_NET_OFFLINE=true · {seconds}s\n{warning}"));
        pages
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn launcher_agrees_with_every_preview() {
        let script = concat!(
            include_str!("verification.py"),
            "\nprint(json.dumps([operation(*pair)[0] for pair in json.load(sys.stdin)]))"
        );
        let operations: Vec<_> = (0..LABELS.len())
            .map(|choice| Operation {
                choice,
                filter: if choice == 1 {
                    "suite::one".to_owned()
                } else {
                    String::new()
                },
                ..Default::default()
            })
            .collect();
        let request: Vec<_> = operations
            .iter()
            .map(|operation| (NAMES[operation.choice], &operation.filter))
            .collect();
        let mut child =
            std::process::Command::new(if cfg!(windows) { "python" } else { "python3" })
                .args(["-I", "-c", script])
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap();
        serde_json::to_writer(child.stdin.take().unwrap(), &request).unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        let commands: Vec<Vec<String>> = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            commands,
            operations.iter().map(Operation::args).collect::<Vec<_>>()
        );
    }
    #[test]
    fn filters_are_single_arguments_and_cannot_be_options() {
        let mut operation = Operation {
            choice: 1,
            choosing: true,
            ..Default::default()
        };
        for bad in [
            "", "::", "-p", "a b", "x:", ":x", "all::", "a/b", "x\n", "--help",
        ] {
            operation.filter = bad.into();
            assert!(!operation.accept() && operation.choosing);
        }
        operation.filter = "suite::check_value".into();
        assert!(operation.accept());
        assert_eq!(operation.args().last(), Some(&"suite::check_value"));
    }
}
