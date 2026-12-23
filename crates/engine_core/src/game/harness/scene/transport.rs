//! One client per connection. Only the worker touches sockets or child pipes.
use crate::SceneEdit;
use serde::Deserialize;
use serde_json::Value;
use std::{
    io::{self, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Answer {
    pub version: u32,
    pub reply: String,
    pub position: Option<[f32; 2]>,
    pub edit: Option<SceneEdit>,
}

pub(super) fn ask(executable: PathBuf, request: Value) -> mpsc::Receiver<Option<Answer>> {
    let (sender, receiver) = mpsc::channel();
    let _ = std::thread::Builder::new().spawn(move || {
        let _ = sender.send(invoke(executable, request).ok());
    });
    receiver
}

fn invoke(executable: PathBuf, request: Value) -> io::Result<Answer> {
    // The adapter is trusted user code. The supervisor bounds a stalled turn.
    let mut child = Command::new(if cfg!(windows) { "python" } else { "python3" })
        .args(["-I", "-c", include_str!("invoke.py")])
        .arg(executable)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let write = child
        .stdin
        .take()
        .ok_or(io::ErrorKind::BrokenPipe)
        .and_then(|mut input| writeln!(input, "{request}").map_err(|error| error.kind()));
    let result = child.wait_with_output()?;
    write?;
    if !result.status.success() || result.stdout.len() > 32768 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(serde_json::from_slice(&result.stdout)?)
}

#[cfg(unix)]
pub(super) mod external {
    use super::*;
    use serde_json::json;
    use std::{
        fs::{self, DirBuilder},
        io::{BufRead, BufReader, Read},
        os::unix::{
            fs::DirBuilderExt,
            net::{UnixListener, UnixStream},
        },
        sync::{
            atomic::{AtomicBool, Ordering},
            Arc,
        },
        time::{Duration, Instant},
    };

    pub(in super::super) struct Request {
        pub inspect_scene: bool,
        pub proposal: Option<(Value, SceneEdit)>,
        pub channel: mpsc::Sender<Value>,
        pub connected: Arc<AtomicBool>,
    }

    pub(in super::super) struct Listener {
        pub incoming: mpsc::Receiver<Request>,
        directory: PathBuf,
        running: Arc<AtomicBool>,
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            self.running.store(false, Ordering::Release);
            let _ = fs::remove_file(self.directory.join("editor.sock"));
            let _ = fs::remove_dir(&self.directory);
        }
    }

    impl Listener {
        pub(in super::super) fn start(directory: PathBuf) -> io::Result<Self> {
            if !directory.is_absolute() {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            DirBuilder::new().mode(0o700).create(&directory)?;
            let (sender, incoming) = mpsc::sync_channel(1);
            let running = Arc::new(AtomicBool::new(true));
            let listener = Self {
                incoming,
                directory,
                running: running.clone(),
            };
            let socket = UnixListener::bind(listener.directory.join("editor.sock"))?;
            socket.set_nonblocking(true)?;
            std::thread::Builder::new().spawn(move || {
                while running.load(Ordering::Acquire) {
                    match socket.accept() {
                        Ok((stream, _)) => {
                            let _ = serve(stream, &sender, &running);
                        }
                        Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(50))
                        }
                        Err(_) => break,
                    }
                }
            })?;
            Ok(listener)
        }
    }

    #[derive(Deserialize)]
    #[serde(tag = "tool", deny_unknown_fields)]
    enum Operation {
        #[serde(rename = "inspect_scene")]
        Scene { version: u32 },
        #[serde(rename = "inspect_selection")]
        Inspect { version: u32 },
        #[serde(rename = "propose_edit")]
        Edit {
            version: u32,
            snapshot: u64,
            edit: SceneEdit,
        },
        #[serde(rename = "propose_move")]
        Move {
            version: u32,
            snapshot: u64,
            position: [f32; 2],
        },
    }

    fn serve(
        stream: UnixStream,
        sender: &mpsc::SyncSender<Request>,
        running: &AtomicBool,
    ) -> io::Result<()> {
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;
        stream.set_read_timeout(Some(Duration::from_secs(1)))?;
        let mut reader = BufReader::new(stream);
        let mut previous = None;
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let mut sequence = 0;
        while running.load(Ordering::Acquire) {
            let mut line = String::new();
            match reader.by_ref().take(4097).read_line(&mut line) {
                Err(error)
                    if line.is_empty()
                        && matches!(
                            error.kind(),
                            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                        ) =>
                {
                    continue
                }
                result => {
                    result?;
                }
            }
            if !line.ends_with('\n') || line.len() > 4096 {
                break;
            }
            let operation = serde_json::from_str::<Operation>(&line);
            let inspect_scene = matches!(operation, Ok(Operation::Scene { version: 1 }));
            let proposal = match operation {
                Ok(Operation::Scene { version: 1 }) => None,
                Ok(Operation::Inspect { version: 1 }) => None,
                Ok(Operation::Move {
                    version: 1,
                    snapshot,
                    position,
                }) if snapshot == sequence && previous.is_some() => previous
                    .take()
                    .map(|before| (before, SceneEdit::Move { position })),
                Ok(Operation::Edit {
                    version: 1,
                    snapshot,
                    edit,
                }) if snapshot == sequence && previous.is_some() => {
                    previous.take().map(|before| (before, edit))
                }
                _ => {
                    writeln!(
                        reader.get_mut(),
                        "{}",
                        json!({"error":"Invalid request or stale snapshot"})
                    )?;
                    continue;
                }
            };
            let inspecting = proposal.is_none();
            let connected = Arc::new(AtomicBool::new(true));
            let (channel, answer) = mpsc::channel();
            if sender
                .try_send(Request {
                    inspect_scene,
                    proposal,
                    channel,
                    connected: connected.clone(),
                })
                .is_err()
            {
                break;
            }
            let result = wait(&mut reader, answer, running);
            connected.store(false, Ordering::Release);
            let mut value = result?;
            if inspecting {
                sequence = NEXT.fetch_add(1, Ordering::Relaxed);
                previous = value
                    .get(if inspect_scene { "scene" } else { "selection" })
                    .cloned();
                if previous.is_some() {
                    value["snapshot"] = json!(sequence);
                }
            }
            writeln!(reader.get_mut(), "{value}")?;
        }
        Ok(())
    }

    fn wait(
        reader: &mut BufReader<UnixStream>,
        answer: mpsc::Receiver<Value>,
        running: &AtomicBool,
    ) -> io::Result<Value> {
        let start = Instant::now();
        reader
            .get_mut()
            .set_read_timeout(Some(Duration::from_millis(40)))?;
        while running.load(Ordering::Acquire) && start.elapsed() < Duration::from_secs(120) {
            match reader.fill_buf() {
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) => {}
                _ => break, // EOF or pipelining invalidates the one outstanding request.
            }
            match answer.try_recv() {
                Ok(value) => {
                    reader
                        .get_mut()
                        .set_read_timeout(Some(Duration::from_secs(1)))?;
                    return Ok(value);
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(_) => break,
            }
        }
        Err(io::ErrorKind::BrokenPipe.into())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::external::Listener;
    use std::os::unix::net::UnixStream;

    #[test]
    fn duplicate_listener_cannot_remove_the_first_editors_socket() {
        // A long TMPDIR can exceed sockaddr_un before the listener is exercised.
        let fixture = tempfile::tempdir_in("/tmp").unwrap();
        let directory = fixture.path().join("listener");
        let first = Listener::start(directory.clone()).unwrap();
        assert!(Listener::start(directory.clone()).is_err());
        let _connection = UnixStream::connect(directory.join("editor.sock")).unwrap();
        drop(first);
        assert!(!directory.exists());
    }
}
