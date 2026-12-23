//! Native-only local Git worker. Assistant messages have no entry into this protocol.
use super::{project_files::Project, retained::directory_identity, test_runner::launcher_path};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver},
};
pub(super) struct Worker {
    pub result: Receiver<Outcome>,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    writing: bool,
}
impl Drop for Worker {
    fn drop(&mut self) {
        if !self.writing {
            self.cancel
                .store(true, std::sync::atomic::Ordering::Release);
        }
    }
}
pub(super) type Outcome = Result<Value, String>;

#[derive(Clone)]
pub(super) struct Scope {
    project: Project,
    root: PathBuf,
    identities: Value,
}
impl Scope {
    pub fn inspect(requested: Option<PathBuf>) -> Option<Self> {
        let project = Project::inspect(requested?).ok()?;
        let root = project
            .root
            .ancestors()
            .find(|path| path.join(".git").symlink_metadata().is_ok())?
            .to_owned();
        let identities = json!([
            directory_identity(&root)?,
            directory_identity(&project.root)?,
            directory_identity(&root.join(".git"))?
        ]);
        Some(Self {
            project,
            root,
            identities,
        })
    }
    pub fn source(&self) -> PathBuf {
        self.project.root.clone()
    }
    pub fn header(&self) -> String {
        format!(
            "Repository {}\nSource {}",
            self.root.to_string_lossy().escape_default(),
            self.project.root.to_string_lossy().escape_default()
        )
    }
    pub fn run(&self, mut request: Value) -> Result<Worker, String> {
        let scope = self.clone();
        let (send, receive) = mpsc::channel();
        let worker = Worker {
            result: receive,
            cancel: Default::default(),
            writing: matches!(
                request["operation"].as_str(),
                Some("commit" | "stage" | "unstage")
            ),
        };
        let cancel = worker.cancel.clone();
        std::thread::Builder::new()
            .name("local-git".into())
            .spawn(move || {
                let result = scope.execute(&mut request, &cancel).unwrap_or_else(|_| {
                    Err("Git worker failed. Inspect again before retrying.".into())
                });
                let _ = send.send(result);
            })
            .map_err(|_| "Cannot start Git worker.")?;
        Ok(worker)
    }
    fn execute(
        &self,
        request: &mut Value,
        cancel: &std::sync::atomic::AtomicBool,
    ) -> std::io::Result<Outcome> {
        if self.project.verify().is_err() {
            return Ok(Err("Source changed. Reopen Git.".into()));
        }
        request["root"] = json!(launcher_path(self.root.clone()));
        request["source"] = json!(launcher_path(self.project.root.clone()));
        request["roots"] = self.identities.clone();
        let bytes = serde_json::to_vec(request)?;
        if bytes.len() > 120_000 {
            return Ok(Err("Too much selected. Inspect fewer files.".into()));
        }
        let mut command = Command::new(if cfg!(windows) { "python" } else { "python3" });
        command
            .args(["-I", "-c", include_str!("local_git.py")])
            .current_dir(&self.root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let mut child = command.spawn()?;
        #[cfg(windows)]
        let _job = match super::test_runner::windows_job::contain(&child) {
            Ok(job) => job,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
        };
        const LIMIT: u64 = 2 * 1024 * 1024;
        let (Some(mut input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(Err("Git worker pipes unavailable. No request sent.".into()));
        };
        let (send, receive) = mpsc::channel();
        let pipes = std::thread::Builder::new()
            .name("git-pipes".into())
            .spawn(move || {
                let mut result = Vec::new();
                let written = input.write_all(&bytes);
                drop(input);
                if written.is_ok() && output.take(LIMIT + 1).read_to_end(&mut result).is_ok() {
                    let _ = send.send(result);
                }
            });
        let started = std::time::Instant::now();
        loop {
            if pipes.is_err()
                || cancel.load(std::sync::atomic::Ordering::Acquire)
                || started.elapsed().as_secs() >= 35
            {
                #[cfg(unix)]
                // The dedicated process group includes Git even if Python is waiting on a pipe.
                unsafe {
                    libc::kill(-(child.id() as i32), libc::SIGKILL);
                }
                let _ = child.kill();
                let _ = child.wait();
                return Ok(Err(
                    "Worker interrupted. Inspect HEAD and index before retrying.".into(),
                ));
            }
            match child.try_wait() {
                Ok(Some(status)) if status.success() => break,
                Ok(Some(_)) => {
                    return Ok(Err(
                        "Git failed. Inspect HEAD and index before retrying.".into()
                    ));
                }
                Ok(None) => std::thread::sleep(std::time::Duration::from_millis(20)),
                Err(error) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(error);
                }
            }
        }
        let Ok(output) = receive.recv_timeout(std::time::Duration::from_secs(1)) else {
            return Ok(Err("Incomplete Git result. Inspect again.".into()));
        };
        if output.len() > LIMIT as usize {
            return Ok(Err("Git result too large. Inspect again.".into()));
        }
        let reply: Value = serde_json::from_slice(&output)?;
        if let Some(reason) = reply["error"].as_str() {
            return Ok(Err(reason.into()));
        }
        Ok(Ok(reply))
    }
}
