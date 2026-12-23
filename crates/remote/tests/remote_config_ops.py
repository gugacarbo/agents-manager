"""Executes the remote script's library and sync-target writers in a temp HOME."""
import base64, json, os, sys, tempfile, time, unittest

import remote_config as rc

rc.configure(json.loads(os.environ["AGENTS_MANAGER_MANIFEST"]))


def aux(rel, data, executable=False):
    return {"relative_path": rel, "content_base64": base64.b64encode(data).decode("ascii"),
            "executable": executable}


def read(path):
    with open(path, "rb") as handle:
        return handle.read()


def digest(data):
    return rc.hashlib.sha256(data).hexdigest()


def tree(root):
    out = {}
    for base, _, files in os.walk(root):
        for name in files:
            path = os.path.join(base, name)
            key = os.path.relpath(path, root)
            out[key] = os.readlink(path) if os.path.islink(path) else read(path)
    return out


def put(path, data=b"x", mode=0o644):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as handle:
        handle.write(data)
    os.chmod(path, mode)


class Base(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        rc.home = os.path.join(self.tmp.name, "home")
        os.makedirs(rc.home)
        self.lib = os.path.join(self.tmp.name, "lib")
        self.skill = os.path.join(self.lib, "skills", "foo")
        self.target = os.path.join(rc.home, ".claude", "skills", "foo")

    def tearDown(self):
        self.tmp.cleanup()

    def big_skill(self, root):
        put(os.path.join(root, "SKILL.md"), b"old")
        put(os.path.join(root, "big.bin"), b"\0" * (rc.MAX_SKILL_AUX_FILE_SIZE + 1))
        for index in range(rc.MAX_SKILL_AUX_FILES + 3):
            put(os.path.join(root, "refs", "f%03d" % index))


class HomeBehindSymlink(Base):
    def test_home_symlink_is_resolved_once_and_links_below_it_stay_refused(self):
        real = os.path.join(self.tmp.name, "real-home")
        link = os.path.join(self.tmp.name, "link-home")
        os.makedirs(os.path.join(real, ".claude", "skills"))
        os.symlink(real, link)
        rc.home = rc.resolve_home(link)
        self.assertEqual(rc.home, os.path.realpath(real))
        os.close(rc.open_dir_chain([".claude", "skills"]))
        os.symlink(os.path.join(real, ".claude", "skills"), os.path.join(real, ".claude", "linked"))
        with self.assertRaises(OSError):
            os.close(rc.open_dir_chain(["linked"]))


class LibraryWriteMaintenance(Base):
    def test_library_write_sweeps_stale_orphans_and_keeps_the_target_mode(self):
        root = os.path.join(self.tmp.name, "lib-write")
        target = os.path.join(root, "mcps", "gh.json")
        put(target, b"{}", mode=0o640)
        stale = os.path.join(root, "mcps", ".agents-manager-stale")
        fresh = os.path.join(root, "mcps", ".agents-manager-fresh")
        put(stale, b"stale draft")
        put(fresh, b"in-flight draft")
        old = time.time() - 7200
        os.utime(stale, (old, old))
        rc.library_source_write(root, "mcps/gh.json", '{"a":1}', None, digest(b"{}"))
        self.assertEqual(read(target), b'{"a":1}')
        self.assertEqual(os.stat(target).st_mode & 0o777, 0o640)
        self.assertFalse(os.path.exists(stale))
        self.assertTrue(os.path.exists(fresh))
        self.assertEqual(sorted(os.listdir(os.path.dirname(target))), [".agents-manager-fresh", "gh.json"])


class NonUtf8Names(Base):
    def test_a_non_utf8_skill_name_does_not_break_discovery(self):
        skills = os.path.join(rc.home, ".claude", "skills")
        put(os.path.join(skills, "good", "SKILL.md"), b"# good")
        os.mkdir(os.path.join(os.fsencode(skills), b"bad-\xff"))
        put(os.path.join(skills, "bad-\udcff", "SKILL.md"), b"# bad")
        found = rc.discover_library()
        text = json.dumps(found, ensure_ascii=True)
        self.assertNotIn("\\udc", text)
        self.assertIn("good", text)


class StdinEncoding(Base):
    def test_utf8_request_is_written_whatever_the_stdin_encoding(self):
        import subprocess
        request = {"op": "library_source_write", "root_path": self.lib,
                   "rel_path": "skills/foo/SKILL.md", "content": "ação",
                   "aux_files": None, "expected_sha256": None, "index_entry": None}
        env = dict(os.environ, PYTHONIOENCODING="latin-1")
        script = os.path.join(os.path.dirname(os.path.abspath(rc.__file__)), "remote_config.py")
        subprocess.run([sys.executable, script], input=(json.dumps(request) + "\n").encode("utf-8"),
                       env=env, capture_output=True, check=True, timeout=30)
        self.assertEqual(read(os.path.join(self.skill, "SKILL.md")), "ação".encode("utf-8"))


class Library(Base):
    def listed(self):
        return [i for i in rc.library_source_list(self.lib)["items"] if i["category"] == "skills"][0]

    def test_listing_reports_truncation(self):
        self.big_skill(self.skill)
        self.assertTrue(self.listed()["incomplete"])

    def test_saving_skill_md_keeps_every_auxiliary(self):
        self.big_skill(self.skill)
        before = tree(self.skill)
        rc.library_source_write(self.lib, "skills/foo/SKILL.md", "new", None, digest(b"old"))
        before["SKILL.md"] = b"new"
        self.assertEqual(tree(self.skill), before)

    def test_full_replace_and_delete_refuse_an_incomplete_tree(self):
        self.big_skill(self.skill)
        before = tree(self.skill)
        with self.assertRaises(rc.IncompleteError):
            rc.library_source_write(self.lib, "skills/foo/SKILL.md", "new", [])
        with self.assertRaises(rc.IncompleteError):
            rc.library_source_delete(self.lib, "skills/foo/SKILL.md")
        self.assertEqual(tree(self.skill), before)

    def test_delete_with_symlink_removes_nothing(self):
        put(os.path.join(self.skill, "SKILL.md"))
        put(os.path.join(self.skill, "a"))
        os.symlink("/nonexistent", os.path.join(self.skill, "z"))
        before = tree(self.skill)
        with self.assertRaises(rc.IncompleteError):
            rc.library_source_delete(self.lib, "skills/foo/SKILL.md")
        self.assertEqual(tree(self.skill), before)


class LibraryConflicts(Base):
    def write(self, content, expected, **kwargs):
        return rc.library_source_write(
            self.lib, "skills/foo/SKILL.md", content, kwargs.get("files"), expected, kwargs.get("entry"))

    def test_stale_or_missing_expectation_is_a_conflict(self):
        put(os.path.join(self.skill, "SKILL.md"), b"theirs")
        for expected in (None, digest(b"mine")):
            for files in (None, []):
                self.assertEqual(self.write("new", expected, files=files), {"error": "conflict"})
        self.assertEqual(
            rc.library_source_delete(self.lib, "skills/foo/SKILL.md", digest(b"mine")),
            {"error": "conflict"})
        self.assertEqual(tree(self.skill), {"SKILL.md": b"theirs"})

    def test_full_replace_expects_the_tree_fingerprint(self):
        put(os.path.join(self.skill, "SKILL.md"), b"old")
        put(os.path.join(self.skill, "sub", "a"), b"1")
        os.makedirs(os.path.join(self.skill, "empty"))
        fingerprint = digest(b"SKILL.md" + b"old" + b"sub" + b"a" + b"1")
        self.write("new", fingerprint, files=[])
        self.assertEqual(tree(self.skill), {"SKILL.md": b"new"})

    def test_rename_is_persisted_in_the_index(self):
        entry = {"id": "skills--foo", "category": "skills", "agent": None, "name": "First"}
        self.write("a", None, entry=entry)
        self.write("a", digest(b"a"), entry=dict(entry, name="Renamed"))
        items = rc.library_source_list(self.lib)["items"]
        self.assertEqual([(i["id_hint"], i["name"]) for i in items], [("skills--foo", "Renamed")])

    def test_unreadable_index_is_not_overwritten(self):
        put(os.path.join(self.lib, "index.json"), b"{broken")
        with self.assertRaises(ValueError):
            self.write("a", None, entry={"id": "skills--foo", "category": "skills", "name": "n"})
        self.assertEqual(read(os.path.join(self.lib, "index.json")), b"{broken")
        self.assertFalse(os.path.exists(os.path.join(self.skill, "SKILL.md")))


class Executables(Base):
    def test_replace_keeps_and_carries_the_executable_bit(self):
        put(os.path.join(self.target, "SKILL.md"), b"old")
        put(os.path.join(self.target, "run.sh"), b"a", 0o755)
        snapshot = rc.read_sync_target("claude-code", "skills", "foo")
        self.assertEqual([f["executable"] for f in snapshot["aux_files"]], [True])
        rc.write_sync_target("claude-code", "skills", "foo", snapshot["fingerprint"], "new",
                             [aux("run.sh", b"b", True), aux("new.sh", b"c", True), aux("data", b"d")])
        modes = {name: os.stat(os.path.join(self.target, name)).st_mode & 0o777
                 for name in ("run.sh", "new.sh", "data")}
        self.assertEqual(modes, {"run.sh": 0o755, "new.sh": 0o700, "data": 0o600})


class SyncTarget(Base):
    def read(self):
        return rc.read_sync_target("claude-code", "skills", "foo")

    def write(self, expected, files):
        return rc.write_sync_target("claude-code", "skills", "foo", expected, "new", files)

    def test_incomplete_target_is_refused(self):
        self.big_skill(self.target)
        before = tree(self.target)
        with self.assertRaises(rc.IncompleteError):
            self.read()
        sha = rc.hashlib.sha256(b"old").hexdigest()
        with self.assertRaises(rc.IncompleteError):
            self.write(sha, [])
        self.assertEqual(tree(self.target), before)

    def test_directory_without_skill_md_is_a_conflict(self):
        put(os.path.join(self.target, "notes.md"), b"keep")
        self.assertEqual(self.read(), {"error": "conflict"})
        self.assertEqual(self.write(None, []), {"error": "conflict"})
        self.assertEqual(tree(self.target), {"notes.md": b"keep"})

    def test_failed_replace_leaves_previous_tree(self):
        put(os.path.join(self.target, "SKILL.md"), b"old")
        put(os.path.join(self.target, "run.sh"), b"old script")
        before = tree(self.target)
        real = rc.write_new_file_at
        calls = []

        def failing(*args):
            calls.append(args)
            if len(calls) == 2:
                raise OSError(28, "disk full")
            real(*args)

        rc.write_new_file_at = failing
        try:
            with self.assertRaises(OSError):
                self.write(self.read()["fingerprint"], [aux("a", b"1"), aux("b", b"2")])
        finally:
            rc.write_new_file_at = real
        self.assertEqual(tree(self.target), before)
        self.assertEqual(os.listdir(os.path.dirname(self.target)), ["foo"])

    def test_replace_removes_stale_files_and_staging(self):
        put(os.path.join(self.target, "SKILL.md"), b"old")
        put(os.path.join(self.target, "stale"), b"stale")
        result = self.write(self.read()["fingerprint"], [aux("sub/a", b"1")])
        self.assertEqual(tree(self.target), {"SKILL.md": b"new", "sub/a": b"1"})
        self.assertEqual(result["fingerprint"], self.read()["fingerprint"])
        self.assertEqual(os.listdir(os.path.dirname(self.target)), ["foo"])


class RemoteWriteSafety(Base):
    def library_skill(self):
        put(os.path.join(self.skill, "SKILL.md"), b"old")
        put(os.path.join(self.skill, "sub", "a"), b"1")
        return digest(b"SKILL.md" + b"old" + b"sub" + b"a" + b"1")

    def leftovers(self, path):
        return sorted(n for n in os.listdir(path) if n.startswith(".agents-manager-"))

    def patched(self, name, replacement):
        real = getattr(rc, name)
        setattr(rc, name, replacement(real))
        self.addCleanup(setattr, rc, name, real)

    def test_delete_refuses_a_skill_whose_auxiliaries_changed(self):
        seen = self.library_skill()
        put(os.path.join(self.skill, "sub", "from-another-host"), b"2")
        before = tree(self.skill)
        result = rc.library_source_delete(self.lib, "skills/foo/SKILL.md", digest(b"old"), seen)
        self.assertEqual(result, {"error": "conflict"})
        self.assertEqual(tree(self.skill), before)
        self.assertEqual(self.leftovers(os.path.dirname(self.skill)), [])

    def test_delete_removes_an_unchanged_skill(self):
        seen = self.library_skill()
        result = rc.library_source_delete(self.lib, "skills/foo/SKILL.md", digest(b"old"), seen)
        self.assertEqual(result, {"deleted": True})
        self.assertEqual(os.listdir(os.path.dirname(self.skill)), [])

    def test_delete_that_fails_halfway_is_unconfirmed_and_not_listed(self):
        self.library_skill()

        def failing(real):
            def remove(*args):
                raise OSError(5, "io")
            return remove

        self.patched("remove_dir_tree_at", failing)
        with self.assertRaises(rc.UnconfirmedError):
            rc.library_source_delete(self.lib, "skills/foo/SKILL.md", digest(b"old"))
        self.assertFalse(os.path.exists(self.skill))

    def test_index_failure_after_the_write_is_unconfirmed(self):
        entry = {"id": "skills--foo", "category": "skills", "agent": None, "name": "n"}

        def failing(real):
            def store(*args):
                raise OSError(28, "disk full")
            return store

        self.patched("store_index", failing)
        with self.assertRaises(rc.UnconfirmedError):
            rc.library_source_write(self.lib, "skills/foo/SKILL.md", "new", None, None, entry)
        self.assertEqual(read(os.path.join(self.skill, "SKILL.md")), b"new")

    def test_index_entry_added_during_the_write_survives(self):
        other = {"id": "rules--x", "category": "rules", "agent": None, "name": "other"}
        entry = {"id": "skills--foo", "category": "skills", "agent": None, "name": "n"}

        def concurrent(real):
            def write(*args, **kwargs):
                if args[1] == "SKILL.md":
                    put(os.path.join(self.lib, "index.json"), json.dumps([other]).encode())
                return real(*args, **kwargs)
            return write

        self.patched("atomic_write_at", concurrent)
        rc.library_source_write(self.lib, "skills/foo/SKILL.md", "new", None, None, entry)
        stored = json.loads(read(os.path.join(self.lib, "index.json")))
        self.assertEqual([e["id"] for e in stored], ["rules--x", "skills--foo"])

    def test_failure_after_a_sync_swap_is_unconfirmed(self):
        def failing(real):
            def fingerprint(*args):
                if os.path.exists(os.path.join(self.target, "SKILL.md")) \
                        and read(os.path.join(self.target, "SKILL.md")) == b"new":
                    raise OSError(5, "io")
                return real(*args)
            return fingerprint

        self.patched("fingerprint_dir", failing)
        with self.assertRaises(rc.UnconfirmedError):
            rc.write_sync_target("claude-code", "skills", "foo", None, "new", [])

    def test_replace_keeps_directory_modes(self):
        put(os.path.join(self.target, "SKILL.md"), b"old")
        put(os.path.join(self.target, "private", "a"), b"1")
        os.chmod(os.path.join(self.target, "private"), 0o500)
        os.chmod(self.target, 0o750)
        current = rc.read_sync_target("claude-code", "skills", "foo")["fingerprint"]
        rc.write_sync_target("claude-code", "skills", "foo", current, "new",
                             [aux("private/a", b"2"), aux("added/b", b"3")])
        modes = {name: os.stat(os.path.join(self.target, name)).st_mode & 0o777
                 for name in ("", "private", "added")}
        self.assertEqual(modes, {"": 0o750, "private": 0o500, "added": 0o750})

    def test_change_made_while_staging_is_a_conflict(self):
        put(os.path.join(self.target, "SKILL.md"), b"old")
        current = rc.read_sync_target("claude-code", "skills", "foo")["fingerprint"]

        def concurrent(real):
            def write(*args):
                put(os.path.join(self.target, "theirs"), b"keep")
                return real(*args)
            return write

        self.patched("write_new_file_at", concurrent)
        result = rc.write_sync_target("claude-code", "skills", "foo", current, "new", [])
        self.assertEqual(result, {"error": "conflict"})
        self.assertEqual(tree(self.target), {"SKILL.md": b"old", "theirs": b"keep"})
        self.assertEqual(os.listdir(os.path.dirname(self.target)), ["foo"])

    def test_change_made_after_the_caller_checked_is_a_conflict(self):
        put(os.path.join(self.target, "SKILL.md"), b"old")
        current = rc.read_sync_target("claude-code", "skills", "foo")["fingerprint"]

        def concurrent(real):
            def sweep(fd):
                put(os.path.join(self.target, "theirs"), b"keep")
                return real(fd)
            return sweep

        self.patched("sweep_orphans", concurrent)
        result = rc.write_sync_target("claude-code", "skills", "foo", current, "new", [])
        self.assertEqual(result, {"error": "conflict"})
        self.assertEqual(tree(self.target), {"SKILL.md": b"old", "theirs": b"keep"})

    def test_change_made_while_deleting_is_a_conflict(self):
        seen = self.library_skill()

        def concurrent(real):
            def digest_after_change(parent_fd, name):
                put(os.path.join(os.path.dirname(self.skill), name, "theirs"), b"keep")
                return real(parent_fd, name)
            return digest_after_change

        self.patched("tree_digest", concurrent)
        result = rc.library_source_delete(self.lib, "skills/foo/SKILL.md", digest(b"old"), seen)
        self.assertEqual(result, {"error": "conflict"})
        self.assertEqual(read(os.path.join(self.skill, "theirs")), b"keep")

    def test_empty_directories_do_not_change_the_fingerprint(self):
        put(os.path.join(self.target, "SKILL.md"), b"old")
        os.makedirs(os.path.join(self.target, "empty", "nested"))
        found = rc.read_sync_target("claude-code", "skills", "foo")["fingerprint"]
        self.assertEqual(found, digest(b"SKILL.md" + b"old"))

    def test_double_rename_failure_is_unconfirmed_and_keeps_the_previous_tree(self):
        put(os.path.join(self.target, "SKILL.md"), b"old")
        current = rc.read_sync_target("claude-code", "skills", "foo")["fingerprint"]
        real = os.rename
        calls = []

        def failing(*args, **kwargs):
            calls.append(args)
            if len(calls) > 1:
                raise OSError(5, "io")
            real(*args, **kwargs)

        rc.os.rename = failing
        try:
            with self.assertRaises(rc.UnconfirmedError):
                rc.write_sync_target("claude-code", "skills", "foo", current, "new", [])
        finally:
            rc.os.rename = real
        parent = os.path.dirname(self.target)
        [kept] = self.leftovers(parent)
        self.assertEqual(read(os.path.join(parent, kept, "SKILL.md")), b"old")

    def test_stale_temporary_trees_are_swept_but_previous_trees_are_kept(self):
        put(os.path.join(self.target, "SKILL.md"), b"old")
        parent = os.path.dirname(self.target)
        old = time.time() - 7200
        for name in ("stage-a", "del-b", "old-c"):
            path = os.path.join(parent, ".agents-manager-" + name)
            put(os.path.join(path, "SKILL.md"))
            os.utime(path, (old, old))
        put(os.path.join(parent, ".agents-manager-stage-fresh", "SKILL.md"))
        current = rc.read_sync_target("claude-code", "skills", "foo")["fingerprint"]
        rc.write_sync_target("claude-code", "skills", "foo", current, "new", [])
        self.assertEqual(self.leftovers(parent),
                         [".agents-manager-old-c", ".agents-manager-stage-fresh"])

    def test_refused_write_creates_no_directories(self):
        self.assertEqual(
            rc.library_source_write(self.lib, "skills/foo/SKILL.md", "new", [], digest(b"gone")),
            {"error": "conflict"})
        self.assertFalse(os.path.exists(self.lib))
        put(os.path.join(self.lib, "index.json"), b"{broken")
        entry = {"id": "skills--foo", "category": "skills", "name": "n"}
        with self.assertRaises(ValueError):
            rc.library_source_write(self.lib, "skills/foo/SKILL.md", "new", None, None, entry)
        self.assertEqual(os.listdir(self.lib), ["index.json"])


if __name__ == "__main__":
    unittest.main()
