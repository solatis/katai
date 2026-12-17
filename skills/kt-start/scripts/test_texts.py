"""Tests of the seed's copies of what the scripts of other stages hold,
against those scripts in the clone."""

import os
import re
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import repo_state  # noqa: E402

SKILLS = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))


def constant_of(path, name):
    """Return the string value of the constant name in the script at path,
    or None where the script defines no such constant."""
    with open(path) as f:
        found = re.search(r'^%s = "([^"]+)"$' % name, f.read(), re.M)
    return found and found.group(1)


class TextsOfTheCloneTest(unittest.TestCase):
    def test_each_copied_file_name_equals_the_name_its_writer_uses(self):
        # Each row holds the constant and the script of the stage that
        # writes the file or the folder it names.
        homes = {"RECORD_FILE": os.path.join(SKILLS, "kt-postmortem", "scripts", "repo_state.py"),
                 "PLAN_SUFFIX": os.path.join(SKILLS, "kt-plan", "scripts", "repo_state.py")}
        for name, path in homes.items():
            with self.subTest(name):
                self.assertEqual(constant_of(path, name), getattr(repo_state, name))

    def test_each_copied_status_equals_the_status_its_writer_uses(self):
        # Each row holds the constant and the script of the stage whose step
        # writes the status.
        homes = {"MERGED_STATUS": os.path.join(SKILLS, "kt-merge", "scripts", "repo_state.py"),
                 "PLANNED_STATUS": os.path.join(SKILLS, "kt-plan", "scripts", "repo_state.py"),
                 "WAITING_STATUS": os.path.join(SKILLS, "kt-build", "scripts", "step.py")}
        for name, path in homes.items():
            with self.subTest(name):
                self.assertEqual(constant_of(path, name), getattr(repo_state, name))


if __name__ == "__main__":
    unittest.main()
