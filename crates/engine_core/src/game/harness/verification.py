"""Predefined local Cargo operations, isolated from assistant traffic."""
from contextlib import contextmanager
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import sys
import threading
import time

interrupted = False
DRAIN_SECONDS = 0.5
PREFLIGHT = ["cargo", "locate-project", "--workspace", "--locked", "--offline"]


def interrupt_panel(signum, frame):
    global interrupted
    interrupted = True


def stop_provider(process):
    # Windows children are contained in a kill-on-close job owned by the Rust worker.
    if os.name == "posix":
        try:
            os.killpg(process.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
    else:
        process.kill()


def operation(name, selection):
    if name == "fmt" and not selection:
        return ["cargo", "fmt", "--all", "--", "--check", "--color", "never"], 180
    if name not in ("test", "filtered", "build", "check", "clippy"):
        raise ValueError
    args = ["cargo", "test" if name == "filtered" else name,
            "--workspace", "--locked", "--offline", "--color", "never"]
    if name == "filtered":
        if len(selection) > 96 or not re.fullmatch(r"[A-Za-z0-9_]+(?:::[A-Za-z0-9_]+)*", selection):
            raise ValueError
        args.append(selection)
    elif selection:
        raise ValueError
    if name == "clippy":
        args.extend(["--all-targets", "--", "-D", "warnings"])
    if os.name == "nt" and name == "build":
        args.extend(["--target-dir", "target/f8-build"])
    return args, 1800 if name in ("build", "clippy", "check") else 600


@contextmanager
def reservation(workspace, identity):
    if os.name == "nt":
        import ctypes
        kernel = ctypes.WinDLL("kernel32", use_last_error=True)
        kernel.CreateMutexW.restype = ctypes.c_void_p
        name = f"Local\\insiculous-f8-{identity[0]}-{identity[1]}"
        ctypes.set_last_error(0)
        handle = kernel.CreateMutexW(None, False, name)
        exists = ctypes.get_last_error() == 183
        try:
            if not handle:
                raise RuntimeError("workspace lock unavailable")
            if exists:
                raise BlockingIOError
            yield
        finally:
            if handle:
                kernel.CloseHandle(ctypes.c_void_p(handle))
    else:
        import fcntl
        try:
            descriptor = os.open(workspace, os.O_RDONLY | os.O_DIRECTORY)
        except OSError as error:
            raise RuntimeError("workspace lock unavailable") from error
        try:
            try:
                fcntl.flock(descriptor, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                raise
            except OSError as error:
                raise RuntimeError("workspace lock unavailable") from error
            yield
        finally:
            os.close(descriptor)


def identity(path):
    metadata = path.stat()
    return [metadata.st_dev, metadata.st_ino]


class TestTotals:
    """Count complete libtest summaries even if they scroll out of the diagnostic tail."""
    def __init__(self):
        self.partial = b""
        self.executed = 0

    def consume(self, chunk):
        lines = (self.partial + chunk).split(b"\n")
        self.partial = lines.pop()[-512:]
        for line in lines:
            match = re.match(rb"^test result: ok\. ([0-9]{1,10}) passed; 0 failed;", line)
            if match:
                self.executed += int(match[1])


def cargo_output(command, closed, timeout, *, locating=False, filtered=False):
    """Keep only the diagnostic tail, even if a helper outlives Cargo."""
    output = bytearray()
    totals = TestTotals()
    lock = threading.Lock()
    finished = threading.Event()
    truncated = False

    def capture(pipe):
        nonlocal truncated
        try:
            with pipe:
                while chunk := os.read(pipe.fileno(), 8192):
                    if filtered:
                        totals.consume(chunk)
                    with lock:
                        output.extend(chunk)
                        if len(output) > 16384:
                            truncated = True
                            del output[:-16384]
        except OSError:
            return
        finished.set()

    if interrupted or closed.is_set():
        return "Cancelled", b""
    errors = subprocess.DEVNULL if locating else subprocess.STDOUT
    with subprocess.Popen(command, env=dict(os.environ, CARGO_NET_OFFLINE="true"), stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                          stderr=errors, start_new_session=os.name == "posix") as process:
        deadline = time.monotonic() + timeout
        try:
            pipe = os.fdopen(os.dup(process.stdout.fileno()), "rb", buffering=0)
            threading.Thread(target=capture, args=(pipe,), daemon=True).start()
            while process.poll() is None:
                if interrupted or closed.is_set() or time.monotonic() >= deadline:
                    stop_provider(process)
                    status = "Cancelled" if closed.is_set() or interrupted else "Timed out"
                    break
                try:
                    process.wait(timeout=0.1)
                except subprocess.TimeoutExpired:
                    continue
            else:
                status = "Passed" if process.returncode == 0 else f"Failed (exit {process.returncode})"
            drained = finished.wait(DRAIN_SECONDS)
            if not drained and os.name == "posix":
                stop_provider(process)
        except BaseException:
            stop_provider(process)
            raise
    with lock:
        if filtered and status == "Passed" and not totals.executed:
            status = "No matching test verified" if drained else "Test count unknown"
        if truncated or not drained:
            status += " · partial output"
        return status, bytes(output)


def verify(request, closed):
    name, selection, workspace, project, workspace_id, project_id, expected = request
    command, seconds = operation(name, selection)
    workspace, project = Path(workspace), Path(project)
    manifest = workspace / "Cargo.toml"

    def current():
        return (workspace.is_absolute() and project.is_absolute()
                and workspace == Path.cwd() and project in (workspace, workspace / project.name)
                and workspace.resolve(strict=True) == workspace and project.resolve(strict=True) == project
                and identity(workspace) == workspace_id and identity(project) == project_id
                and not manifest.is_symlink() and manifest.is_file())

    if command != expected or not current():
        print("Project or operation changed. Reopen commands.")
        return
    with reservation(workspace, workspace_id):
        if not current():
            print("Project moved. Reopen commands.")
            return
        status, data = cargo_output(PREFLIGHT, closed, 15, locating=True)
        if interrupted or closed.is_set():
            print("Cancelled")
            return
        if status != "Passed" or Path(json.loads(data)["root"]).resolve(strict=True) != manifest:
            print("Operation blocked. Open the Cargo workspace root and try again.")
            return
        if not current():
            print("Project moved. Reopen commands.")
            return
        status, output = cargo_output(command, closed, seconds, filtered=name == "filtered")
        sys.stdout.buffer.write(status.encode() + b"\n" + output)


def main():
    if len(sys.argv) != 2 or os.read(0, 1) != b"1":
        return
    closed = threading.Event()

    def watch_panel():
        try:
            os.read(0, 1)
        finally:
            closed.set()

    threading.Thread(target=watch_panel, daemon=True).start()
    if closed.wait(0.05):
        print("Cancelled")
        return
    try:
        verify(json.loads(sys.argv[1]), closed)
    except BlockingIOError:
        print("Another F8 operation is active in this workspace.")
    except RuntimeError:
        print("Cannot reserve workspace. Check folder access and filesystem locking.")
    except (ValueError, TypeError, KeyError, OSError):
        print("Cannot verify operation. Check workspace and installed Cargo tools.")


if __name__ == "__main__":
    signal.signal(signal.SIGINT, interrupt_panel)
    signal.signal(signal.SIGTERM, interrupt_panel)
    main()
