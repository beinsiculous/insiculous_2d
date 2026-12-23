//! Mirrored in the engine and MIDI Evil. Only selected lines can leave the test view.
use super::{diagnostics::Diagnostics, operations::Operation, retained::Roots};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};

const UNAVAILABLE: &str = "No Cargo.toml in the project or its parent.";
const FAILED: &str = "Could not run operation. Check Cargo and Python on PATH.";
#[cfg(test)]
const COMMAND: &str = "cargo test --workspace --locked --offline --color never";

// Windows canonicalization adds a verbatim prefix that command shims may reject.
pub(super) fn launcher_path(path: std::path::PathBuf) -> std::path::PathBuf {
    #[cfg(windows)]
    if let Some(normal) = path
        .to_str()
        .and_then(|text| text.strip_prefix(r"\\?\"))
        .filter(|text| text.encode_utf16().count() < 258)
    {
        if normal.as_bytes().get(1) == Some(&b':') {
            return normal.into();
        }
        if let Some(share) = normal.strip_prefix(r"UNC\") {
            return format!(r"\\{share}").into();
        }
    }
    path
}

pub(super) fn directory(root: &Path) -> Option<PathBuf> {
    if !root.is_dir() || root.to_str()?.chars().any(char::is_control) {
        return None;
    }
    root.ancestors()
        .take(2)
        .find(|path| {
            path.join("Cargo.toml")
                .symlink_metadata()
                .is_ok_and(|metadata| metadata.is_file())
        })
        .map(Path::to_owned)
}

pub(super) struct Tests {
    pub roots: Option<Box<Roots>>,
    pub operation: Operation,
    pub summary: Option<String>,
    pub cleared: bool,
    worker: Option<Receiver<String>>,
    ready: Option<Receiver<ChildStdin>>,
    input: Option<ChildStdin>,
    pub result: Option<Diagnostics>,
}

impl Tests {
    pub fn preview(project: Option<PathBuf>) -> Self {
        let roots = project.and_then(Roots::resolve).map(Box::new);
        Self {
            roots,
            operation: Operation::default(),
            summary: None,
            cleared: false,
            worker: None,
            ready: None,
            input: None,
            result: None,
        }
    }
    pub fn previous(&self) -> bool {
        self.result.as_ref().is_some_and(|result| result.previous)
    }
    pub fn current(&self) -> bool {
        self.roots.as_deref().is_some_and(Roots::current)
    }
    pub fn busy(&self) -> bool {
        self.worker.is_some()
    }
    pub fn confirming(&self) -> bool {
        !self.operation.choosing && self.roots.is_some() && !self.busy() && self.result.is_none()
    }
    pub fn instructions(&self) -> String {
        let Some(roots) = &self.roots else {
            return UNAVAILABLE.into();
        };
        if let Some(output) = &self.result {
            return output.output().text;
        }
        if self.operation.choosing {
            return self.operation.menu();
        }
        if self.busy() {
            let status = if self.ready.is_some() || self.input.is_some() {
                "Running or waiting for Cargo lock · F1 cancel"
            } else {
                "Cancelling…"
            };
            let elapsed = self
                .operation
                .started
                .map_or(0, |started| started.elapsed().as_secs());
            return format!("{}   {elapsed}s\n{status}", self.operation.args().join(" "));
        }
        let pages = self.operation.pages(roots);
        let mut text = pages[self.operation.page].clone();
        if pages.len() > 1 {
            text.push_str(&format!(
                "\nReview {} of {}",
                self.operation.page + 1,
                pages.len()
            ));
        }
        if self.cleared {
            text.push_str("\nPrevious results cleared.");
        }
        if let Some(summary) = &self.summary {
            text.push_str(&format!("\n{summary}"));
        }
        text
    }
    pub fn has_next_page(&self) -> bool {
        self.roots
            .as_ref()
            .is_some_and(|roots| self.operation.page + 1 < self.operation.pages(roots).len())
    }
    pub fn controls(&self) -> &'static [&'static str] {
        if self.operation.choosing {
            &["Up/Down select   Enter preview   Esc back"]
        } else if self.has_next_page() {
            &["F6 Next page   F2 Commands   Esc back"]
        } else {
            &["F6 Run    F2 Commands    Esc back"]
        }
    }
    pub fn target(&mut self) -> Option<(PathBuf, super::markdown::Reference)> {
        let roots = self.roots.as_ref()?;
        let target = self
            .result
            .as_mut()?
            .target(&roots.workspace, &roots.project)?;
        Some((roots.project.clone(), target))
    }
    pub fn action(&mut self, number: usize) {
        if number == 1 {
            self.ready = None;
            self.input = None;
            return;
        }
        if number != 6 || !self.confirming() {
            return;
        }
        let Some(roots) = self.roots.clone() else {
            return;
        };
        if !self.operation.valid() {
            return;
        }
        if self.has_next_page() {
            self.operation.page += 1;
            return;
        }
        self.operation.started = Some(std::time::Instant::now());
        let request = self.operation.request(&roots);
        let (hold, ready) = mpsc::channel();
        let (sender, worker) = mpsc::channel();
        if std::thread::Builder::new()
            .name("workspace-verification".into())
            .spawn(move || {
                if !roots.current() {
                    let _ = sender.send("Project moved. Reopen tests.".to_owned());
                    return;
                }
                // The previous view may already be gone while its child is shutting down.
                static ACTIVE: std::sync::Mutex<()> = std::sync::Mutex::new(());
                let Ok(permit) = ACTIVE.try_lock() else {
                    let _ = sender
                        .send("Another operation is active. Try again when it finishes.".into());
                    return;
                };
                let output =
                    run(&roots.workspace, hold, &request).unwrap_or_else(|_| FAILED.to_owned());
                drop(permit);
                let _ = sender.send(output);
            })
            .is_err()
        {
            self.record_output(FAILED.into());
            return;
        }
        self.worker = Some(worker);
        self.ready = Some(ready);
    }
    fn record_output(&mut self, output: String) {
        let mut result = Diagnostics::new(output);
        result.operation = self.operation.label();
        self.result = Some(result);
    }
    pub fn poll(&mut self) -> bool {
        let Some(worker) = &self.worker else {
            return false;
        };
        // The launcher waits for this byte. Closing the view before the next
        // frame drops the pipe without granting permission to start Cargo.
        if let Some(mut input) = self.ready.as_ref().and_then(|ready| ready.try_recv().ok()) {
            self.ready = None;
            if self.current() && input.write_all(b"1").is_ok() {
                self.input = Some(input);
            }
        }
        let cancelled = self.ready.is_none() && self.input.is_none();
        self.record_output(match worker.try_recv() {
            Ok(_) if cancelled => "Cancelled".into(),
            Ok(output) => output,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => FAILED.into(),
        });
        self.worker = None;
        self.ready = None;
        self.input = None;
        true
    }
}

fn run(root: &Path, hold: mpsc::Sender<ChildStdin>, request: &str) -> std::io::Result<String> {
    let mut child = Command::new(if cfg!(windows) { "python" } else { "python3" })
        .args(["-I", "-c", include_str!("verification.py"), request])
        .current_dir(launcher_path(root.to_owned()))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    #[cfg(windows)]
    let _job = match windows_job::contain(&child) {
        Ok(job) => job,
        Err(error) => {
            drop(child.stdin.take());
            let _ = child.wait();
            return Err(error);
        }
    };
    if let Some(input) = child.stdin.take() {
        let _ = hold.send(input);
    }
    let output = child.wait_with_output()?;
    if !output.status.success() || output.stdout.is_empty() {
        return Ok(FAILED.to_owned());
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .chars()
        .filter(|letter| !letter.is_control() || matches!(letter, '\n' | '\t'))
        .collect())
}

#[cfg(test)]
mod tests {
    fn review_directory(tests: &mut Tests) {
        while tests.has_next_page() {
            assert!(tests.instructions().contains("Working directory"));
            tests.action(6);
            assert!(!tests.busy());
        }
    }
    #[test]
    fn a_synchronous_failure_names_the_selected_operation() {
        let mut tests = Tests::preview(None);
        tests.operation.choice = 3;
        tests.record_output(FAILED.into());
        assert!(tests.instructions().contains("No Cargo.toml"));
        assert_eq!(tests.result.unwrap().operation, "Build");
    }
    use super::*;
    #[test]
    fn a_cancel_before_start_never_grants_the_launch_byte() {
        let temporary = tempfile::tempdir().unwrap();
        std::fs::write(temporary.path().join("Cargo.toml"), "[workspace]").unwrap();
        let mut tests = Tests::preview(Some(temporary.path().into()));
        review_directory(&mut tests);
        tests.action(6);
        tests.action(1);
        assert!(tests.input.is_none() && tests.ready.is_none());
        for _ in 0..400 {
            if tests.poll() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(tests.instructions().contains("Cancelled"));
    }

    #[test]
    fn preview_never_runs_or_expands_past_the_parent() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path();
        let child = root.join("examples");
        let nested = child.join("nested");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(root.join("Cargo.toml"), "[workspace]").unwrap();
        let mut tests = Tests::preview(Some(child.clone()));
        review_directory(&mut tests);
        assert!(tests.confirming() && tests.instructions().contains(COMMAND));
        assert_eq!(
            tests.roots.as_ref().unwrap().workspace,
            root.canonicalize().unwrap()
        );
        tests.action(1);
        assert!(!tests.busy());
        assert!(!Tests::preview(Some(nested)).confirming());
        std::fs::write(child.join("Cargo.toml"), "[workspace]").unwrap();
        tests.action(6);
        for _ in 0..200 {
            if tests.poll() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(tests.instructions().contains("Project moved"));
    }
}

#[cfg(windows)]
pub(super) mod windows_job {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
    use std::{io, process::Child, ptr};

    #[repr(C)]
    #[derive(Default)]
    struct BasicLimits {
        process_time: i64,
        job_time: i64,
        flags: u32,
        minimum_working_set: usize,
        maximum_working_set: usize,
        active_processes: u32,
        affinity: usize,
        priority: u32,
        scheduling: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct ExtendedLimits {
        basic: BasicLimits,
        io_counters: [u64; 6],
        memory_limits_and_peaks: [usize; 4],
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateJobObjectW(attributes: *const (), name: *const u16) -> RawHandle;
        fn SetInformationJobObject(
            job: RawHandle,
            class: u32,
            data: *const ExtendedLimits,
            size: u32,
        ) -> i32;
        fn AssignProcessToJobObject(job: RawHandle, process: RawHandle) -> i32;
    }

    // Assign the blocked launcher before it receives its start byte. Holding
    // the job until it exits also covers grandchildren that outlive Cargo.
    pub(in super::super) fn contain(child: &Child) -> io::Result<OwnedHandle> {
        const EXTENDED_LIMIT_INFORMATION: u32 = 9;
        const KILL_ON_JOB_CLOSE: u32 = 0x2000;
        let limits = ExtendedLimits {
            basic: BasicLimits {
                flags: KILL_ON_JOB_CLOSE,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: null requests a private unnamed job, transferred once to
        // OwnedHandle. Both handles and the C-layout limits live through the calls.
        unsafe {
            let handle = CreateJobObjectW(ptr::null(), ptr::null());
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            let job = OwnedHandle::from_raw_handle(handle);
            if SetInformationJobObject(
                handle,
                EXTENDED_LIMIT_INFORMATION,
                &limits,
                std::mem::size_of::<ExtendedLimits>() as u32,
            ) == 0
                || AssignProcessToJobObject(handle, child.as_raw_handle()) == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(job)
        }
    }
}

#[cfg(all(windows, test))]
mod job_tests {
    use super::*;
    use std::{io::Read, time::Duration};

    #[test]
    fn closing_job_releases_output_held_by_a_grandchild() {
        const ROLE: &str = "INSICULOUS_TEST_JOB_ROLE";
        let mut command = Command::new(std::env::current_exe().unwrap());
        command.arg("closing_job_releases_output_held_by_a_grandchild");
        match std::env::var(ROLE).as_deref() {
            Ok("helper") => {
                std::thread::sleep(Duration::from_secs(10));
                return;
            }
            Ok("launcher") => {
                let mut byte = [0];
                std::io::stdin().read_exact(&mut byte).unwrap();
                // The helper deliberately inherits stdout and outlives this process.
                let helper = command.env(ROLE, "helper").spawn().unwrap();
                drop(helper);
                return;
            }
            _ => {}
        }
        let mut launcher = command
            .env(ROLE, "launcher")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let job = windows_job::contain(&launcher).unwrap();
        launcher.stdin.take().unwrap().write_all(b"1").unwrap();
        let mut pipe = launcher.stdout.take().unwrap();
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(std::io::copy(&mut pipe, &mut std::io::sink()));
        });
        assert!(launcher.wait().unwrap().success());
        assert!(matches!(receiver.try_recv(), Err(TryRecvError::Empty)));
        drop(job);
        receiver
            .recv_timeout(Duration::from_secs(3))
            .unwrap()
            .unwrap();
    }
}
