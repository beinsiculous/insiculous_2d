"""Run only against disposable local repositories."""
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]/"crates/engine_core/src/game/harness"))
from local_git import Repository, Refused, environment

class LocalGit(unittest.TestCase):
    def git(self,*args):
        return subprocess.check_output(["git",*args],cwd=self.root,env=environment())

    def setUp(self):
        fixture=tempfile.TemporaryDirectory()
        self.addCleanup(fixture.cleanup)
        self.root=Path(fixture.name).resolve()
        self.source=self.root/"src"
        self.source.mkdir()
        self.path=self.source/"a.rs"
        self.path.write_bytes(b"old\r\n")
        self.other=self.root/"b.rs"
        self.other.write_text("outside")
        self.git("init","-q")
        self.git("config","user.name","Test")
        self.git("config","user.email","test@example.invalid")
        self.git("add",".")
        self.git("commit","-qm","base")
        self.other.write_text("independent")
        self.git("add","b.rs")
        self.other.write_text("unstaged")
        self.path.write_bytes(b"changed\r\n")
        self.repo=Repository(self.root,self.source)

    def test_selected(self):
        repo=self.repo
        view=repo.status()
        self.assertEqual(view["entries"],[[" M","a.rs"]])
        snapshot=view["snapshot"]
        change,_=repo.inspect("a.rs",snapshot)
        snapshot,owned=repo.stage("a.rs",snapshot,change)
        snapshot,initial=repo.stage("a.rs",snapshot,owned,undo=owned)
        self.assertEqual(initial,change)
        snapshot,owned=repo.stage("a.rs",snapshot,change)
        new=self.source/"new.rs"
        new.write_text("π")
        initial,_=repo.inspect("new.rs",snapshot)
        snapshot,added=repo.stage("new.rs",snapshot,initial)
        oid=repo.commit({"a.rs":owned,"new.rs":added},snapshot,"Reviewed π")
        self.assertEqual(self.git("rev-parse","HEAD").strip(),oid.encode())
        self.assertEqual(self.git("show","HEAD:src/a.rs"),b"changed\r\n")
        self.assertEqual(self.git("show","HEAD:src/new.rs"),"π".encode())
        self.assertEqual(self.git("show","HEAD:b.rs"),b"outside")
        self.assertEqual(self.git("show",":b.rs"),b"independent")
        self.assertEqual(self.other.read_text(),"unstaged")

    def test_races_and_foreign_locks(self):
        repo=self.repo
        snapshot=repo.snapshot()
        state,_=repo.inspect("a.rs",snapshot)
        lock=self.root/".git/index.lock"
        lock.write_bytes(b"owned")
        with self.assertRaises(Refused):
            repo.stage("a.rs",snapshot,state)
        self.assertEqual(lock.read_bytes(),b"owned")
        lock.unlink()
        self.path.write_text("raced")
        with self.assertRaises(Refused):
            repo.stage("a.rs",snapshot,state)
        state,_=repo.inspect("a.rs",snapshot)
        snapshot,owned=repo.stage("a.rs",snapshot,state)
        self.path.write_text("concurrent")
        self.git("add","src/a.rs")
        with self.assertRaises(Refused):
            repo.stage("a.rs",snapshot,owned,undo=owned)
        self.assertEqual(self.git("show",":src/a.rs"),b"concurrent")

    def test_hooks_and_review_limit(self):
        repo=self.repo
        marker=self.root/".agents/skills/adversarial-review/SKILL.md"
        marker.parent.mkdir(parents=True)
        marker.touch()
        hook=self.root/".git/hooks/pre-commit"
        hook.write_text("#!/bin/sh\\ntouch bypassed\\n")
        hook.chmod(0o755)
        snapshot=repo.snapshot()
        state,_=repo.inspect("a.rs",snapshot)
        snapshot,owned=repo.stage("a.rs",snapshot,state)
        with self.assertRaisesRegex(Refused,"hooks"):
            repo.commit({"a.rs":owned},snapshot,"first")
        self.assertFalse((self.root/"bypassed").exists())
        hook.unlink()
        self.other.write_text("line\n"*97)
        with self.assertRaisesRegex(Refused,"independent review"):
            repo.commit({"a.rs":owned},snapshot,"second")
        self.assertEqual(self.git("show","HEAD:src/a.rs"),b"old\r\n")
        self.other.write_text("line\n"*96)
        repo.commit({"a.rs":owned},snapshot,"third")

    def test_same_head_different_branch_during_transaction(self):
        repo=self.repo
        snapshot=repo.snapshot()
        state,_=repo.inspect("a.rs",snapshot)
        snapshot,owned=repo.stage("a.rs",snapshot,state)
        publish=repo.publish
        def change_branch(oid, expected):
            self.git("branch","other")
            self.git("symbolic-ref","HEAD","refs/heads/other")
            publish(oid,expected)
        repo.publish=change_branch
        with self.assertRaises(Refused):
            repo.commit({"a.rs":owned},snapshot,"decline")
        self.assertEqual(self.git("rev-parse","HEAD").strip().decode(),snapshot["head"])
        self.assertFalse((self.root/".git/index.lock").exists())

    def test_in_progress_and_attribute_conversion_block_staging(self):
        snapshot=self.repo.snapshot()
        state,_=self.repo.inspect("a.rs",snapshot)
        operation=self.root/".git/MERGE_HEAD"
        operation.touch()
        with self.assertRaises(Refused):
            self.repo.stage("a.rs",snapshot,state)
        operation.unlink()
        (self.root/".gitattributes").write_text("*.rs text eol=lf\n")
        with self.assertRaises(Refused):
            self.repo.stage("a.rs",snapshot,state)
        self.assertEqual(self.git("show",":src/a.rs"),b"old\r\n")

    def test_preexisting_index_change_is_protected(self):
        snapshot=self.repo.snapshot()
        self.git("add","src/a.rs")
        self.path.write_text("unstaged")
        snapshot=self.repo.snapshot()
        state,_=self.repo.inspect("a.rs",snapshot)
        with self.assertRaises(Refused):
            self.repo.stage("a.rs",snapshot,state)
        self.assertEqual(self.git("show",":src/a.rs"),b"changed\r\n")

    def test_new_file_review_and_unstage(self):
        from local_git import execute
        new = self.source/"new.rs"
        new.write_bytes(b"one\r\ntwo\n")
        snapshot = self.repo.snapshot()
        request = dict(root=str(self.root),source=str(self.source),roots=self.repo.identities,
                       snapshot=snapshot,path="new.rs",operation="inspect")
        view = execute(request)
        self.assertEqual(view["rows"][-1], [2, "+ 'two\\n'"])
        snapshot,owned=self.repo.stage("new.rs",snapshot,view["state"])
        self.repo.stage("new.rs",snapshot,owned,undo=owned)
        self.assertEqual(self.git("ls-files","src/new.rs"),b"")
        self.assertEqual(new.read_bytes(),b"one\r\ntwo\n")


    def test_unstage_after_another_edit(self):
        snapshot = self.repo.snapshot()
        state, _ = self.repo.inspect("a.rs", snapshot)
        snapshot, owned = self.repo.stage("a.rs", snapshot, state)
        self.path.write_text("still editing")
        with self.assertRaises(Refused):
            self.repo.commit({"a.rs": owned}, snapshot, "stale")
        current, _ = self.repo.inspect("a.rs", snapshot)
        self.repo.stage("a.rs", snapshot, current, undo=owned)
        self.assertEqual(self.path.read_text(), "still editing")
        self.assertEqual(self.git("show", ":src/a.rs"), b"old\r\n")

    def test_filter_is_never_started_and_legacy_conversion_blocks_staging(self):
        self.git("config", "filter.probe.clean", "touch unexpected && cat")
        attrs = self.root / ".gitattributes"
        for rule in ("filter=probe", "crlf"):
            attrs.write_text("*.rs " + rule + "\n")
            self.path.write_bytes(b"new\r\n")
            repo = Repository(self.root, self.source)
            snapshot = repo.status()["snapshot"]
            change, _ = repo.inspect("a.rs", snapshot)
            with self.assertRaisesRegex(Refused, "conversion"):
                repo.stage("a.rs", snapshot, change)
            self.assertFalse((self.root / "unexpected").exists())
        attrs.unlink()
        repo.stage("a.rs", snapshot, change)

    def test_nested_scope_and_ignored_tracked_file(self):
        nested = self.source / "nested"
        nested.mkdir()
        target = nested / "inner.rs"
        target.write_text("old")
        self.git("add", "src/nested/inner.rs")
        target.write_text("updated")
        repo = Repository(self.root, nested)
        self.assertEqual(repo.status()["entries"], [["AM", "inner.rs"]])
        (self.root / ".gitignore").write_text("inner.rs\n")
        self.assertEqual(repo.status()["entries"], [])
        self.assertEqual(repo.status()["omitted"], 1)

    def test_binary_review_and_large_source_navigation(self):
        from local_git import difference
        marker = self.root / ".agents/skills/adversarial-review/SKILL.md"
        marker.parent.mkdir(parents=True)
        marker.touch()
        self.other.write_bytes(b"a\0b")
        with self.assertRaisesRegex(Refused, "Binary"):
            self.repo.safeguards("HEAD")
        prefix = "line\n" * 6000
        rows = difference("Staged", prefix+"old", prefix+"new", "first\n"+prefix+"new")
        self.assertEqual(rows[0][0], 6002)
        self.assertEqual(difference("deleted", "x\ny\n", "x\n")[0][0], 1)


if __name__ == "__main__":
    unittest.main()
