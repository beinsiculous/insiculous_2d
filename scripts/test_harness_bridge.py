"""Offline transport and provider checks. Never start a real agent."""

import base64
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "crates/engine_core/src/game/harness"))
import harness_bridge as bridge
import verification


PIXEL = base64.b64decode(
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk"
    "+A8AAQUBAScY42YAAAAASUVORK5CYII="
)


def exchange(data, provider):
    output = io.BytesIO()
    bridge.serve(io.BytesIO(data), output, provider)
    return [json.loads(line) for line in output.getvalue().splitlines()]


def message(identifier, text):
    return json.dumps({"id": identifier, "message": text}).encode() + b"\n"


@unittest.skipUnless(os.name == "posix", "uses an executable Cargo stand-in")
class WorkspaceTests(unittest.TestCase):
    def test_command_output_limit_and_pipe_cancellation(self):
        with tempfile.TemporaryDirectory() as directory:
            cargo = Path(directory) / "cargo"
            cargo.write_text(f"""#!{sys.executable}
import json, sys, time
from pathlib import Path
if sys.argv[1] == "locate-project":
    manifest = Path.cwd() / ("other.toml" if Path("wrong").exists() else "Cargo.toml")
    if Path("move").exists():
        Path("src").rename("original")
        Path("src").mkdir()
    print(json.dumps(dict(root=str(manifest))))
    sys.exit(0)
Path("started").write_text(" ".join(sys.argv[1:]))
if Path("stall").exists():
    time.sleep(60)
sys.stdout.buffer.write(b"a"*100000)
sys.stdout.flush()
sys.stderr.write("diagnostic")
sys.exit(7)
""")
            cargo.chmod(0o700)
            (Path(directory) / "Cargo.toml").touch()
            options = dict(cwd=directory, env=dict(os.environ, PATH=directory),
                           stdin=subprocess.PIPE, stdout=subprocess.PIPE)
            root = Path(directory).resolve()
            identity = verification.identity(root)
            args, _ = verification.operation("test", "")
            request = ["test", "", str(root), str(root), identity, identity, args]
            command = [sys.executable, "-I", verification.__file__, json.dumps(request)]
            wrong = Path(directory) / "wrong"
            wrong.touch()
            (Path(directory) / "other.toml").touch()
            with subprocess.Popen(command, **options) as process:
                process.stdin.write(b"1")
                process.stdin.flush()
                self.assertIn(b"Operation blocked", process.stdout.read())
                self.assertFalse((Path(directory) / "started").exists())
            wrong.unlink()
            with subprocess.Popen(command, **options) as process:
                self.assertIn(b"Cancelled", process.communicate(b"1", timeout=5)[0])
                self.assertFalse((Path(directory) / "started").exists())
            project = root / "src"
            project.mkdir()
            (root / "move").touch()
            changed = ["test", "", str(root), str(project), identity, verification.identity(project), args]
            for invalid, reason in [
                (request[:-1] + [["cargo", "run"]], b"operation changed"),
                (request[:4] + [[0, 0]] + request[5:], b"operation changed"),
                (changed, b"Project moved"),
            ]:
                with subprocess.Popen(command[:-1] + [json.dumps(invalid)], **options) as process:
                    process.stdin.write(b"1")
                    process.stdin.flush()
                    self.assertIn(reason, process.stdout.read())
                    self.assertFalse((root / "started").exists())
            (root / "move").unlink()
            for stall in (False, True):
                started = Path(directory) / "started"
                if stall:
                    started.unlink()
                    (Path(directory) / "stall").touch()
                with subprocess.Popen(command, **options) as process:
                    process.stdin.write(b"1")
                    process.stdin.flush()
                    for _ in range(200):
                        if started.exists() and started.stat().st_size:
                            break
                        time.sleep(0.01)
                    self.assertEqual(started.read_text(), "test --workspace --locked --offline --color never")
                    if stall:
                        process.stdin.close()
                        process.stdin = None
                        self.assertIn(b"Cancelled", process.communicate(timeout=5)[0])
                    else:
                        output = process.stdout.read()
                        self.assertIn(b"Failed (exit 7)", output)
                        self.assertIn(b"partial output", output)
                        self.assertTrue(output.endswith(b"diagnostic"))
                        self.assertLess(len(output), 16500)


    def test_only_predefined_arguments_and_nonempty_test_filters(self):
        for name in ["check", "build", "clippy", "test", "fmt"]:
            command, seconds = verification.operation(name, "")
            self.assertEqual(command[:2], ["cargo", name])
            self.assertLessEqual(seconds, 1800)
            with self.assertRaises(ValueError):
                verification.operation(name, "name")
        for name in ["", "--help", "a b", "x:", "a::", "-p", "z"*97, "a/b"]:
            with self.assertRaises(ValueError):
                verification.operation("filtered", name)
        self.assertEqual(verification.operation("filtered", "tests::one")[0][-1], "tests::one")
        with self.assertRaises(ValueError):
            verification.operation("run", "")

    def test_test_counts_outlive_the_tail_and_timeout_is_bounded(self):
        import threading
        closed = threading.Event()
        def run(source, timeout=5):
            return verification.cargo_output([sys.executable, "-I", "-c", source],
                                             closed, timeout, filtered=True)
        status, data = run("print('test result: ok. 1 passed; 0 failed;'); print('x'*50000)")
        self.assertEqual(status, "Passed · partial output")
        self.assertLessEqual(len(data), 16384)
        held = "import subprocess; subprocess.Popen(['sleep','5']); print('test result: ok. 1 passed; 0 failed;')"
        self.assertEqual(run(held)[0], "Passed · partial output")
        self.assertIn("No matching", run("print('test result: ok. 0 passed; 0 failed;')")[0])
        self.assertEqual(run("import time; time.sleep(30)", 0.05)[0], "Timed out")

    def test_a_backlogged_capture_cannot_report_zero_matches(self):
        import threading
        release = threading.Event()
        captured = threading.Event()
        consume = verification.TestTotals.consume

        def delayed(totals, data):
            release.wait(5)
            consume(totals, data)
            if totals.executed:
                captured.set()

        command = [sys.executable, "-I", "-c", "print('test result: ok. 1 passed; 0 failed;')"]
        with patch.object(verification.TestTotals, "consume", delayed), patch.object(verification, "DRAIN_SECONDS", 0.05):
            try:
                status, _ = verification.cargo_output(command, threading.Event(), 5, filtered=True)
            finally:
                release.set()
            self.assertTrue(captured.wait(2))
            self.assertEqual(status, "Test count unknown · partial output")

    def test_workspace_reservation_is_released_on_exit(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            identity = verification.identity(root)
            with verification.reservation(root, identity):
                with self.assertRaises(BlockingIOError), verification.reservation(root, identity):
                    self.fail("second owner")
            with verification.reservation(root, identity):
                pass


class ConversationTests(unittest.TestCase):
    def test_diagnostics_are_exclusive_and_absent_from_replay(self):
        prompts = []

        def answer(prompt):
            prompts.append(prompt)
            return "ok"

        history = []
        request = dict(id=1, message="why", diagnostics="π" * 2048)
        bridge.respond(request, history, answer)
        self.assertEqual(json.loads(prompts[0].split("\n", 1)[1])["diagnostics"], request["diagnostics"])
        bridge.respond(dict(id=2, message="again"), history, answer)
        self.assertNotIn("π", prompts[1])
        for extra in [dict(context="song"), dict(source=dict(text="x", propose=True)),
                      dict(png_hex=""), dict(diagnostics=None), dict(diagnostics=" "),
                      dict(diagnostics="π" * 2049), dict(diagnostics="\ud800")]:
            self.assertEqual(bridge.respond(dict(request, **extra), history, answer)["error"], "invalid_context")
        self.assertEqual(len(prompts), 2)

    def test_combined_context_requires_a_marker_and_never_enables_edits(self):
        seen = []
        def provider(prompt, image=None):
            self.assertNotIn("Propose replacement", prompt)
            seen.append((json.loads(prompt.split("\n", 1)[1]), image))
            return "ok"
        history = []
        source = dict(text="src/main.rs:3\nπ", propose=False)
        request = dict(id=1, message="why", combined=True, source=source,
                       diagnostics="error", context="frame", png_hex=PIXEL.hex())
        for invalid in [dict(request, combined=1), dict(request, combined=False),
                        dict(request, source=dict(source, propose=True)), dict(request, diagnostics=""),
                        dict(request, command="go"), dict(id=1, message="why", combined=True, source=source)]:
            self.assertIn("error", bridge.respond(invalid, history, provider))
        self.assertFalse(seen)
        self.assertEqual(bridge.respond(request, history, provider)["reply"], "ok")
        self.assertEqual(seen[0], (dict(question="why", history=[], source=source["text"],
                                        diagnostics="error", attachment="frame"), PIXEL))
        bridge.respond(dict(id=2, message="next"), history, provider)
        self.assertEqual(seen[1], (dict(question="next", history=[dict(question="why", answer="ok")]), None))

    def test_edit_array_is_exclusive_and_never_changes_ordinary_request_mode(self):
        seen = []
        def provider(prompt, image=None):
            instructions, body = prompt.split("\n", 1)
            seen.append((instructions, json.loads(body)))
            return '["new", "other"]'
        edits = ["lib.rs:1-1\nold", "b.rs:2-2\na"]
        history = []
        request = dict(id=0, message="change", edits=edits)
        for invalid in [dict(request, source={"text":"a", "propose":True}),
                        dict(request, context="state"), dict(request, diagnostics="data"),
                        dict(request, combined=True), dict(request, edits=edits*3),
                        dict(request, edits=["a"]), dict(request, edits=[None,"b"]),
                        dict(request, edits=["a","x"*4097])]:
            self.assertIn("error", bridge.respond(invalid, history, provider))
        self.assertFalse(seen)
        bridge.respond(request, history, provider)
        self.assertEqual(seen[0][1]["edits"], edits)
        self.assertIn("JSON array", seen[0][0])
        bridge.respond(dict(id=1, message="one", source=dict(text="old", propose=True)), history, provider)
        self.assertIn("fenced block", seen[1][0])
        bridge.respond(dict(id=2, message="why"), history, provider)
        self.assertEqual(set(seen[2][1]), {"history","question"})
        self.assertIn("advice only", seen[2][0])

    def test_worst_case_combined_frame_includes_full_history_and_image(self):
        turn = dict(question="\x01" * bridge.MAX_MESSAGE_BYTES, answer="\x01" * bridge.MAX_REPLY_BYTES)
        request = dict(id=1, message=turn["question"], history=[turn] * bridge.HISTORY_TURNS,
                       combined=True, source=dict(text="\x01" * 4096, propose=False), diagnostics="\x01" * 4096,
                       context="\x01" * 1024, png_hex="ff" * bridge.MAX_IMAGE_BYTES)
        data = json.dumps(request).encode() + b"\n"
        self.assertLessEqual(len(data), bridge.MAX_STREAM_BYTES)
        self.assertEqual(next(bridge.frames(io.BytesIO(data), bridge.MAX_STREAM_BYTES)), data)

    def test_selected_source_is_one_turn_only(self):
        prompts = []
        def answer(prompt):
            prompts.append(prompt)
            return "ok"

        request = {"id": 1, "message": "simplify", "source": {"text": "a.rs:1\nπ", "propose": True}}
        history = []
        bridge.respond(request, history, answer)
        self.assertIn("Propose replacement", prompts[0])
        self.assertIn("π", prompts[0])
        bridge.respond({"id": 2, "message": "again"}, history, answer)
        self.assertNotIn("π", prompts[1])
        for invalid in [None, {}, {"text": "π" * 2049, "propose": True},
                        {"text": "x", "propose": 1}, {"text": "\ud800", "propose": False}]:
            bridge.respond(dict(request, source=invalid), history, answer)
        bridge.respond(dict(request, context="song"), history, answer)
        self.assertEqual(len(prompts), 2)

    def test_history_is_bounded_and_reset_is_local(self):
        prompts = []

        def answer(prompt):
            prompts.append(json.loads(prompt.split("\n", 1)[1]))
            return "one\ntwo"

        data = b"".join(message(number, str(number)) for number in range(6))
        data += b'{"id":6,"reset":true}\n' + message(7, "🎮")
        replies = exchange(data, answer)
        self.assertEqual(replies[5], {"id": 5, "reply": "one\ntwo"})
        self.assertEqual(replies[6], {"id": 6, "reset": True})
        self.assertEqual([turn["question"] for turn in prompts[5]["history"]], list("1234"))
        self.assertEqual(prompts[6], {"history": [], "question": "🎮"})

    def test_invalid_frames_never_reach_the_provider(self):
        data = (
            b'\xff\n[]\n{"id":true,"message":"hi"}\n{"id":2,"reset":1}\n'
            b'{"id":3,"message":"hi","command":"save"}\n'
            + message(4, "\ud800") + message(5, "a" * (bridge.MAX_MESSAGE_BYTES + 1))
            + b" " * (bridge.MAX_FRAME_BYTES + 1) + message(6, "tail")
            + message(7, "valid")
        )
        replies = exchange(data, lambda prompt: "ok")
        self.assertEqual([item.get("error") for item in replies],
                         ["invalid_request"] * 6 + ["message_too_large", "frame_too_large", None])
        self.assertEqual(replies[-1], {"id": 7, "reply": "ok"})

    def test_attachment_is_not_replayed_with_the_next_question(self):
        calls = []

        def answer(prompt, image=None):
            calls.append((json.loads(prompt.split("\n", 1)[1]), image))
            return "ok"

        frame = dict(id=1, message="look", context="Frame 12", png_hex=PIXEL.hex())
        exchange(json.dumps(frame).encode() + b"\n" + message(2, "next"), answer)
        self.assertEqual(calls[0][1], PIXEL)
        self.assertEqual(calls[0][0]["attachment"], "Frame 12")
        self.assertIsNone(calls[1][1])
        self.assertNotIn("Frame 12", json.dumps(calls[1][0]))

    def test_invalid_attachments_do_not_reach_the_provider(self):
        for extra in [dict(context="x" * 1025), dict(context="test", png_hex="zz"),
                      dict(context="test", png_hex="ab" * (bridge.MAX_IMAGE_BYTES + 1)),
                      dict(image_path="/local/file"), dict(png_hex="00")]:
            request = dict(id=1, message="look", **extra)
            response = exchange(json.dumps(request).encode() + b"\n", self.fail)
            self.assertIn("error", response[0])

    def test_failed_turn_is_omitted_from_next_question(self):
        def answer(prompt):
            if "failed question" in prompt:
                raise bridge.ProviderError("timeout")
            return "ok"

        self.assertEqual(exchange(message(1, "failed question") + message(2, "retry"), answer),
                         [{"id": 1, "error": "timeout"}, {"id": 2, "reply": "ok"}])

    @unittest.skipUnless(os.name == "posix", "uses an executable shell fixture")
    def test_panel_eof_cancels_an_inflight_provider(self):
        self.check_shutdown(False)

    @unittest.skipUnless(os.name == "posix", "uses POSIX signals")
    def test_panel_termination_cancels_an_inflight_provider(self):
        self.check_shutdown(True)

    @unittest.skipUnless(os.name == "posix", "uses an executable shell fixture")
    def test_cancel_silent_stream_cleans_up_screenshot_and_provider(self):
        self.check_shutdown(False, stream=True)

    def check_shutdown(self, terminate, stream=False):
        with tempfile.TemporaryDirectory() as directory:
            executable = Path(directory) / "codex"
            marker = Path(directory) / "running"
            executable.write_text('#!/bin/sh\necho $$ > "$MARKER"\nexec sleep 30\n')
            executable.chmod(0o700)
            environment = dict(os.environ, PATH=directory + os.pathsep + os.defpath, MARKER=str(marker), TMPDIR=directory)
            command = [sys.executable, "-I", bridge.__file__, "--panel"]
            if stream:
                command.append("--stream")
            with subprocess.Popen(command,
                                  env=environment, stdin=subprocess.PIPE) as child:
                request = dict(id=1, message="slow", context="frame", png_hex=PIXEL.hex())
                if stream:
                    request["history"] = []
                child.stdin.write(json.dumps(request).encode() + b"\n")
                child.stdin.flush()
                for attempt in range(100):
                    if marker.exists() and marker.stat().st_size:
                        break
                    time.sleep(0.02)
                self.assertTrue(list(Path(directory).glob("harness-*/frame.png")))
                if terminate:
                    child.terminate()
                else:
                    child.stdin.close()
                self.assertEqual(child.wait(timeout=3), 0)
                self.assertFalse(list(Path(directory).glob("harness-*")))
                with self.assertRaises(ProcessLookupError):
                    os.kill(int(marker.read_text()), 0)

    @unittest.skipUnless(os.name == "posix", "uses an executable shell fixture")
    def test_second_provider_uses_login_or_key_without_tools_or_project_context(self):
        with tempfile.TemporaryDirectory() as directory:
            executable = Path(directory) / "claude"
            executable.write_text("""#!/bin/sh
test "$HOME" = "$(dirname "$0")" && test "$USERPROFILE" = "$HOME" || exit 1
test "$PWD" = "$TMPDIR" && test "$PWD" != "$HOME" && test ! -e .git || exit 1
test -z "$OPENAI_API_KEY" && test -z "$CODEX_HOME" || exit 1
test "$1 $2 $3" = '--safe-mode --print --no-session-persistence' || exit 1
test "$4" = --tools && test -z "$5" && test "$6" = --strict-mcp-config || exit 1
echo "${ANTHROPIC_API_KEY:-login}"
cat
""")
            executable.chmod(0o700)
            with patch.dict(os.environ, PATH=directory + os.pathsep + os.defpath,
                            HOME=directory, USERPROFILE=directory, CODEX_HOME="private",
                            OPENAI_API_KEY="private", clear=True):
                self.assertEqual(bridge.ask_codex("preview", claude=True), "login\npreview")
                os.environ["ANTHROPIC_API_KEY"] = "own"
                self.assertEqual(bridge.ask_codex("preview", claude=True), "own\npreview")
                with self.assertRaisesRegex(bridge.ProviderError, "invalid_image"):
                    bridge.ask_codex("preview", PIXEL, claude=True)

    @unittest.skipUnless(os.name == "posix", "uses an executable shell fixture")
    def test_missing_recipient_and_failed_turn_are_distinct(self):
        with tempfile.TemporaryDirectory() as directory, patch.dict(os.environ, PATH=directory):
            with self.assertRaisesRegex(bridge.ProviderError, "claude_unavailable"):
                bridge.ask_codex("preview", claude=True)
            executable = Path(directory) / "claude"
            executable.write_text("#!/bin/sh\nexit 1\n")
            executable.chmod(0o700)
            with self.assertRaisesRegex(bridge.ProviderError, "claude_failed"):
                bridge.ask_codex("preview", claude=True)

    @unittest.skipUnless(os.name == "posix", "uses executable shell fixtures")
    def test_stream_only_forwards_assistant_text_and_requires_success(self):
        providers = {
            "codex": """
test "$1 $2" = "exec --json" || exit 1
echo '{"type":"item.completed","item":{"type":"reasoning","text":"private"}}'
echo '{"type":"item.completed","item":{"type":"agent_message","text":"hello"}}'
while [ "$1" != --output-last-message ]; do shift || exit 1; done
echo done > "$2"
""",
            "claude": """
test "$8" = stream-json && test "${10}" = --include-partial-messages || exit 1
echo '{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"thinking_delta","text":"private"}}}'
echo '{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"hello"}}}'
echo '{"type":"result","subtype":"success","is_error":false,"result":"done"}'
"""
        }
        with tempfile.TemporaryDirectory() as directory, patch.dict(os.environ, PATH=directory):
            for name, script in providers.items():
                executable = Path(directory) / name
                for failure in (False, True):
                    executable.write_text("#!/bin/sh\n" + script + ("exit 1\n" if failure else ""))
                    executable.chmod(0o700)
                    output = io.BytesIO()
                    answer = bridge.stream_turn(dict(id=3, message="ask", history=[]),
                                                output, None, name == "claude")
                    self.assertEqual(json.loads(output.getvalue()), {"id": 3, "delta": "hello"})
                    if failure:
                        self.assertIn("error", answer)
                    else:
                        self.assertEqual(answer, {"id": 3, "reply": "done"})

    def test_confirmed_history_is_replayed_as_pairs_and_empty_replies_are_rejected(self):
        turns = [dict(question=f"ask {number}", answer=f"reply {number}") for number in range(4)]
        with patch.object(bridge, "ask_codex", return_value="") as provider:
            request = dict(id=2, message="next", history=turns.copy())
            response = bridge.stream_turn(request, io.BytesIO(), None, False)
            self.assertEqual(response, {"id": 2, "error": "empty_reply"})
            prompt = json.loads(provider.call_args.args[0].split("\n", 1)[1])
            self.assertEqual(prompt, {"question": "next", "history": turns})

    def test_oversized_claude_events_and_invalid_unicode_have_bounded_output(self):
        with self.assertRaisesRegex(bridge.ProviderError, "reply_too_large"):
            bridge.consume_stream([None], True, self.fail)
        event = br'{"type":"item.completed","item":{"type":"agent_message","text":"a\ud800"}}'
        pieces = []
        bridge.consume_stream([None, event], False, pieces.append)
        self.assertEqual(pieces, ["a?"])

    @unittest.skipUnless(os.name == "posix", "uses a shell provider with a background helper")
    def test_inherited_stdout_cannot_turn_a_successful_exit_into_a_timeout(self):
        providers = {
            "codex": 'while [ "$1" != --output-last-message ]; do shift || exit 1; done\necho done > "$2"',
            "claude": """echo '{"type":"result","subtype":"success","is_error":false,"result":"done"}'""",
        }
        with tempfile.TemporaryDirectory() as directory, patch.dict(os.environ, PATH=directory), \
                patch.object(bridge, "TIMEOUT_SECONDS", 2):
            for name, script in providers.items():
                executable = Path(directory) / name
                executable.write_text("#!/bin/sh\n" + script + "\n/bin/sleep 5 &\nexit 0\n")
                executable.chmod(0o700)
                answer = bridge.ask_codex("ask", claude=name == "claude", emit=self.fail)
                self.assertEqual(answer, "done")

    def test_full_backlog_releases_reader_when_the_consumer_quits(self):
        pipe = io.BytesIO(b"one\ntwo\nthree\n")
        events = bridge.queue.Queue(maxsize=1)
        stopped = bridge.threading.Event()
        reader = bridge.threading.Thread(target=bridge.provider_events, args=(pipe, events, stopped), daemon=True)
        reader.start()
        self.assertEqual(events.get(timeout=2), b"one\n")
        stopped.set()
        reader.join(timeout=2)
        self.assertFalse(reader.is_alive())
        self.assertTrue(pipe.closed)

    @unittest.skipUnless(os.name == "posix", "uses a shell provider")
    def test_cancel_while_streaming_exits_without_a_pipe_traceback(self):
        with tempfile.TemporaryDirectory() as directory:
            executable = Path(directory) / "codex"
            executable.write_text("""#!/bin/sh
while true; do
  echo '{"type":"item.completed","item":{"type":"agent_message","text":"live"}}'
done
""")
            executable.chmod(0o700)
            command = [sys.executable, "-I", bridge.__file__, "--panel", "--stream"]
            with subprocess.Popen(command, env=dict(os.environ, PATH=directory),
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as child:
                child.stdin.write(b'{"id":1,"message":"ask","history":[]}\n')
                child.stdin.flush()
                self.assertEqual(json.loads(child.stdout.readline())["delta"], "live")
                child.stdout.close()
                child.stdin.close()
                self.assertEqual(child.wait(timeout=3), 0)
                self.assertEqual(child.stderr.read(), b"")

    def test_stream_rejects_a_fifth_history_turn_with_the_request_id(self):
        history = [dict(question="first", answer="ok")] * 5
        request = dict(id=2, message="next", history=history)
        with patch.object(bridge, "ask_codex", side_effect=self.fail):
            self.assertEqual(bridge.stream_turn(request, io.BytesIO(), None, False),
                             {"id": 2, "error": "invalid_history"})

    def test_stream_rejects_attachment_in_history(self):
        history = [dict(question="first", answer="ok", context="secret")]
        request = dict(id=1, message="second", history=history)
        with patch.object(bridge, "ask_codex", side_effect=self.fail):
            self.assertEqual(bridge.stream_turn(request, io.BytesIO(), None, False),
                             {"id": 1, "error": "invalid_history"})

    def test_missing_cli_is_reported(self):
        with tempfile.TemporaryDirectory() as directory, patch.dict(os.environ, PATH=directory):
            self.assertEqual(exchange(message(1, "hello"), bridge.ask_codex),
                             [{"id": 1, "error": "unavailable"}])

    @unittest.skipUnless(os.name == "posix", "uses an executable shell fixture")
    def test_launcher_is_read_only_and_keeps_diagnostics_off_the_pipe(self):
        with tempfile.TemporaryDirectory() as directory:
            executable = Path(directory) / "codex"
            executable.write_text("""#!/bin/sh
echo private-debug
echo private-error >&2
test "$1 $2 $3 $4" = 'exec --ephemeral --sandbox read-only' || exit 1
while [ "$1" != --output-last-message ]; do shift || exit 1; done
test "$3" = '-' && test "$#" = 3 || exit 1
read -r preamble
read -r question
case "$question" in
    *failure*) exit 1 ;;
    *timeout*) sleep 10 ;;
    *empty*) > "$2" ;;
    *huge*) head -c 33000 /dev/zero > "$2" ;;
    *--help*) echo answer > "$2" ;;
esac
""")
            executable.chmod(0o700)
            with patch.dict(os.environ, PATH=directory + os.pathsep + os.defpath), \
                    patch.object(bridge, "TIMEOUT_SECONDS", 0.5):
                requests = ["failure", "timeout", "empty", "huge", "--help"]
                data = b"".join(message(index, text) for index, text in enumerate(requests))
                replies = exchange(data, bridge.ask_codex)
                self.assertEqual([item.get("error") for item in replies],
                                 ["provider_failed", "timeout", "empty_reply", "reply_too_large", None])
                self.assertEqual(replies[-1], {"id": 4, "reply": "answer"})


if __name__ == "__main__":
    unittest.main()
