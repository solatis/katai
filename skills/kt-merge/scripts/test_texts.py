"""Tests of the texts of `kt-merge` against the table of steps, and against
texts of other skills in the clone that the merge depends on."""

import os
import re
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import step  # noqa: E402
import state as merge_state  # noqa: E402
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
            # A step that the issue has no use for is never printed for it, and
            # `main` prints the step `handover` only in a run that handed a
            # unit.
            names = {step.next_step(n, state, facts) for n in step.STEPS}
            if not step.listed(facts, "handed"):
                names.discard("handover")
            for name in names:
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
    def test_each_skill_that_reaches_the_postmortem_allows_its_scripts(self):
        # Each row names a skill whose session can run the merge's script,
        # kt-merge included, and the path by which that session runs it. Each
        # stage builds the next stage's path from the path that its own script
        # ran by, so the postmortem's path keeps the same prefix.
        rows = {"kt-merge": "{{skill_dir}}/scripts/step.py",
                "kt-build": "{{skill_dir}}/../kt-merge/scripts/step.py",
                "kt-plan": "{{skill_dir}}/../kt-build/../kt-merge/scripts/step.py",
                "kt-start": "{{skill_dir}}/../kt-plan/../kt-build/../kt-merge/scripts/step.py",
                "kt-start-next": "{{skill_dir}}/../kt-start/../kt-plan/../kt-build/../kt-merge"
                                 "/scripts/step.py"}
        for skill, script in rows.items():
            with self.subTest(skill):
                with open(os.path.join(SKILLS, skill, "SKILL.md")) as f:
                    text = f.read()
                postmortem = step.postmortem_script(script)
                # The postmortem's task script lies beside its step script.
                task = os.path.join(os.path.dirname(postmortem), "postmortem_task.py")
                for path in (postmortem, task):
                    self.assertIn('Bash(python3 "%s" *)' % path, text)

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


if __name__ == "__main__":
    unittest.main()
