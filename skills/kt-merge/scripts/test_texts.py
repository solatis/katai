"""Tests of the texts of `kt-merge` against the table of steps, and against
texts of other skills in the clone that the merge depends on."""

import os
import re
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import step  # noqa: E402
from test_step import SITUATIONS  # noqa: E402

SKILLS = os.path.dirname(step.SKILL)


class StepTextsTest(unittest.TestCase):
    # The table of steps is checked against the files of `steps/` on disk,
    # where a missing file would otherwise show only when a session reaches
    # that step.
    def setUp(self):
        self.texts = step.read_texts(step.STEPS_FOLDER)

    def test_every_step_fills_in_every_state(self):
        for situation, (state, facts) in SITUATIONS.items():
            facts = {**facts, "unit": "u"}
            # A step that the issue has no use for is never printed for it.
            for name in {step.next_step(n, state, facts) for n in step.STEPS}:
                with self.subTest(situation=situation, step=name):
                    self.assertTrue(step.render_step(name, state, facts, self.texts, "s.py"))

    def test_every_file_of_steps_is_a_part_of_some_step(self):
        # The frame prints above the first step and is no part of a step.
        used = {"frame"}
        for state, facts in SITUATIONS.values():
            for name, s in step.STEPS.items():
                if step.next_step(name, state, facts) == name:
                    used |= set(s.parts(state, facts))
        self.assertEqual(set(self.texts) - used, set())

    def test_no_text_names_a_plugin_skill_or_a_path_variable(self):
        plugin = re.compile(r"`/?kt:|\$\{CLAUDE_|\{\{skill_dir\}\}")
        for name, text in self.texts.items():
            with self.subTest(name):
                self.assertIsNone(plugin.search(text))


class TextsOfTheCloneTest(unittest.TestCase):
    def test_every_check_file_name_of_the_step_texts_is_taken(self):
        # The names that the texts of the plan and the build stages and the
        # checks of the standards give the files of an issue in its unit's
        # folder and its checks folder, with `x` for the slug.
        texts = [os.path.join(SKILLS, "kt-plan", "steps", "check.md"),
                 os.path.join(SKILLS, "kt-build", "steps", "checks.md"),
                 os.path.join(SKILLS, "kt-standards", "checks.md")]
        names = set()
        for path in texts:
            with open(path) as f:
                text = f.read()
            for m in re.finditer(r"(?:<slug>|\{\{issue\}\})-([a-z0-9-]+)\.md", text):
                names.add("x-%s.md" % m.group(1))
        self.assertTrue(names)
        self.assertEqual(set(step.issue_files("x", ["x"], sorted(names))), names)

    def test_each_copied_file_name_equals_the_name_its_writer_uses(self):
        # The plan stage writes the plans and the checks folder, and the seed
        # names and creates the unit folders. Each pin reads the constant of
        # the writer's `state.py` from its text, because the merge imports
        # no other stage.
        homes = {"PLAN_SUFFIX": "kt-plan", "CHECKS_FOLDER": "kt-plan",
                 "UNITS_FOLDER": "kt-start", "UNIT_FOLDER_NAME": "kt-start"}
        for name, home in homes.items():
            with self.subTest(name):
                with open(os.path.join(SKILLS, home, "scripts", "state.py")) as f:
                    found = re.search(r"^%s = (.+)$" % name, f.read(), re.M)
                self.assertIsNotNone(found, "%s has no %s" % (home, name))
                with open(os.path.join(step.SCRIPTS, "state.py")) as f:
                    own = re.search(r"^%s = (.+)$" % name, f.read(), re.M)
                self.assertEqual(own.group(1), found.group(1))


if __name__ == "__main__":
    unittest.main()
