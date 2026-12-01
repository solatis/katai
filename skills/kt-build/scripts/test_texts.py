"""Tests of the texts of `kt-build` against the table of steps."""

import os
import re
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import step  # noqa: E402
from test_step import SITUATIONS  # noqa: E402


class StepTextsTest(unittest.TestCase):
    # The table of steps is checked against the files of `steps/` on disk,
    # where a missing file would otherwise show only when a session reaches
    # that step.
    def setUp(self):
        self.texts = step.read_texts(step.STEPS_FOLDER)

    def test_every_step_fills_in_every_state(self):
        for situation, (state, facts) in SITUATIONS.items():
            facts = {**facts, "issues": "all"}
            # A step that the issue has no use for is never printed for it.
            for name in {step.next_step(n, state, facts) for n in step.STEPS}:
                with self.subTest(situation=situation, step=name):
                    self.assertTrue(step.render_step(name, state, facts, self.texts, "s.py"))

    def test_every_file_of_steps_is_a_part_of_some_step(self):
        # The frame prints above the first step and is no part of a step.
        used = {"frame"}
        for state, facts in SITUATIONS.values():
            facts = {**facts, "issues": "all"}
            for name, s in step.STEPS.items():
                if step.next_step(name, state, facts) == name:
                    used |= set(s.parts(state, facts))
        self.assertEqual(set(self.texts) - used, set())

    def test_no_text_names_a_plugin_skill_or_a_path_variable(self):
        plugin = re.compile(r"`/?kt:|\$\{CLAUDE_|\{\{skill_dir\}\}")
        for name, text in self.texts.items():
            with self.subTest(name):
                self.assertIsNone(plugin.search(text))


if __name__ == "__main__":
    unittest.main()
