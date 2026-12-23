"""Executes the remote script's library and sync-target writers in a temp HOME."""
import base64, os, sys, tempfile, unittest

import remote_config as rc


def aux(rel, data, executable=False):
    return {"relative_path": rel, "content_base64": base64.b64encode(data).decode("ascii"),
            "executable": executable}


def read(path):
    with open(path, "rb") as handle:
        return handle.read()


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


class Library(Base):
    def listed(self):
        return [i for i in rc.library_source_list(self.lib)["items"] if i["category"] == "skills"][0]

    def test_listing_reports_truncation(self):
        self.big_skill(self.skill)
        self.assertTrue(self.listed()["incomplete"])

    def test_saving_skill_md_keeps_every_auxiliary(self):
        self.big_skill(self.skill)
        before = tree(self.skill)
        rc.library_source_write(self.lib, "skills/foo/SKILL.md", "new", None)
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
