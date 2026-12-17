"""Tests of the texts of `kt-build` against the stage's definition, of the
`allowed-tools` lines of the skills whose sessions run the build's script,
and of the build's copies of the names of a unit's files against the stages
that write them."""

import importlib.util
import os
import re
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import repo_state as reader  # noqa: E402
import step  # noqa: E402
from test_step import CONTEXTS  # noqa: E402

SKILLS = os.path.dirname(step.SKILL)


class StepTextsTest(unittest.TestCase):
    # The stage's definition is checked against the files of `steps/` on disk,
    # where a missing file would otherwise show only when a session reaches
    # that step.
    def setUp(self):
        self.texts = step.read_texts(step.STEPS_FOLDER)

    def test_every_step_fills_in_every_context(self):
        for context, (repo_state, run_state) in CONTEXTS.items():
            run_state = {**run_state, "selection": "all"}
            # A step that the work item has no use for is never printed for it,
            # and `checked_ready` refuses the step `handover` in a run without
            # a unit.
            names = {step.first_enabled(n, repo_state, run_state) for n in step.STEPS}
            if step.unit_of_run(repo_state, run_state) is None:
                names.discard("handover")
            for name in names:
                with self.subTest(context=context, step=name):
                    self.assertTrue(
                        step.render_step(name, repo_state, run_state, self.texts, "s.py"))

    def test_every_file_of_steps_is_a_template_of_some_step(self):
        # The frame prints above the first step and is no template of a step.
        used = {"frame"}
        for repo_state, run_state in CONTEXTS.values():
            run_state = {**run_state, "selection": "all"}
            for name, s in step.STEPS.items():
                if step.first_enabled(name, repo_state, run_state) == name:
                    used |= set(s.templates(repo_state, run_state))
        self.assertEqual(set(self.texts) - used, set())

    def test_no_text_names_a_plugin_skill_or_a_path_variable(self):
        plugin = re.compile(r"`/?kt:|\$\{CLAUDE_|\{\{skill_dir\}\}")
        for name, text in self.texts.items():
            with self.subTest(name):
                self.assertIsNone(plugin.search(text))



def repo_state_of(stage):
    """Return the `repo_state.py` of a stage of the clone as a module. It is
    loaded by its path under a name of its own, because the build's own
    `repo_state` module already holds the name `repo_state`."""
    path = os.path.join(SKILLS, stage, "scripts", "repo_state.py")
    spec = importlib.util.spec_from_file_location(stage.replace("-", "_") + "_repo_state", path)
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

    def test_each_copied_file_name_equals_the_name_its_writer_uses(self):
        # Each row holds the build's copy of a name and the stage that holds
        # its home: the postmortem writes the record, the plan stage writes
        # the plans and the checks folder, and the seed numbers the units.
        rows = {"RECORD_FILE": (step.RECORD_FILE, "kt-postmortem"),
                "PLAN_SUFFIX": (step.PLAN_SUFFIX, "kt-plan"),
                "CHECKS_FOLDER": (step.CHECKS_FOLDER, "kt-plan"),
                "UNITS_FOLDER": (step.UNITS_FOLDER, "kt-start"),
                "UNIT_FOLDER_NAME": (reader.UNIT_FOLDER_NAME.pattern, "kt-start")}
        for name, (copy, home) in rows.items():
            with self.subTest(name):
                value = getattr(repo_state_of(home), name)
                self.assertEqual(copy, getattr(value, "pattern", value))

    def test_each_copied_status_equals_the_status_its_writer_uses(self):
        # Each row holds the build's copy of a status and the stage whose
        # step writes it: the postmortem writes `recorded`, and the merge
        # writes `merged`.
        rows = {"RECORDED_STATUS": (step.RECORDED_STATUS, "kt-postmortem"),
                "MERGED_STATUS": (reader.MERGED_STATUS, "kt-merge")}
        for name, (copy, home) in rows.items():
            with self.subTest(name):
                self.assertEqual(copy, getattr(repo_state_of(home), name))


if __name__ == "__main__":
    unittest.main()
