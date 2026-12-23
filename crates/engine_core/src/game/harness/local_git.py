"""Fixed Git operations for the local review panel. No provider protocol."""
from contextlib import contextmanager
from pathlib import Path
import hashlib
import json
import os
import re
import stat
import subprocess
import tempfile
import time
import threading
import difflib

LIMIT = 2 * 1024 * 1024
CHANGED = "Repository changed. Inspect again."


class Refused(Exception):
    pass


def require(condition, message=CHANGED):
    if not condition:
        raise Refused(message)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def environment():
    clean = {key: value for key, value in os.environ.items()
             if not key.upper().startswith("GIT_") and key not in ("ADV_REVIEWED", "PAGER")}
    clean.update(GIT_LITERAL_PATHSPECS="1", GIT_OPTIONAL_LOCKS="0", GIT_NO_LAZY_FETCH="1",
                 GIT_TERMINAL_PROMPT="0", GIT_ALLOW_PROTOCOL="", GIT_NO_REPLACE_OBJECTS="1",
                 LC_ALL="C")
    return clean


def regular(path, limit=LIMIT):
    info = path.lstat()
    require(stat.S_ISREG(info.st_mode) and info.st_nlink == 1, "Only regular single-link files are supported.")
    require(info.st_size <= limit, "Index exceeds 2 MiB." if limit == LIMIT else "File exceeds 512 KiB.")
    with path.open("rb") as source:
        require(os.path.samestat(info, os.fstat(source.fileno())))
        data = source.read(limit + 1)
        require(len(data) == info.st_size)
        return data


def identity(directory):
    info = directory.lstat()
    require(stat.S_ISDIR(info.st_mode))
    return [info.st_dev, info.st_ino]


class Repository:
    def __init__(self, root, source):
        self.root = Path(root)
        self.source = Path(source)
        require(self.root.resolve(strict=True) == self.root and
                self.source.resolve(strict=True) == self.source and
                self.source.is_relative_to(self.root))
        for parent in (self.source,*self.source.parents):
            if parent == self.root:
                break
            require(not os.path.lexists(parent / ".git"))
        self.prefix = self.source.relative_to(self.root).parts
        self.git = self.root / ".git"
        self.index = self.git / "index"
        self.identities = [identity(path) for path in (self.root, self.source, self.git)]
        self.deadline = time.monotonic() + 25
        self.command = ["git", "--no-pager", "-c", "core.fsmonitor=false",
                        "-c", "core.untrackedCache=false", "-c", "color.ui=false",
                        "-c", "maintenance.auto=false", "-c", "gc.auto=0"]
        self.env = environment()
        config = self.run("config", "--null", "--list")
        names = [item.partition(b"\n")[0].lower() for item in config.split(b"\0")]
        require(not any(re.fullmatch(rb"(extensions\.partialclone|remote\..*\.promisor)", key)
                        for key in names), "Partial clones are unsupported.")
        # Even a read-only status can invoke a clean driver on a tracked file.
        drivers = set()
        for row in config.split(b"\0"):
            key = row.partition(b"\n")[0]
            if key.lower().startswith(b"filter.") and key.lower().endswith((b".clean", b".process")):
                name = key.split(b".", 1)[1].rsplit(b".", 1)[0]
                require(re.fullmatch(rb"[a-zA-Z0-9_.-]{1,100}", name), "Unsupported Git filter name.")
                drivers.add(name.decode())
        require(len(drivers) <= 32, "Too many Git filters.")
        for name in sorted(drivers):
            for setting in ("clean=", "process=", "required=false"):
                self.command.extend(["-c", f"filter.{name}.{setting}"])
        self.config = digest(self.run("config", "--null", "--list"))
        require(self.run("rev-parse", "--show-toplevel").rstrip(b"\n").decode() == str(self.root))
        require(self.run("rev-parse", "--absolute-git-dir").rstrip(b"\n").decode() == str(self.git))

    def run(self, *args, data=b"", index=None, allowed=(0,)):
        env = self.env if index is None else dict(self.env, GIT_INDEX_FILE=str(index))
        if args[0]=="check-ignore":
            env={key:value for key,value in env.items() if key!="GIT_LITERAL_PATHSPECS"}
        # Only consume bounded output. An oversized listing is never a partial approval.
        with subprocess.Popen([*self.command, *args], cwd=self.root, env=env, stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, stderr=subprocess.DEVNULL) as process:
            result = bytearray()

            def collect():
                result.extend(process.stdout.read(LIMIT + 1))
                if len(result) > LIMIT and process.poll() is None:
                    process.kill()

            reader = threading.Thread(target=collect, daemon=True)
            reader.start()
            try:
                if data:
                    process.stdin.write(data)
                process.stdin.close()
                process.wait(timeout=max(0.01, self.deadline - time.monotonic()))
            except subprocess.TimeoutExpired:
                process.kill()
                raise Refused("Git timed out. Inspect the repository again.")
            finally:
                reader.join(timeout=1)
            require(not reader.is_alive() and len(result) <= LIMIT,
                    "Git output incomplete. Review a smaller change.")
            require(process.returncode in allowed, "Git refused the operation. Check repository state.")
            return bytes(result)

    def path(self, relative):
        require(isinstance(relative, str) and 0 < len(relative) <= 512)
        path = self.source
        for part in relative.split("/"):
            require(part and not part.startswith(".") and
                    all(letter.isalnum() or letter in "_- . " for letter in part))
            path = path / part
            if path != self.source / relative:
                require(identity(path)[0] == self.identities[1][0])
                require(not os.path.lexists(path / ".git"))
        require(os.path.lexists(path), "Deleted files cannot be reviewed here.")
        require(path.resolve(strict=True) == path, "Symbolic links are unsupported.")
        return path, path.relative_to(self.root).as_posix()

    def snapshot(self):
        branch = self.run("symbolic-ref", "--quiet", "HEAD", allowed=(0, 1)).strip().decode()
        head = self.run("rev-parse", "--verify", "--quiet", "HEAD", allowed=(0, 1)).strip().decode()
        index = digest(regular(self.index)) if self.index.exists() else ""
        return dict(branch=branch, head=head, index=index, config=self.config, roots=self.identities)

    def status(self):
        before = self.snapshot()
        output = self.run("status", "--porcelain=v1", "-z", "--no-renames",
                          "--untracked-files=all", "--ignore-submodules=none", "--", self.source)
        entries = []
        omitted = 0
        names = []
        require(output.count(b"\0") <= 2000, "Too many changes. Review a smaller project.")
        for item in output.split(b"\0"):
            if item:
                require(len(item) > 3 and item[2] == 32)
                try:
                    name = Path(item[3:].decode()).relative_to(Path(*self.prefix))
                except UnicodeDecodeError:
                    omitted += 1
                    continue
                names.append(item[3:])
                entries.append([item[:2].decode(), name.as_posix()])
        if names:
            ignored = set(self.run("check-ignore", "-z", "--no-index", "--stdin",
                                   data=b"\0".join(names)+b"\0", allowed=(0, 1)).split(b"\0"))
            entries = [entry for name, entry in zip(names, entries) if name not in ignored]
            omitted += len(names)-len(entries)
        require(before == self.snapshot())
        return dict(snapshot=before, entries=entries, omitted=omitted)

    def verify_state(self, expected):
        require(os.name=="posix", "Repository writes currently require a Unix host.")
        require(self.snapshot() == expected)
        require(digest(self.run("config", "--null", "--list")) == self.config)
        require(not self.run("config","--get-regexp",r"^(core\.hookspath|hook\..*)$",allowed=(0,1)),
                "Configured hooks. Inspection only.")
        require(not os.access(self.git / "hooks/post-index-change",os.X_OK),
                "Index hook configured. Inspection only.")
        require(expected["branch"].startswith("refs/heads/") and expected["head"],
                "Detached or unborn HEAD. Inspection only.")
        markers = ["MERGE_HEAD", "REVERT_HEAD", "CHERRY_PICK_HEAD", "BISECT_START", "rebase-apply",
                   "rebase-merge", "sequencer", "AUTO_MERGE", "commondir", "index.sparse"]
        require(not any(os.path.lexists(self.git / marker) for marker in markers)
                and not self.run("ls-files", "-u", "-z"),
                "Merge, conflict, linked worktree or operation in progress.")
        require(not self.run("config", "--get-regexp",
                            r"^(core\.(sparsecheckout|splitindex|worktree)|extensions\.refstorage)$",
                            allowed=(0, 1)), "Unsupported repository configuration.")

    def indexed(self, path, head=False, index=None):
        data = (self.run("ls-tree", "-z", "HEAD", "--", path) if head else
                self.run("ls-files", "--stage", "-z", "--", path, index=index))
        if not data:
            return None
        header, name = data.split(b"\t", 1)
        require(name == path.encode() + b"\0")
        mode, middle, end = header.decode().split()
        require(mode in ("100644", "100755") and (middle == "blob" if head else end == "0"),
                "Unsupported mode or unresolved change.")
        return [mode, end if head else middle]

    def blob(self, entry):
        if entry is None:
            return b""
        require(int(self.run("cat-file", "-s", entry[1])) <= 512 * 1024, "Blob too large.")
        return self.run("cat-file", "blob", entry[1])

    def inspect(self, relative, snapshot):
        require(self.snapshot() == snapshot)
        work, path = self.path(relative)
        require(not self.run("check-ignore", "-z", "--no-index", "--stdin",
                             data=path.encode()+b"\0", allowed=(0, 1)), "Ignored file.")
        original = self.indexed(path, True) if snapshot["head"] else None
        staged = self.indexed(path)
        before, current = self.blob(original), self.blob(staged)
        info = work.lstat()
        raw = regular(work, 512 * 1024)
        require(all(b"\0" not in data for data in (before, current, raw)), "Binary file.")
        mode = "100755" if info.st_mode & stat.S_IXUSR else "100644"
        state = dict(original=original, staged=staged, work=digest(raw), mode=mode,
                     identity=[info.st_dev, info.st_ino, info.st_mtime_ns])
        require(info.st_dev == self.identities[1][0])
        require(self.snapshot() == snapshot)
        try:
            return state, [data.decode() for data in (before, current, raw)]
        except UnicodeDecodeError:
            raise Refused("Non-UTF-8 text cannot be reviewed.")

    @contextmanager
    def exclusive(self, expected):
        lock = self.index.with_suffix(".lock")
        try:
            descriptor = os.open(lock, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
        except FileExistsError:
            raise Refused("Git index locked. Wait for the writer or ask the repository owner.")
        info = os.fstat(descriptor)
        try:
            self.verify_state(expected)
            previous = self.index.lstat()
            require(info.st_uid == previous.st_uid and info.st_gid == previous.st_gid,
                    "Index owner or group would change.")
            os.fchmod(descriptor, previous.st_mode & 0o777)
            with tempfile.TemporaryDirectory(dir=self.git, prefix="f8-") as directory:
                yield Path(directory) / "index", descriptor, lock
        finally:
            os.close(descriptor)
            if lock.exists() and os.path.samestat(info, lock.lstat()):
                lock.unlink()

    def safe_path(self, path, state):
        attrs = self.run("check-attr", "-z", "filter", "ident", "working-tree-encoding",
                         "text", "eol", "crlf", "--", path).split(b"\0")[2::3]
        require(len(attrs)==6 and all(value in (b"unspecified", b"unset") for value in attrs)
                and self.run("config", "--get", "core.autocrlf", allowed=(0, 1)).strip()
                in (b"", b"false"), "File conversion configured. Inspection only.")
        require(all(item is None or item[0] == state["mode"]
                    for item in (state["original"], state["staged"])), "Mode changed. Inspection only.")
        if state["staged"]:
            require(self.run("ls-files", "-v", "-z", "--", path).startswith(b"H "),
                    "Special index flags. Inspection only.")
        if not state["original"]:
            require(not self.run("diff", "--no-ext-diff", "--no-textconv", "--no-renames",
                                 "--name-only", "--diff-filter=D", "HEAD"),
                    "Deletion anywhere in this repository blocks new files. Check for renames.")

    def stage(self, relative, snapshot, state, undo=None):
        with self.exclusive(snapshot) as (private, descriptor, lock):
            _, path = self.path(relative)
            observed, texts = self.inspect(relative, snapshot)
            require(state == observed)
            self.safe_path(path, state)
            if undo is None:
                require(state["original"] == state["staged"], "Already staged. Independent work is protected.")
                raw = texts[2].encode()
                oid = self.run("hash-object", "-w", "--stdin", data=raw).strip().decode()
                entry = [state["mode"], oid]
                require(entry != state["original"], "No file change.")
            else:
                require(undo and state["original"] != state["staged"] and
                        all(undo[key] == state[key] for key in ("original", "staged", "mode")),
                        "Index entry no longer matches the file staged by F8.")
                entry = state["original"]
            private.write_bytes(regular(self.index))
            self.install(private, path, entry)
            require(self.indexed(path, index=private) == entry)
            with os.fdopen(os.dup(descriptor), "wb") as output:
                output.write(regular(private))
                output.flush()
                os.fsync(output.fileno())
            require(self.inspect(relative, snapshot)[0] == state)
            self.verify_state(snapshot)
            require(os.path.samestat(os.fstat(descriptor), lock.lstat()))
            os.replace(lock, self.index)
        updated = self.snapshot()
        require(updated == dict(snapshot, index=updated["index"]))
        require(self.inspect(relative, updated)[0] == dict(state, staged=entry))
        return updated, dict(state, staged=entry)

    def install(self, private, path, entry):
        if entry:
            self.run("update-index", "--add", "--cacheinfo", ",".join([*entry, path]), index=private)
        else:
            self.run("update-index", "--force-remove", "--", path, index=private)

    def safeguards(self, tree):
        require(not self.run("config", "--get-regexp",
                            r"^(core\.hookspath|commit\.gpgsign|hook\..*|commit\.template|user\.signingkey)$",
                            allowed=(0, 1)), "Hooks or commit policies configured. External review required.")
        hooks = self.git / "hooks"
        if os.path.lexists(hooks):
            identity(hooks)
            require(not any(not path.name.endswith(".sample") and os.access(path, os.X_OK)
                            for path in hooks.iterdir()), "Active Git hooks. Use the repository commit workflow.")
        marked = any(os.path.lexists(self.root / name / "skills/adversarial-review/SKILL.md")
                     for name in (".agents", ".claude", ".kimi-code"))
        if marked:
            for args in [("--cached",), ("HEAD",), ("HEAD", tree)]:
                change = self.run("diff", "--no-ext-diff", "--no-textconv", "--no-renames",
                                  "--numstat", "-z", *args)
                size = 0
                for line in change.split(b"\0"):
                    if line:
                        added, removed, _ = line.split(b"\t", 2)
                        require(added.isdigit() and removed.isdigit(),
                            "Binary change in repository. Independent review required outside F8.")
                        size += int(added) + int(removed)
                require(size < 100, "This change requires independent review outside F8.")
        for parent in (self.root, *self.root.parents):
            require(not os.path.lexists(parent / "scripts/wiki-commit-hook.py"),
                    "Working-set wiki gate requires external review.")

    def publish(self, oid, expected):
        with subprocess.Popen([*self.command, "update-ref", "--stdin"], cwd=self.root,
                              env=self.env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.DEVNULL, text=True) as process:
            # Closing a prepared transaction before commit aborts it. A lost
            # acknowledgement after commit must be treated as indeterminate.
            deadline = threading.Timer(max(0.01, self.deadline-time.monotonic()), process.kill)
            deadline.start()
            try:
                process.stdin.write(f"start\nupdate HEAD {oid} {expected['head']}\nprepare\n")
                process.stdin.flush()
                require(process.stdout.readline() == "start: ok\n")
                require(process.stdout.readline() == "prepare: ok\n")
                # Preparing HEAD locks both the symbolic name and the current branch.
                self.verify_state(expected)
                require(time.monotonic() < self.deadline, "Timed out before commit.")
                process.stdin.write("commit\n")
                process.stdin.flush()
                require(process.stdout.readline() == "commit: ok\n", "Uncertain commit. Refresh before retry.")
                process.stdin.close()
                process.wait(timeout=max(0.01, self.deadline-time.monotonic()))
            except (BrokenPipeError, subprocess.TimeoutExpired):
                process.kill()
                raise Refused("Commit outcome uncertain. Inspect HEAD and index before retry.")
            finally:
                deadline.cancel()
                process.stdin.close()
        require(process.returncode == 0, "Uncertain commit. Refresh before retry.")

    def commit(self, selected, snapshot, subject):
        require(0 < len(selected) <= 8 and 0 < len(subject.encode()) <= 120
                and subject == subject.strip() and all(letter.isalnum() or (letter.isascii() and letter.isprintable()) for letter in subject)
                and not subject.lower().startswith(("adversarial-review-skipped:", "skip-signed-off-by:")),
                "Select reviewed files and enter a printable single-line subject.")
        with self.exclusive(snapshot) as (private, _, _):
            require(not self.run("config","--get-regexp",r"^commit\.gpgsign$",allowed=(0,1)),
                    "Signing configured. Use the repository workflow.")
            self.run("read-tree", snapshot["head"], index=private)
            for relative, state in selected.items():
                observed, texts = self.inspect(relative, snapshot)
                require(state == observed and state["staged"] and state["staged"] != state["original"]
                        and texts[1] == texts[2])
                _, path = self.path(relative)
                self.safe_path(path, state)
                self.install(private, path, state["staged"])
            tree = self.run("write-tree", index=private).strip().decode()
            self.safeguards(tree)
            oid = self.run("commit-tree", tree, "-p", snapshot["head"], "-m", subject).strip().decode()
            content = self.run("cat-file", "commit", oid)
            headers, body = content.split(b"\n\n", 1)
            require(headers.splitlines()[:2] == [b"tree "+tree.encode(), b"parent "+snapshot["head"].encode()]
                    and body == subject.encode() + b"\n")
            self.safeguards(tree)
            for relative, state in selected.items():
                require(self.inspect(relative,snapshot)[0] == state)
            self.publish(oid, snapshot)
        require(self.snapshot() == dict(snapshot, head=oid), f"Check new commit {oid}. Repository changed.")
        for relative, state in selected.items():
            require(self.inspect(relative, self.snapshot())[0] == dict(state,original=state["staged"]),
                    f"Saved {oid}. Files changed after approval. Inspect again.")
        return oid


def lines(text):
    # Rust source positions count LF boundaries, not Unicode line separators.
    parts = text.split("\n")
    return [line+"\n" for line in parts[:-1]] + ([parts[-1]] if parts[-1] else [])


def operations(before, after):
    first = 0
    size = min(len(before), len(after))
    while first < size and before[first] == after[first]:
        first += 1
    left, right = len(before), len(after)
    while min(left, right) > first and before[left-1] == after[right-1]:
        left -= 1
        right -= 1
    require(max(left, right)-first <= 4000, "Changed span exceeds 4000 lines.")
    matcher = difflib.SequenceMatcher(None, before[first:left], after[first:right])
    result = [("equal", 0, first, 0, first)] if first else []
    result += [(tag, a+first, b+first, c+first, d+first)
               for tag, a, b, c, d in matcher.get_opcodes()]
    if left < len(before):
        result.append(("equal", left, len(before), right, len(after)))
    return result


def difference(label, original, updated, work=None):
    if original == updated:
        return []
    before, after = lines(original), lines(updated)
    current = after if work is None or updated == work else lines(work)
    mapping = [] if current is after else operations(after, current)

    def location(number):
        for tag, first, last, start, end in mapping:
            if first <= number < last:
                number = start + min(number-first, max(0, end-start-1))
                break
        return max(1, min(number+1, len(current)))

    rows = []
    for tag, first, last, start, end in operations(before, after):
        if tag == "equal":
            continue
        anchor = location(start)
        if not rows:
            rows.append([anchor, label])
        rows.append([anchor, f"@@ -{first+1} +{start+1} @@"])
        for index in range(max(0, start-2), start):
            if first >= start-index and before[first-start+index] == after[index]:
                rows.append([anchor, "  "+ascii(after[index])])
        rows.extend([anchor, "- "+ascii(text)] for text in before[first:last])
        rows.extend([location(index), "+ "+ascii(after[index])] for index in range(start, end))
        for offset in range(min(2, len(before)-last, len(after)-end)):
            if before[last+offset] != after[end+offset]:
                break
            rows.append([anchor, "  "+ascii(after[end+offset])])
        require(len(rows) <= 256 and sum(len(text) for _, text in rows) <= 8192,
                "Diff exceeds review limit. No approval available.")
    return rows


def execute(request):
    repo = Repository(request["root"],request["source"])
    require(repo.identities == request["roots"])
    operation = request["operation"]
    if operation == "status":
        return repo.status()
    snapshot = request["snapshot"]
    if operation == "validate":
        for relative, state in request["selected"].items():
            require(repo.inspect(relative, snapshot)[0] == state,
                    "Staged file changed. Unstage after review or release its F8 selection.")
        return dict(snapshot=snapshot)
    if operation == "commit":
        return dict(commit=repo.commit(request["selected"], snapshot, request["subject"]))
    path = request["path"]
    if operation == "inspect":
        state,(before,staged,raw)=repo.inspect(path,snapshot)
        rows = difference("Staged",before,staged,raw) + difference("Unstaged",staged,raw)
        require(rows, "No supported text difference.")
        return dict(state=state,rows=rows)
    require(operation in ("stage","unstage"))
    snapshot,state = repo.stage(path,snapshot,request["state"],
                                request["owned"] if operation=="unstage" else None)
    return dict(snapshot=snapshot,state=state)


if __name__ == "__main__":
    import sys
    try:
        request = json.loads(sys.stdin.buffer.read(131072))
        result = execute(request)
        print(json.dumps(result))
    except Refused as error:
        print(json.dumps(dict(error=str(error))))
    except (ValueError, OSError, KeyError, TypeError, subprocess.SubprocessError):
        print(json.dumps(dict(error="Git operation incomplete. Inspect again before retry.")))
