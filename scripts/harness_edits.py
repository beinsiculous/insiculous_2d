"""Opt-in terminal chat for a trusted native editor checkout. See docs/HARNESS.md."""

import argparse
from collections import deque
from dataclasses import dataclass
import json
import os
from pathlib import Path
import queue
import secrets
import stat
import subprocess
import sys
import tempfile
import threading

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "crates/engine_core/src/game/harness"))
import harness_bridge as bridge

RESPONSE_SECONDS = 30
SOURCE = ROOT / "src/bin/editor.rs"
FEATURES = ["--locked", "--features", "editor,harness"]
TEST = ["cargo", "test", "--workspace", *FEATURES]
BUILD = ["cargo", "build", *FEATURES, "--bin", "editor", "--message-format=json-render-diagnostics"]


def confirm(action):
    """Consume a fresh challenge for just the displayed operation."""
    challenge = secrets.token_hex(4)
    print(action)
    if input(f"Type {challenge} to approve, anything else declines > ") != challenge:
        raise ValueError("Declined.")


@dataclass(frozen=True)
class Snapshot:
    contents: bytes
    identity: os.stat_result

    @classmethod
    def read(cls):
        if SOURCE.resolve(strict=True) != SOURCE:
            raise ValueError("Refusing redirected source.")
        metadata = SOURCE.lstat()
        if not stat.S_ISREG(metadata.st_mode) or metadata.st_nlink != 1:
            raise ValueError("Expected a regular, unshared file.")
        return cls(SOURCE.read_bytes(), metadata)

    def check(self):
        current = Snapshot.read()
        if (current.contents != self.contents or not os.path.samestat(current.identity, self.identity)
                or current.identity.st_mode != self.identity.st_mode
                or current.identity.st_ctime_ns != self.identity.st_ctime_ns):
            raise ValueError("Source changed. Request a new preview.")

    def replace(self, contents):
        """Stage beside the target, then recheck before publishing in a single-writer checkout."""
        output = tempfile.NamedTemporaryFile(dir=SOURCE.parent, delete=False)
        staged = Path(output.name)
        try:
            with output:
                output.write(contents)
            staged.chmod(stat.S_IMODE(self.identity.st_mode))
            self.check()
            staged.replace(SOURCE)
        finally:
            staged.unlink(missing_ok=True)
        written = Snapshot.read()
        if written.contents != contents:
            raise ValueError("Concurrent source change. Inspect the checkout.")
        return written


@dataclass(frozen=True)
class Change:
    original: Snapshot
    line: int
    replacement: bytes

    def apply(self, project, check_project):
        lines = self.original.contents.split(b"\n")
        before = lines[self.line - 1]
        if before == self.replacement:
            raise ValueError("No change.")
        print(f"{ascii(str(SOURCE))} line {self.line} (LF separators preserved)")
        print(f"- {before!r}\n+ {self.replacement!r}")
        print("These commands execute code with your account privileges.")
        print(" ".join(TEST), "then", " ".join(BUILD))
        confirm(f"Write, test, rebuild and run the resulting editor with {ascii(str(project))} --api?")
        check_project()
        lines[self.line - 1] = self.replacement
        written = self.original.replace(b"\n".join(lines))
        return Change(written, self.line, before)


def build_editor(snapshot):
    result = subprocess.run(BUILD, check=True, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE)
    snapshot.check()
    for line in result.stdout.splitlines():
        message = json.loads(line)
        if (message.get("reason") == "compiler-artifact" and message.get("executable")
                and message["target"]["name"] == "editor" and message["target"]["kind"] == ["bin"]):
            return message["executable"]
    raise ValueError("Missing editor executable.")


def read_response(stream, command):
    """One reader owns one response. A timeout permanently retires this pipe."""
    result = queue.Queue()

    def receive():
        try:
            result.put(stream.readline())
        except (OSError, ValueError):
            result.put("")

    threading.Thread(target=receive, daemon=True).start()
    try:
        line = result.get(timeout=RESPONSE_SECONDS)
    except queue.Empty:
        raise ValueError("Editor timed out. Check the window before retrying.") from None
    if not line.endswith("\n"):
        raise ValueError("Editor disconnected.")
    response = json.loads(line)
    if not isinstance(response, dict):
        raise ValueError("Unexpected editor response.")
    if response.get("ok") is False and "error" in response:
        raise Refusal(ascii(response["error"]))
    data = response.get("data")
    required = {
        "scene": {"path", "play_state", "entity_count"},
        "list": {"entities"},
        "inspect-rename": {"scene", "id", "generation", "before"},
        "apply-rename": {"command", "entity"},
    }
    if (response.get("ok") is not True or not isinstance(data, dict)
            or not required[command].issubset(data)):
        raise ValueError("Unexpected editor response.")
    return data


class Refusal(ValueError):
    """A well-formed rejection leaves the transport usable."""


class Companion:
    def __init__(self, project, edits):
        self.project = project
        self.project_identity = project.stat()
        self.edits = edits
        self.history = deque(maxlen=bridge.HISTORY_TURNS)
        self.editor = None
        self.reverse = None

    def running(self):
        return self.editor is not None and self.editor.poll() is None

    def check_project(self):
        if self.project.resolve(strict=True) != self.project or not os.path.samestat(
                self.project.stat(), self.project_identity):
            raise ValueError("Project changed. Restart the companion.")

    def launch(self, snapshot):
        executable = build_editor(snapshot)
        self.check_project()
        self.editor = subprocess.Popen(
            [executable, self.project, "--api"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            text=True, encoding="utf-8", start_new_session=os.name == "posix",
            creationflags=subprocess.CREATE_NEW_PROCESS_GROUP if os.name == "nt" else 0,
        )
        try:
            scene = self.request("scene")
        except (ValueError, OSError, KeyboardInterrupt, RecursionError):
            self.disconnect()
            if self.running():
                self.editor.terminate()
                try:
                    self.editor.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    self.editor.kill()
                    self.editor.wait()
            self.editor.stdout.close()
            self.editor = None
            raise
        print("Editor ready", ascii(scene))

    def disconnect(self):
        # A live window may have unsaved work. Keep it open, but never reuse a late reply.
        if self.editor is not None and not self.editor.stdin.closed:
            try:
                self.editor.stdin.close()
            except OSError:
                pass

    def request(self, line):
        if not self.running() or self.editor.stdin.closed:
            raise ValueError("Editor closed or disconnected.")
        try:
            self.editor.stdin.write(line + "\n")
            self.editor.stdin.flush()
            return read_response(self.editor.stdout, line.split(" ", 1)[0])
        except Refusal:
            raise
        except (ValueError, OSError, KeyboardInterrupt, RecursionError):
            self.disconnect()
            raise

    def ask(self, question):
        response = bridge.respond({"id": 1, "message": question}, self.history, bridge.ask_codex)
        if "error" in response:
            raise ValueError(response["error"])
        return response["reply"]

    def suggest(self, kind, question):
        reply = self.ask(f"Suggest {kind}. Reply with just one JSON string, printable ASCII. {question}")
        value = json.loads(reply)
        if not isinstance(value, str) or not value.isascii() or not value.isprintable():
            raise ValueError("Expected one printable ASCII string.")
        return value

    def rename(self, number, question):
        target = self.request(f"inspect-rename {number}")
        try:
            name = self.suggest("an entity name", question)
            if not name or len(name) > 128 or name.strip() != name or name == target["before"]:
                raise ValueError("Expected a different name of 1 to 128 characters without outer spaces.")
            print("Project", ascii(str(self.project)), "target", ascii(target))
            print(f"- {ascii(target['before'])}\n+ {ascii(name)}")
            confirm("Rename in this scene? Ctrl+Z undoes it.")
            self.check_project()
        except (ValueError, OSError, EOFError, KeyboardInterrupt):
            if self.running():
                self.request("scene")  # Any intervening request consumes the editor snapshot.
            raise
        self.request("apply-rename " + json.dumps([target, name]))
        print("Renamed. Use Ctrl+Z in the editor to undo.")

    def source(self, number, question):
        snapshot = Snapshot.read()
        lines = snapshot.contents.split(b"\n")
        if number > len(lines) or (number == len(lines) and not lines[-1]):
            raise ValueError("Choose an existing source line.")
        before = lines[number - 1]
        value = self.suggest(f"a replacement for src/bin/editor.rs line {number}, including indentation", question)
        replacement = value.encode("ascii") + (b"\r" if before.endswith(b"\r") else b"")
        return Change(snapshot, number, replacement)

    def execute(self, command):
        self.check_project()
        if not command.startswith("/"):
            print("Reply", ascii(self.ask(command)))
        elif command == "/reset":
            self.history.clear()
        elif command == "/list":
            print(ascii(self.request("list")))
        elif not self.edits:
            raise ValueError("Read only. Start with --edits for proposals.")
        elif command.startswith("/rename "):
            number, question = arguments(command)
            self.rename(number, question)
        elif command == "/undo" or command.startswith("/source "):
            if self.running():
                raise ValueError("Save or undo changes and close the editor normally first.")
            change = self.reverse if command == "/undo" else self.source(*arguments(command))
            if change is None:
                raise ValueError("No source change to reverse.")
            self.reverse = change.apply(self.project, self.check_project)
            print("Written. /undo can reverse this change even if tests or build fail.")
            self.reverse.original.check()
            subprocess.run(TEST, check=True, stdin=subprocess.DEVNULL)
            self.reverse.original.check()
            self.launch(self.reverse.original)
        else:
            raise ValueError("Unknown command.")


def arguments(command):
    _, number, question = command.split(maxsplit=2)
    if not number.isascii() or not number.isdecimal() or int(number) < 1:
        raise ValueError("Expected a positive decimal number and an instruction.")
    return int(number), question


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("project", type=Path)
    parser.add_argument("--edits", action="store_true")
    options = parser.parse_args()
    if not sys.stdin.isatty() or not sys.stdout.isatty():
        parser.error("Use an interactive terminal.")
    if not options.project.is_dir():
        parser.error("Choose a project directory.")
    companion = Companion(options.project.resolve(), options.edits)
    os.chdir(ROOT)
    print("Chat reads", ascii(str(ROOT)), "using your Codex account. Project", ascii(str(companion.project)))
    print("Chat, /list, /reset, /quit. Closing the editor keeps terminal history.")
    if options.edits:
        print("/rename ID request, /source LINE request (src/bin/editor.rs), /undo (last source edit)")
    else:
        print("Read only.")
    print(" ".join(BUILD))
    confirm("Build and launch this trusted editor with --api?")
    companion.launch(Snapshot.read())
    try:
        chat_loop(companion)
    finally:
        companion.disconnect()


def chat_loop(companion):
    while True:
        try:
            command = input("> ").strip()
            if command == "/quit":
                return
            if command:
                companion.execute(command)
        except KeyboardInterrupt:
            print("Interrupted. Check the editor and source before retrying.")
        except (ValueError, OSError, RecursionError, subprocess.CalledProcessError) as error:
            print("Stopped", ascii(str(error)))


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        sys.exit(ascii(str(error)))
    except (EOFError, KeyboardInterrupt):
        print("Chat ended.")
