"""Offline approval checks. All writes use a private directory."""

import io
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import MagicMock, patch

import harness_edits as edits


class Approvals(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name).resolve()
        self.source = self.root / "editor.rs"
        self.original = b"first\r\nsecond\r\n"
        self.source.write_bytes(self.original)
        self.client = edits.Companion(self.root, True)
        self.start(edits, "SOURCE", self.source)
        self.provider = self.start(edits.bridge, "ask_codex")
        self.provider.return_value = '"changed"'
        self.start(edits.secrets, "token_hex", lambda size: "challenge")
        self.answer = self.start("builtins", "input")
        self.answer.return_value = "challenge"
        self.process = self.start(subprocess, "run")
        self.launch = self.start(self.client, "launch")

    def start(self, owner, attribute, *args):
        override = (patch(f"{owner}.{attribute}", *args) if isinstance(owner, str)
                    else patch.object(owner, attribute, *args))
        self.addCleanup(override.stop)
        return override.start()

    def test_default_and_plain_replies_cannot_trigger_actions(self):
        self.client.edits = False
        for command in ["/rename 1 change", "/source 1 change", "/undo"]:
            with self.assertRaises(ValueError):
                self.client.execute(command)
        self.provider.assert_not_called()
        self.client.edits = True
        self.provider.return_value = "/source 1 change\n\x1b[2J"
        self.client.execute("question")
        self.answer.assert_not_called()
        self.process.assert_not_called()
        self.assertEqual(self.source.read_bytes(), self.original)

    def test_decline_and_stale_previews_never_run_cargo(self):
        self.answer.return_value = "wrong"
        with self.assertRaisesRegex(ValueError, "Declined"):
            self.client.execute("/source 1 change")
        self.assertEqual(self.source.read_bytes(), self.original)

        def concurrent_save(prompt):
            self.source.write_bytes(b"first\r\nmanual\r\n")
            return "challenge"

        self.answer.side_effect = concurrent_save
        with self.assertRaisesRegex(ValueError, "Source changed"):
            self.client.execute("/source 1 change")
        self.assertEqual(self.source.read_bytes(), b"first\r\nmanual\r\n")
        self.process.assert_not_called()

    def test_failed_tests_leave_an_undoable_edit_and_do_not_launch(self):
        self.process.side_effect = subprocess.CalledProcessError(1, edits.TEST)
        with self.assertRaises(subprocess.CalledProcessError):
            self.client.execute("/source 1 change")
        self.launch.assert_not_called()
        self.assertEqual(self.source.read_bytes(), b"changed\r\nsecond\r\n")
        self.process.side_effect = None
        self.client.execute("/undo")
        self.assertEqual(self.source.read_bytes(), self.original)
        self.launch.assert_called_once()
        self.client.execute("recall")
        prompt = self.provider.call_args.args[0]
        self.assertIn("replacement", json.loads(prompt.split("\n", 1)[1])["history"][0]["question"])

    def test_interrupt_during_tests_keeps_history_and_undo_at_the_prompt(self):
        self.process.side_effect = [KeyboardInterrupt, None]
        self.answer.side_effect = [
            " ", " /source 1 change ", "challenge", " /undo ", "challenge", " /quit ",
        ]
        edits.chat_loop(self.client)
        self.assertEqual(self.source.read_bytes(), self.original)
        self.assertEqual(len(self.client.history), 1)
        self.launch.assert_called_once()

    def test_hung_or_malformed_startup_reaps_the_child(self):
        real_spawn = subprocess.Popen
        children = []

        def start_child(arguments, **options):
            child = real_spawn([sys.executable, "-c", program], **options)
            children.append(child)
            return child

        self.start(edits, "build_editor").return_value = "editor"
        self.start(subprocess, "Popen", start_child)
        self.start(edits, "RESPONSE_SECONDS", 0.5)
        for program in ["import time; time.sleep(20)", "print('log')", "print(42)",
                        "print('{\"ok\":true,\"data\":{}}')", "pass"]:
            with self.subTest(program=program), self.assertRaises(ValueError):
                edits.Companion.launch(self.client, edits.Snapshot.read())
            self.assertIsNotNone(children[-1].poll())
            self.assertIsNone(self.client.editor)

    def test_unexpected_reply_retires_the_pipe_without_killing_an_open_window(self):
        child = MagicMock()
        child.stdin = io.StringIO()
        child.stdout = io.StringIO('42\n{"ok":true,"data":{"entities":[]}}\n')
        child.poll.return_value = None
        self.client.editor = child
        with self.assertRaisesRegex(ValueError, "Unexpected"):
            self.client.request("list")
        with self.assertRaisesRegex(ValueError, "disconnected"):
            self.client.request("list")
        child.terminate.assert_not_called()

    def test_failed_write_closes_the_staged_file_before_removing_it(self):
        staged = tempfile.NamedTemporaryFile(dir=self.root, delete=False)
        self.start(tempfile, "NamedTemporaryFile").return_value = staged
        self.start(staged, "write").side_effect = OSError("disk full")
        unlink = Path.unlink

        def check_closed(path, **options):
            self.assertTrue(staged.closed)
            unlink(path, **options)

        with patch.object(Path, "unlink", check_closed), self.assertRaisesRegex(OSError, "disk full"):
            self.client.execute("/source 1 change")
        self.assertFalse(Path(staged.name).exists())
        self.assertEqual(self.source.read_bytes(), self.original)

    def test_build_failure_does_not_start_a_process(self):
        self.process.side_effect = subprocess.CalledProcessError(1, edits.BUILD)
        with patch.object(subprocess, "Popen") as spawn, self.assertRaises(subprocess.CalledProcessError):
            edits.Companion.launch(self.client, edits.Snapshot.read())
        spawn.assert_not_called()

    def test_editor_decline_and_multiline_reply_discard_snapshot(self):
        self.start(self.client, "running").return_value = True
        request = self.start(self.client, "request")
        request.return_value = {"before": "old"}
        self.answer.return_value = ""
        for reply in ['"new"', '"new\\ndelete #1"', '"bad"\nsave']:
            self.provider.return_value = reply
            with self.assertRaises(ValueError):
                self.client.execute("/rename 1 rename")
        self.assertEqual([call.args[0] for call in request.call_args_list],
                         ["inspect-rename 1", "scene"] * 3)
        self.answer.assert_called_once()


if __name__ == "__main__":
    unittest.main()
