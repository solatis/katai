"""Tests of the seed's copies of what the build's step script holds, against
the build's script in the clone."""

import json
import os
import re
import subprocess
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import state  # noqa: E402
import step  # noqa: E402

SKILLS = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
BUILD_SCRIPTS = os.path.join(SKILLS, "kt-build", "scripts")


class TextsOfTheCloneTest(unittest.TestCase):
    def test_the_form_of_the_handed_file_is_the_builds(self):
        # The build's step script writes the handed file, and the seed finds
        # a waiting unit by its name and its `Unit:` line.
        with open(os.path.join(BUILD_SCRIPTS, "step.py")) as f:
            build = f.read()
        for name in ("HANDED_SUFFIX", "UNIT_LINE"):
            with self.subTest(name):
                found = re.search(r'^%s = "([^"]+)"$' % name, build, re.M)
                self.assertEqual(found.group(1), getattr(state, name))

    def test_the_unit_of_a_plan_is_the_builds(self):
        # Both stages hold a module named `state`, so the build's
        # `unit_of_plan` runs in a child process in the build's scripts
        # folder, which prints its answer for each plan as JSON. The plans
        # are one with a `Unit:` line, one without, and one whose line is
        # empty.
        plans = [{"file": "a-plan.md", "Unit": "u"}, {"file": "solo-plan.md"},
                 {"file": "b-plan.md", "Unit": None}]
        code = ("import json, sys, step; "
                "print(json.dumps([step.unit_of_plan(p) for p in json.loads(sys.argv[1])]))")
        out = subprocess.run([sys.executable, "-B", "-c", code, json.dumps(plans)],
                             cwd=BUILD_SCRIPTS, check=True, capture_output=True, text=True).stdout
        self.assertEqual([step.unit_of_plan(p) for p in plans], json.loads(out))

if __name__ == "__main__":
    unittest.main()
