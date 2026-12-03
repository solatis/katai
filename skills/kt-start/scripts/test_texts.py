"""Tests of the seed's copies of what the build's step script holds, against
the build's script in the clone."""

import importlib.util
import os
import re
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import state  # noqa: E402
import step  # noqa: E402

SKILLS = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
BUILD_SCRIPTS = os.path.join(SKILLS, "kt-build", "scripts")


def build_step():
    """Return the build's step script of the clone as a module, loaded by
    its path under a name of its own. It imports `state`, which is the
    seed's module by that name, so the build's `state` stands under that
    name while the script loads, and the seed's stands there again
    afterwards."""
    modules = []
    for name in ("state", "step"):
        spec = importlib.util.spec_from_file_location(
            "build_" + name, os.path.join(BUILD_SCRIPTS, name + ".py"))
        modules.append(importlib.util.module_from_spec(spec))
    own = sys.modules["state"]
    sys.modules["state"] = modules[0]
    try:
        for module in modules:
            module.__spec__.loader.exec_module(module)
    finally:
        sys.modules["state"] = own
    return modules[1]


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
        # The plans are one with a `Unit:` line, one without, and one whose
        # line is empty.
        plans = [{"file": "a-plan.md", "Unit": "u"}, {"file": "solo-plan.md"},
                 {"file": "b-plan.md", "Unit": None}]
        build = build_step()
        self.assertEqual([step.unit_of_plan(p) for p in plans],
                         [build.unit_of_plan(p) for p in plans])

if __name__ == "__main__":
    unittest.main()
