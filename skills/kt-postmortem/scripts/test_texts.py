"""Tests of the texts of `kt-postmortem` against the table of steps, against
the merge's step script and through the task script."""

import contextlib
import io
import os
import re
import shutil
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import postmortem_task  # noqa: E402
import state as postmortem_state  # noqa: E402
import step  # noqa: E402
from test_step import SITUATIONS, a_state  # noqa: E402

SKILLS = os.path.dirname(step.SKILL)


def write_models(home):
    """Write below home a manifest whose one file names pi, which counts pi as
    installed, and a user file that gives pi's judge the model `p/strong`."""
    folder = os.path.join(home, ".local", "state", "katai")
    os.makedirs(folder, exist_ok=True)
    with open(os.path.join(folder, "install.json"), "w") as f:
        f.write('{"files": {"/x": {"sha256": "0", "agents": ["pi"]}}}')
    with open(os.path.join(folder, "models.json"), "w") as f:
        f.write('{"pi": {"judge": "p/strong"}}')


class StepTextsTest(unittest.TestCase):
    # The table of steps is checked against the files of `steps/` on disk,
    # where a missing file would otherwise show only when a session reaches
    # that step.
    def setUp(self):
        self.texts = step.read_texts(step.STEPS_FOLDER)

    def test_every_step_fills_in_every_state(self):
        for situation, (state, facts) in SITUATIONS.items():
            for name in step.STEPS:
                # "s.py" stands for the path that the step script ran by. The
                # commands show it, and this test checks only that each
                # placeholder gets a value: `render_step` raises StepError
                # for a placeholder without one, which fails the test.
                with self.subTest(situation=situation, step=name):
                    self.assertTrue(step.render_step(name, state, facts, self.texts, "s.py"))

    def test_every_file_of_steps_is_a_part_of_some_step(self):
        # The frame prints above the first step and is no part of a step.
        used = {"frame"}
        for state, facts in SITUATIONS.values():
            for s in step.STEPS.values():
                used |= set(s.parts(state, facts))
        self.assertEqual(set(self.texts) - used, set())

    def test_no_text_names_a_plugin_skill_or_a_path_variable(self):
        # A `kt:` name is the name of a skill in one agent's plugin form, and
        # `${CLAUDE_` and `{{skill_dir}}` are filled in only in a SKILL.md. A
        # step text is printed as it is in every agent, where such a name
        # would reach the session unfilled.
        plugin = re.compile(r"`/?kt:|\$\{CLAUDE_|\{\{skill_dir\}\}")
        for name, text in self.texts.items():
            with self.subTest(name):
                self.assertIsNone(plugin.search(text))


class TextsOfTheCloneTest(unittest.TestCase):
    def setUp(self):
        self.root = tempfile.mkdtemp(prefix="kt-postmortem-texts-")
        self.addCleanup(shutil.rmtree, self.root)

    def test_the_form_of_the_handed_file_is_the_merges(self):
        # The merge's step script writes the handed file, and this stage
        # finds a unit by its name and its `Unit:` line.
        with open(os.path.join(SKILLS, "kt-merge", "scripts", "step.py")) as f:
            merge = f.read()
        for name in ("HANDED_SUFFIX", "UNIT_LINE"):
            with self.subTest(name):
                found = re.search(r'^%s = "([^"]+)"$' % name, merge, re.M)
                self.assertEqual(found.group(1), getattr(postmortem_state, name))

    def run_task(self, which):
        """Return the text of the task that `postmortem_task.main` writes for
        the pass that which names, `candidates` or `draft`. It reads the State
        from the run file of the postmortem stage and the model of the judge
        role from the file of models, so the test writes both. Each call
        checks the `model:` line, because that line is part of what each pass
        prints."""
        state = a_state(["u"], rule_pulls=["#9 (rules-x)"])
        # The folder of the test stands for both the checkout and the home.
        path = step.run_path(self.root, self.root)
        step.write_run(path, state, {"unit": "u"})
        out = os.path.join(self.root, "task.md")
        write_models(self.root)
        printed = io.StringIO()
        with contextlib.redirect_stdout(printed):
            status = postmortem_task.main(["u", which, "--out", out], cwd=self.root,
                                          home=self.root)
        self.assertEqual(status, 0)
        # The line names the role, then each installed agent with the model
        # of that role, here pi and the model that write_models gives it.
        self.assertIn("model: judge -- pi p/strong", printed.getvalue())
        with open(out) as f:
            return f.read()

    def test_a_file_of_models_that_cannot_be_read_writes_no_task(self):
        step.write_run(step.run_path(self.root, self.root), a_state(["u"]), {"unit": "u"})
        write_models(self.root)
        # A list where the object of agents goes is refused, although it is
        # JSON.
        with open(os.path.join(self.root, ".local", "state", "katai", "models.json"), "w") as f:
            f.write("[]")
        out = os.path.join(self.root, "task.md")
        err, printed = io.StringIO(), io.StringIO()
        with contextlib.redirect_stderr(err), contextlib.redirect_stdout(printed):
            status = postmortem_task.main(["u", "draft", "--out", out], cwd=self.root,
                                          home=self.root)
        self.assertEqual(status, 2)
        self.assertEqual(len(err.getvalue().splitlines()), 1)
        self.assertEqual(printed.getvalue(), "")
        self.assertFalse(os.path.exists(out))

    def test_both_passes_of_the_postmortem_task_fill(self):
        for which in postmortem_task.PASSES:
            with self.subTest(which):
                task = self.run_task(which)
                self.assertNotIn("{{", task)
                self.assertIn("#9 (rules-x)", task)

    def test_a_pass_holds_only_its_part(self):
        candidates, draft = self.run_task("candidates"), self.run_task("draft")
        self.assertIn("### The `candidates` pass", candidates)
        self.assertNotIn("### The `draft` pass", candidates)
        self.assertIn("### The `draft` pass", draft)
        self.assertNotIn("### The `candidates` pass", draft)


if __name__ == "__main__":
    unittest.main()
