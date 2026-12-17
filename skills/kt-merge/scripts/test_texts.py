"""Tests of the texts of `kt-merge` against the stage's definition, and against
texts of other skills in the clone that the merge depends on."""

import os
import re
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import step  # noqa: E402
from test_step import CONTEXTS  # noqa: E402

SKILLS = os.path.dirname(step.SKILL)


class StepTextsTest(unittest.TestCase):
    # The stage's definition is checked against the files of `steps/` on
    # disk, where a missing file would otherwise show only when a session
    # reaches that step.
    def setUp(self):
        self.texts = step.read_texts(step.STEPS_FOLDER)

    def test_every_step_fills_in_every_context(self):
        for context, (repo_state, run_state) in CONTEXTS.items():
            run_state = {**run_state, "unit": "u"}
            # A step that the work item has no use for is never printed for it.
            for name in {step.first_enabled(n, repo_state, run_state) for n in step.STEPS}:
                with self.subTest(context=context, step=name):
                    self.assertTrue(
                        step.render_step(name, repo_state, run_state, self.texts, "s.py"))

    def test_every_file_of_steps_is_a_template_of_some_step(self):
        # The frame prints above the first step and is no template of a step.
        used = {"frame"}
        for repo_state, run_state in CONTEXTS.values():
            for name, s in step.STEPS.items():
                if step.first_enabled(name, repo_state, run_state) == name:
                    used |= set(s.templates(repo_state, run_state))
        self.assertEqual(set(self.texts) - used, set())

    def test_no_text_names_a_plugin_skill_or_a_path_variable(self):
        plugin = re.compile(r"`/?kt:|\$\{CLAUDE_|\{\{skill_dir\}\}")
        for name, text in self.texts.items():
            with self.subTest(name):
                self.assertIsNone(plugin.search(text))


class TextsOfTheCloneTest(unittest.TestCase):
    def test_each_copied_file_name_equals_the_name_its_writer_uses(self):
        # The plan stage writes the plans and the checks folder, and the seed
        # names and creates the unit folders. Each pin reads the constant of
        # the writer's `repo_state.py` from its text, because the merge imports
        # no other stage.
        homes = {"PLAN_SUFFIX": "kt-plan", "CHECKS_FOLDER": "kt-plan",
                 "UNITS_FOLDER": "kt-start", "UNIT_FOLDER_NAME": "kt-start"}
        for name, home in homes.items():
            with self.subTest(name):
                with open(os.path.join(SKILLS, home, "scripts", "repo_state.py")) as f:
                    found = re.search(r"^%s = (.+)$" % name, f.read(), re.M)
                self.assertIsNotNone(found, "%s has no %s" % (home, name))
                with open(os.path.join(step.SCRIPTS, "repo_state.py")) as f:
                    own = re.search(r"^%s = (.+)$" % name, f.read(), re.M)
                self.assertEqual(own.group(1), found.group(1))


if __name__ == "__main__":
    unittest.main()
