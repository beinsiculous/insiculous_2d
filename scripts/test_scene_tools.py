"""Exercise both public scene tool clients without a provider or display."""
import json
from pathlib import Path
import runpy
import socket
import subprocess
import sys
import tempfile
import unittest

import scene_mcp

SCRIPTS = Path(__file__).resolve().parent


SUPERVISOR = SCRIPTS.parent / "crates/engine_core/src/game/harness/scene/invoke.py"


class AdapterLimits(unittest.TestCase):
    def invoke(self, body, timeout=5):
        run = runpy.run_path(str(SUPERVISOR))["run"]
        return run([sys.executable, "-I", "-c", body], timeout)

    def test_exact_limit_is_accepted(self):
        self.assertEqual(self.invoke("print('x' * 32768, end='')"), b"x" * 32768)

    def test_overflow_stops_the_writer_before_it_can_finish(self):
        with tempfile.TemporaryDirectory() as directory:
            marker = Path(directory) / "finished"
            body = ("import time, pathlib; print('x' * 32769, end='', flush=True); "
                    f"time.sleep(1); pathlib.Path({str(marker)!r}).touch()")
            self.assertIsNone(self.invoke(body))
            self.assertFalse(marker.exists())

    def test_stalls_before_or_after_stdout_closes_time_out(self):
        for setup in ("", "import os; os.close(1); "):
            self.assertIsNone(self.invoke(setup + "import time; time.sleep(5)", timeout=0.3))


class Clients(unittest.TestCase):
    def test_adapter_returns_a_typed_proposal_only_for_the_requested_move(self):
        entity = {"display": "coin", "components": {"Transform2D": {"position": [100, 50]}}}
        for message, target, expected in [
            ("right", {"entity": entity}, [140, 50]),
            ("right", None, None),
            ("delete coin", {"entity": entity}, None),
        ]:
            question = {"version": 1, "message": message, "selection": target, "last_result": None}
            reply = subprocess.check_output(
                [sys.executable, "-I", SCRIPTS / "scene_adapter.py"],
                input=json.dumps(question), text=True, timeout=5,
            )
            self.assertEqual(json.loads(reply).get("position"), expected)

    def test_edit_schema_matches_the_offline_examples(self):
        import scene_adapter
        target = {"entity": {"display": "coin", "components": {}}}
        kinds = set()
        for message in ("scale", "rotate", "rename Mint", "hide", "show", "tint", "depth", "create", "delete"):
            reply = scene_adapter.respond({"version": 1, "selection": target, "message": message})
            arguments = {"snapshot": 2, "edit": reply["edit"]}
            request = scene_mcp.tool_request({"name": "propose_edit", "arguments": arguments})
            kinds.add(request["edit"]["kind"])
        self.assertEqual(kinds, set(scene_mcp.EDITS) - {"move"})

    def test_scene_list_obeys_stdout_limit_after_unicode_escaping(self):
        name = "🌠" * 128
        for count, partial in [(22, False), (64, True)]:
            scene = {"entity_count": count, "entities": [{"name": name}] * count, "truncated": False}
            request = {"version": 1, "message": "list", "selection": None, "scene": scene}
            output = subprocess.check_output(
                [sys.executable, "-I", SCRIPTS / "scene_adapter.py"],
                input=json.dumps(request).encode(), timeout=5,
            )
            self.assertLessEqual(len(output), runpy.run_path(str(SUPERVISOR))["LIMIT"])
            reply = json.loads(output)["reply"]
            self.assertEqual("partial list" in reply, partial)
            self.assertIn(name, reply)
            if not partial:
                self.assertEqual(reply.count(name), count)

    def test_unavailable_scene_and_missing_selection_have_distinct_guidance(self):
        import scene_adapter
        request = {"version": 1, "message": "create", "selection": None}
        self.assertIn("Select one entity", scene_adapter.respond(request)["reply"])
        request["scene"] = None
        response = scene_adapter.respond(request)
        self.assertIn("Open or save a scene", response["reply"])
        self.assertNotIn("edit", response)

    def test_empty_scene_accepts_creation_without_a_selection(self):
        import scene_adapter
        scene = {"entity_count": 0, "entities": [], "truncated": False}
        request = {"version": 1, "scene": scene, "selection": None, "message": "delete"}
        self.assertNotIn("edit", scene_adapter.respond(request))
        request["message"] = "create"
        self.assertEqual(scene_adapter.respond(request)["edit"]["kind"], "create_sprite")
        self.assertEqual(scene_mcp.tool_request({"name": "inspect_scene"}),
                         {"version": 1, "tool": "inspect_scene"})

    def test_name_boundaries_are_checked_before_sending_a_snapshot(self):
        for kind in ("rename", "create_sprite"):
            edit = {"kind": kind}
            if kind == "create_sprite":
                edit["position"] = [1, 2]
            params = {"name": "propose_edit", "arguments": {"snapshot": 7, "edit": edit}}
            for name in (" Mint", "Mint ", "", "a" * 129, "Mi\nnt", 2):
                edit["name"] = name
                with self.assertRaises(ValueError):
                    scene_mcp.tool_request(params)
            for name in ("Z", "Mint Star", "a" * 128):
                edit["name"] = name
                self.assertEqual(scene_mcp.tool_request(params)["snapshot"], 7)

    def test_no_raw_command_or_argument_override(self):
        for params in [
            {"name": "save"},
            {"name": "propose_edit", "arguments": {"snapshot": 1, "edit": {"kind": "delete", "id": 2}}},
            {"name": "propose_edit", "arguments": {"snapshot": 1, "edit": {"kind": "save"}}},
            {"name": "inspect_selection", "arguments": {"tool": "delete"}},
            {"name": "propose_move", "arguments": {"snapshot": True, "position": [1, 2]}},
            {"name": "propose_move", "arguments": {"snapshot": 1, "position": [1, 2], "version": 2}},
        ]:
            with self.assertRaises(ValueError):
                scene_mcp.tool_request(params)

    @unittest.skipUnless(hasattr(socket, "AF_UNIX") and sys.platform != "win32", "Unix socket")
    def test_mcp_round_trip_and_cancel_close_the_right_connection(self):
        with tempfile.TemporaryDirectory() as temporary, socket.socket(socket.AF_UNIX) as listener:
            directory = Path(temporary).resolve()
            listener.bind(str(directory / "editor.sock"))
            listener.listen()
            listener.settimeout(5)
            with subprocess.Popen(
                [sys.executable, "-I", SCRIPTS / "scene_mcp.py", directory],
                stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
            ) as client:
                def send(method, params, identifier=None):
                    frame = {"jsonrpc": "2.0", "method": method, "params": params}
                    if identifier is not None:
                        frame["id"] = identifier
                    print(json.dumps(frame), file=client.stdin, flush=True)

                try:
                    send("initialize", {"protocolVersion": scene_mcp.VERSION}, 1)
                    self.assertIn("tools", json.loads(client.stdout.readline())["result"]["capabilities"])
                    send("notifications/initialized", {})
                    send("tools/call", {"name": "inspect_selection"}, 2)
                    connection, _ = listener.accept()
                    with connection, connection.makefile("rb") as stream:
                        connection.settimeout(5)
                        self.assertEqual(json.loads(stream.readline()), {"tool": "inspect_selection", "version": 1})
                        connection.sendall(b'{"selection":{},"snapshot":17}\n')
                        self.assertEqual(json.loads(client.stdout.readline())["id"], 2)
                        arguments = {"snapshot": 17, "position": [40, 20]}
                        send("tools/call", {"name": "propose_move", "arguments": arguments}, 3)
                        self.assertEqual(json.loads(stream.readline())["snapshot"], 17)
                        send("notifications/cancelled", {"requestId": 3})
                        self.assertEqual(stream.readline(), b"")
                finally:
                    client.stdin.close()
                    client.wait(timeout=5)


if __name__ == "__main__":
    unittest.main()
