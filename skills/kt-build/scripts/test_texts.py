"""Tests of the texts of `kt-build` against the table of steps, of the
`allowed-tools` lines of the skills whose sessions run the build's script,
and of the build's form of a record against the postmortem's state.py."""

import importlib.util
import os
import re
import shutil
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import step  # noqa: E402
from test_step import SITUATIONS, a_state, plan  # noqa: E402

SKILLS = os.path.dirname(step.SKILL)


class StepTextsTest(unittest.TestCase):
    # The table of steps is checked against the files of `steps/` on disk,
    # where a missing file would otherwise show only when a session reaches
    # that step.
    def setUp(self):
        self.texts = step.read_texts(step.STEPS_FOLDER)

    def test_every_step_fills_in_every_state(self):
        for situation, (state, facts) in SITUATIONS.items():
            facts = {**facts, "issues": "all"}
            # A step that the issue has no use for is never printed for it,
            # and `checked_ready` refuses the step `handover` in a run without
            # a unit.
            names = {step.next_step(n, state, facts) for n in step.STEPS}
            if step.unit_of_run(state, facts) is None:
                names.discard("handover")
            for name in names:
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



def postmortem_state():
    """Return the postmortem stage's `state.py` of the clone as a module.
    It is loaded by its path under a name of its own, because the build's
    own `state` module already holds the name `state`."""
    path = os.path.join(SKILLS, "kt-postmortem", "scripts", "state.py")
    spec = importlib.util.spec_from_file_location("postmortem_state", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class TextsOfTheCloneTest(unittest.TestCase):
    def test_each_skill_that_reaches_the_postmortem_allows_its_scripts(self):
        # Each row holds a skill whose session runs the build's script,
        # kt-build included, and the path by which it runs it. The build
        # builds the postmortem's path from that path.
        rows = {"kt-build": "{{skill_dir}}/scripts/step.py",
                "kt-plan": "{{skill_dir}}/../kt-build/scripts/step.py",
                "kt-start": "{{skill_dir}}/../kt-plan/../kt-build/scripts/step.py",
                "kt-start-next": "{{skill_dir}}/../kt-start/../kt-plan/../kt-build/scripts/step.py"}
        for skill, script in rows.items():
            with self.subTest(skill):
                with open(os.path.join(SKILLS, skill, "SKILL.md")) as f:
                    text = f.read()
                postmortem = step.postmortem_script(script)
                # The postmortem's task script lies beside its step script.
                task = os.path.join(os.path.dirname(postmortem), "postmortem_task.py")
                for path in (postmortem, task):
                    self.assertIn('Bash(python3 "%s" *)' % path, text)

    def test_the_record_form_is_the_postmortems(self):
        # The build reads the first line of the unit's record and asks
        # whether it names the unit, and the postmortem's `names_unit` asks
        # the same of a whole file. The unit is `x-handed`, whose record has
        # the name of the handed file of a unit `x`. Each row is the text of
        # that file.
        names_unit = postmortem_state().names_unit
        unit = "x-handed"
        rows = {"a record of the unit": "Unit: x-handed\nDate: 2026-12-03\n",
                "a record of another unit": "Unit: w\n",
                "the handed file of x": "Unit: x\nDate: 2026-12-03\nBranch: a\n",
                "an empty file": ""}
        root = tempfile.mkdtemp(prefix="kt-build-texts-")
        self.addCleanup(shutil.rmtree, root)
        state = a_state(plans=[plan("a", status="reviewed", unit=unit)])
        state = state._replace(by_label={**state.by_label, "lessons": [root]})
        for name, text in rows.items():
            with self.subTest(name):
                with open(os.path.join(root, unit + ".md"), "w") as f:
                    f.write(text)
                head = step.record_head(state, unit)
                marked = step.unit_to_mark(state, {"unit": unit}, head)
                self.assertEqual(marked is None, names_unit(text, unit))

if __name__ == "__main__":
    unittest.main()
