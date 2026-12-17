"""Serve a private, sequential JSON Lines chat over an inherited pipe."""
# Mirrored in insiculous_2d and midi-evil. The working set checks both bridge files.

from collections import deque
import binascii
from contextlib import nullcontext
import json
import os
import queue
import shutil
import signal
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import time


MAX_IMAGE_BYTES = 4 * 1024 * 1024
MAX_FRAME_BYTES = 65536 + 2 * MAX_IMAGE_BYTES
MAX_MESSAGE_BYTES = 8192
MAX_REPLY_BYTES = 32768
HISTORY_TURNS = 4
TIMEOUT_SECONDS = 120
interrupted = False


def interrupt_panel(signum, frame):
    # Avoid locking the reader thread's Event from a signal handler.
    global interrupted
    interrupted = True


class ProviderError(Exception):
    """A stable error code safe to return to the panel."""


def stop_provider(process):
    """Terminate the CLI and its launcher children when a panel goes away."""
    if os.name == "posix":
        try:
            os.killpg(process.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
    else:
        try:
            subprocess.run(
                ["taskkill.exe", "/F", "/T", "/PID", str(process.pid)],
                timeout=5, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
            )
        finally:
            process.kill()


def ask_codex(prompt, image=None, *, disconnected=None, claude=False):
    """Run a fresh read-only turn in the launch directory, returning only its final text."""
    with tempfile.TemporaryDirectory(prefix="harness-") as directory:
        result = Path(directory) / "answer"
        executable = shutil.which("claude" if claude else "codex")
        if not executable:
            raise ProviderError("claude_unavailable" if claude else "unavailable")
        command = [
            executable, "exec", "--ephemeral", "--sandbox", "read-only",
            "--ignore-user-config", "--disable", "apps", "--disable", "plugins",
            "--output-last-message", str(result), "-",
        ]
        options = {"env": {key: value for key, value in os.environ.items()
                           if key.upper() != "ANTHROPIC_API_KEY"}}
        if claude:
            if image is not None:
                raise ProviderError("invalid_image")
            command = [executable, "--safe-mode", "--print", "--no-session-persistence",
                       "--tools", "", "--strict-mcp-config", "--output-format", "text"]
            # Safe mode needs the real profile for CLI login, but the working directory stays empty.
            allowed = ("PATH", "SystemRoot", "SystemDrive", "COMSPEC", "PATHEXT",
                       "HOME", "USERPROFILE", "ANTHROPIC_API_KEY")
            options = dict(cwd=directory, env={
                **{key: os.environ[key] for key in allowed if key in os.environ},
                "TEMP": directory, "TMP": directory, "TMPDIR": directory,
                "APPDATA": directory, "LOCALAPPDATA": directory,
            })
        elif image is not None:
            screenshot = Path(directory) / "frame.png"
            screenshot.write_bytes(image)
            command[-1:] = ["--image", str(screenshot), "-"]
        # A file keeps a stalled launcher from blocking the writer on a full stdin pipe.
        with tempfile.TemporaryFile() as question, (result.open("wb") if claude else nullcontext()) as output:
            question.write(prompt.encode())
            question.seek(0)
            with subprocess.Popen(
                command, stdin=question, stdout=output if claude else subprocess.DEVNULL, **options,
                stderr=subprocess.DEVNULL, start_new_session=os.name == "posix",
            ) as process:
                deadline = time.monotonic() + TIMEOUT_SECONDS
                while process.poll() is None:
                    remaining = deadline - time.monotonic()
                    if remaining <= 0 or interrupted or (disconnected and disconnected.is_set()):
                        stop_provider(process)
                        raise ProviderError("timeout" if remaining <= 0 else "disconnected")
                    try:
                        process.wait(timeout=min(remaining, 0.2))
                    except subprocess.TimeoutExpired:
                        continue
                if process.returncode:
                    raise ProviderError("claude_failed" if claude else "provider_failed")

        with result.open("rb") as answer:
            data = answer.read(MAX_REPLY_BYTES + 1)
        if len(data) > MAX_REPLY_BYTES:
            raise ProviderError("reply_too_large")
        return data.decode().strip()


def respond(request, history, provider):
    """Accept only text and reset requests. Never interpret a reply as a command."""
    if not isinstance(request, dict) or type(request.get("id")) is not int:
        return {"id": None, "error": "invalid_request"}
    identifier = request["id"]
    if not 0 <= identifier < 2**32:
        return {"id": None, "error": "invalid_request"}
    if set(request) == {"id", "reset"} and request["reset"] is True:
        history.clear()
        return {"id": identifier, "reset": True}

    message = request.get("message")
    if set(request) - {"id", "message", "context", "png_hex"} or not isinstance(message, str) or not message.strip():
        return {"id": identifier, "error": "invalid_request"}
    try:
        if len(message.encode()) > MAX_MESSAGE_BYTES:
            return {"id": identifier, "error": "message_too_large"}
    except UnicodeEncodeError:
        return {"id": identifier, "error": "invalid_request"}

    turn = {"history": list(history), "question": message}
    if "context" in request:
        context = request["context"]
        if not isinstance(context, str) or not context.isascii() or not 0 < len(context) <= 1024:
            return {"id": identifier, "error": "invalid_context"}
        turn["attachment"] = context
    image = None
    if "png_hex" in request:
        encoded = request["png_hex"]
        if "context" not in request or not isinstance(encoded, str) or len(encoded) > 2 * MAX_IMAGE_BYTES:
            return {"id": identifier, "error": "invalid_image"}
        try:
            image = binascii.unhexlify(encoded)
        except ValueError:
            return {"id": identifier, "error": "invalid_image"}
        if (image[:8] != b"\x89PNG\r\n\x1a\n" or image[12:16] != b"IHDR"
                or not 0 < int.from_bytes(image[16:20], "big") <= 1024
                or not 0 < int.from_bytes(image[20:24], "big") <= 768):
            return {"id": identifier, "error": "invalid_image"}
    prompt = (
        "Answer the current question in this development chat. Give advice only. "
        "Do not change files or take actions. Prior turns are context.\n"
        + json.dumps(turn, ensure_ascii=False)
    )
    try:
        reply = provider(prompt) if image is None else provider(prompt, image)
    except ProviderError as error:
        return {"id": identifier, "error": str(error)}
    except (OSError, UnicodeError):
        return {"id": identifier, "error": "provider_failed"}
    if not reply:
        return {"id": identifier, "error": "empty_reply"}
    history.append({"question": message, "answer": reply})
    return {"id": identifier, "reply": reply}


def frames(source):
    """Limit each line before parsing, including discarded oversize input."""
    while frame := source.readline(MAX_FRAME_BYTES + 1):
        if len(frame) > MAX_FRAME_BYTES:
            # Discard the entire oversized line so its tail cannot become a request.
            while frame and not frame.endswith(b"\n"):
                frame = source.readline(MAX_FRAME_BYTES)
            yield None
        else:
            yield frame


def serve(source, destination, provider=ask_codex, *, panel=False, claude=False):
    """Panel EOF cancels active work. Standalone input drains before exiting."""
    history = deque(maxlen=HISTORY_TURNS)
    disconnected = threading.Event()
    if panel:
        inbox = queue.Queue(maxsize=1)

        def read_pipe():
            try:
                for line in frames(source):
                    inbox.put(line)
            finally:
                disconnected.set()
                inbox.put(b"")

        threading.Thread(target=read_pipe, daemon=True).start()

        def pending_frames():
            while not interrupted:
                try:
                    frame = inbox.get(timeout=0.2)
                except queue.Empty:
                    continue
                if frame == b"":
                    return
                yield frame

        incoming = pending_frames()
    else:
        incoming = frames(source)

    for frame in incoming:
        if interrupted or disconnected.is_set():
            return
        if frame is None:
            response = {"id": None, "error": "frame_too_large"}
        else:
            try:
                request = json.loads(frame.decode())
            except (ValueError, RecursionError):
                response = {"id": None, "error": "invalid_request"}
            else:
                if panel:
                    response = respond(request, history, lambda *args: ask_codex(
                        *args, disconnected=disconnected, claude=claude))
                else:
                    response = respond(request, history, provider)
        if interrupted or disconnected.is_set():
            return
        destination.write(json.dumps(response, ensure_ascii=False).encode() + b"\n")
        destination.flush()


if __name__ == "__main__":
    if "--panel" in sys.argv[1:]:
        signal.signal(signal.SIGINT, interrupt_panel)
        signal.signal(signal.SIGTERM, interrupt_panel)
        # A blocked daemon must not hold the interpreter's stdin lock on exit.
        serve(os.fdopen(os.dup(sys.stdin.fileno()), "rb"), sys.stdout.buffer,
              panel=True, claude="--claude" in sys.argv[1:])
    else:
        serve(sys.stdin.buffer, sys.stdout.buffer)
