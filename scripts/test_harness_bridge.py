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


class ConversationTests(unittest.TestCase):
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

    def check_shutdown(self, terminate):
        with tempfile.TemporaryDirectory() as directory:
            executable = Path(directory) / "codex"
            marker = Path(directory) / "running"
            executable.write_text('#!/bin/sh\necho $$ > "$MARKER"\nexec sleep 30\n')
            executable.chmod(0o700)
            environment = dict(os.environ, PATH=directory + os.pathsep + os.defpath, MARKER=str(marker), TMPDIR=directory)
            with subprocess.Popen([sys.executable, "-I", bridge.__file__, "--panel"],
                                  env=environment, stdin=subprocess.PIPE) as child:
                request = dict(id=1, message="slow", context="frame", png_hex=PIXEL.hex())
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
