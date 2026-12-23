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


if __name__ == "__main__":
    unittest.main()
