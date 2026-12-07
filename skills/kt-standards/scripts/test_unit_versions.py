"""Tests of unit_versions.py, run by `python3 -m unittest` in this folder."""

import os
import random
import shutil
import tempfile
import unittest

import unit_versions


def draw_files(rng):
    """Return (current, kept, the paths of current that are changed or new),
    drawn so that equal, changed, new and kept-only files meet."""
    current, kept, expected = {}, {}, []
    for n in range(rng.randrange(0, 8)):
        path = "checks/f%d.md" % n if rng.random() < 0.3 else "f%d.md" % n
        fate = rng.choice(["equal", "changed", "new", "kept only"])
        if fate == "equal":
            current[path] = kept[path] = b"same"
        elif fate == "changed":
            current[path], kept[path] = b"new", b"old"
            expected.append(path)
        elif fate == "new":
            current[path] = b"new"
            expected.append(path)
        else:
            kept[path] = b"gone"
    return current, kept, expected


def make_unit(root, files):
    """Write files, a mapping from a path in the unit folder to bytes, below root."""
    for path, data in files.items():
        full = os.path.join(root, *path.split("/"))
        os.makedirs(os.path.dirname(full), exist_ok=True)
        with open(full, "wb") as f:
            f.write(data)


class ChoiceTest(unittest.TestCase):
    def test_the_changed_files_are_those_that_differ_from_their_copy(self):
        seed = random.randrange(1 << 32)
        rng = random.Random(seed)
        for _ in range(500):
            current, kept, expected = draw_files(rng)
            self.assertEqual(unit_versions.changed_files(current, kept), expected,
                             "seed %d" % seed)

    def test_the_next_version_folder_counts_from_one(self):
        # Each row holds the names of the versions folder and the name of the
        # next version folder of the plan stage's step `check`.
        rows = {
            "first": ([], "0001-kt-plan-check"),
            "after two": (["0001-kt-plan-check", "0002-kt-build-review"], "0003-kt-plan-check"),
            "past four digits": (["9999-kt-plan-check"], "10000-kt-plan-check"),
            "stray": (["notes"], "0001-kt-plan-check"),
        }
        for name, (names, expected) in rows.items():
            with self.subTest(name):
                self.assertEqual(unit_versions.next_version_folder(names, "kt-plan", "check"),
                                 expected)

    def test_the_latest_copy_of_a_file_is_its_newest(self):
        # x-plan.md has a copy in 0001 and in 0003, given out of order, so a
        # pass that keeps the first copy it meets fails.
        folders = {"0003-c": {"x-plan.md": b"v3"}, "0001-a": {"x-plan.md": b"v1"},
                   "0002-b": {"seed.md": b"s"}, "notes": {"x-plan.md": b"n"}}
        self.assertEqual(unit_versions.latest_copies(folders),
                         {"x-plan.md": b"v3", "seed.md": b"s"})


class FolderTest(unittest.TestCase):
    def setUp(self):
        self.unit = tempfile.mkdtemp(prefix="unit-versions-")
        self.addCleanup(shutil.rmtree, self.unit)

    def test_the_reads_tell_the_files_from_their_copies(self):
        make_unit(self.unit, {"x-plan.md": b"v4", "checks/a.md": b"a",
                              "versions/0001-a/x-plan.md": b"v1"})
        self.assertEqual(unit_versions.read_unit_files(self.unit),
                         {"x-plan.md": b"v4", "checks/a.md": b"a"})
        self.assertEqual(unit_versions.read_version_folders(self.unit),
                         {"0001-a": {"x-plan.md": b"v1"}})

    def test_a_keep_copies_only_the_changed_files(self):
        # Each row holds the files written after a first keep, and the
        # entries at the top of the folder that the second keep makes, None
        # where it makes no folder. A copy of `checks/a.md` lies in a folder
        # `checks/` of the version folder.
        rows = {"changed": ({"x-plan.md": b"v2"}, ["x-plan.md"]), "unchanged": ({}, None),
                "in checks": ({"checks/a.md": b"a"}, ["checks"])}
        for name, (written, copied) in rows.items():
            with self.subTest(name):
                unit = os.path.join(self.unit, name)
                make_unit(unit, {"x-plan.md": b"v1", "seed.md": b"s"})
                self.assertEqual(unit_versions.keep_versions(unit, "kt-plan", "write"),
                                 "0001-kt-plan-write")
                make_unit(unit, written)
                kept = unit_versions.keep_versions(unit, "kt-plan", "check")
                versions = os.path.join(unit, unit_versions.VERSIONS_FOLDER)
                if copied is None:
                    self.assertIsNone(kept)
                    self.assertEqual(os.listdir(versions), ["0001-kt-plan-write"])
                else:
                    self.assertEqual(kept, "0002-kt-plan-check")
                    self.assertEqual(sorted(os.listdir(os.path.join(versions, kept))), copied)


if __name__ == "__main__":
    unittest.main()
