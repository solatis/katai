"""Tests of the texts of `kt-merge` against the table of steps and against the
texts of the clone that write into the plans folder."""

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
import step  # noqa: E402
import state as merge_state  # noqa: E402
from test_step import SITUATIONS, a_state, plan, pull  # noqa: E402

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
    def setUp(self):
        self.root = tempfile.mkdtemp(prefix="kt-merge-texts-")
        self.addCleanup(shutil.rmtree, self.root)

    def test_every_check_file_name_of_the_step_texts_is_taken(self):
        # The names that the texts of the plan and the build stages and the
        # checks of the standards give the files of an issue in the plans
        # folder, with `x` for the slug.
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
        self.assertEqual(set(step.issue_files("x", sorted(names))), names)

    def test_the_rule_words_are_the_seed_s_words(self):
        # kt-start's `asked-once.md` lists the values that the seed, the stage
        # that starts a unit, asks once, one bullet each. The bullet of the
        # merge rule names each word of a plan's `Merge when:` line in
        # backticks. It also names values of the seed that end in a colon,
        # such as `host rule:` and `ci:`, which are no words of the line.
        with open(os.path.join(SKILLS, "kt-start", "steps", "asked-once.md")) as f:
            bullets = f.read().split("\n- ")
        # A bullet that no longer opens with these words fails the test here,
        # so the test is changed with it.
        bullet = next(b for b in bullets if b.startswith("The merge rule,"))
        words = [w for w in re.findall(r"`([^`]+)`", bullet) if not w.endswith(":")]
        self.assertEqual(sorted(set(words)), sorted(merge_state.RULE_WORDS))

    def run_task(self, which):
        state = a_state([plan("a")], pulls=[pull(1, "a"), pull(9, "rules-x")])
        path = step.run_path(self.root, self.root)
        step.write_run(path, state, {})
        out = os.path.join(self.root, "task.md")
        write_models(self.root)
        printed = io.StringIO()
        with contextlib.redirect_stdout(printed):
            status = postmortem_task.main(["u", which, "--out", out], cwd=self.root,
                                          home=self.root)
        self.assertEqual(status, 0)
        self.assertIn("model: judge -- pi p/strong", printed.getvalue())
        with open(out) as f:
            return f.read()

    def test_a_file_of_models_that_cannot_be_read_writes_no_task(self):
        state = a_state([plan("a")], pulls=[pull(1, "a")])
        step.write_run(step.run_path(self.root, self.root), state, {})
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
