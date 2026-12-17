"""Tests of the texts of `kt-postmortem` against the stage's definition,
against the scripts of the stages that write a unit's files and through the
task script."""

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
import repo_state as postmortem_repo_state  # noqa: E402
import step  # noqa: E402
from test_step import CONTEXTS, a_repo_state  # noqa: E402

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


def constant_in(skill, name):
    """Return the value of the constant name as the scripts of skill define
    it at the start of a line: the string of `NAME = "..."`, or the pattern of
    `NAME = re.compile(r"...")`, or None where no script defines it."""
    folder = os.path.join(SKILLS, skill, "scripts")
    form = re.compile(r'^%s = (?:re\.compile\(r)?"([^"]+)"\)?$' % name, re.M)
    for script in sorted(os.listdir(folder)):
        if script.endswith(".py") and not script.startswith("test_"):
            with open(os.path.join(folder, script)) as f:
                found = form.search(f.read())
            if found:
                return found.group(1)
    return None


class StepTextsTest(unittest.TestCase):
    # The stage's definition is checked against the files of `steps/` on disk,
    # where a missing file would otherwise show only when a session reaches
    # that step.
    def setUp(self):
        self.texts = step.read_texts(step.STEPS_FOLDER)

    def test_every_step_fills_in_every_context(self):
        for context, (repo_state, run_state) in CONTEXTS.items():
            for name in step.STEPS:
                # "s.py" stands for the path that the step script ran by. The
                # commands show it, and this test checks only that each
                # placeholder gets a value: `render_step` raises StepError
                # for a placeholder without one, which fails the test.
                with self.subTest(context=context, step=name):
                    self.assertTrue(step.render_step(name, repo_state, run_state, self.texts,
                                                     "s.py"))

    def test_every_file_of_steps_is_a_template_of_some_step(self):
        # The frame prints above the first step and is no template of a step.
        used = {"frame"}
        for repo_state, run_state in CONTEXTS.values():
            for s in step.STEPS.values():
                used |= set(s.templates(repo_state, run_state))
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


    def test_the_handover_in_this_session_lifts_the_rule_of_the_frame(self):
        # The frame forbids the writes that the merge makes. A session that
        # goes on into the merge without a handover still holds the frame,
        # so the template quotes the frame's rule to lift it.
        rule = re.search(r"It (changes no tracked file,[^.]*)\.", self.texts["frame"])
        quoted = " ".join(self.texts["handover-here"].split())
        self.assertIn('"%s"' % " ".join(rule.group(1).split()), quoted)


class TextsOfTheCloneTest(unittest.TestCase):
    def setUp(self):
        self.root = tempfile.mkdtemp(prefix="kt-postmortem-texts-")
        self.addCleanup(shutil.rmtree, self.root)

    def test_the_skill_allows_its_own_scripts(self):
        # The owner types `kt-postmortem`, whose session runs the step script
        # and the task script by the skill's own folder.
        with open(os.path.join(step.SKILL, "SKILL.md")) as f:
            text = f.read()
        for script in ("step.py", "postmortem_task.py"):
            with self.subTest(script):
                self.assertIn('Bash(python3 "{{skill_dir}}/scripts/%s" *)' % script, text)

    def test_each_skill_that_reaches_the_merge_allows_its_script(self):
        # Each row holds a skill whose session runs the postmortem's script,
        # kt-postmortem included, and the path by which it runs it. The
        # postmortem builds the merge's path from that path.
        rows = {"kt-postmortem": "{{skill_dir}}/scripts/step.py",
                "kt-build": "{{skill_dir}}/../kt-postmortem/scripts/step.py",
                "kt-plan": "{{skill_dir}}/../kt-build/../kt-postmortem/scripts/step.py",
                "kt-start": "{{skill_dir}}/../kt-plan/../kt-build/../kt-postmortem/scripts/step.py",
                "kt-start-next": "{{skill_dir}}/../kt-start/../kt-plan/../kt-build/"
                                 "../kt-postmortem/scripts/step.py"}
        for skill, script in rows.items():
            with self.subTest(skill):
                with open(os.path.join(SKILLS, skill, "SKILL.md")) as f:
                    text = f.read()
                self.assertIn('Bash(python3 "%s" *)' % step.merge_script(script), text)

    def test_each_copied_file_name_equals_the_name_its_writer_uses(self):
        # Each row names a constant of this stage and the stage that is its
        # home: the plan stage writes the plans and the checks folder, and the
        # seed numbers the unit folders.
        rows = {"PLAN_SUFFIX": "kt-plan", "CHECKS_FOLDER": "kt-plan",
                "UNITS_FOLDER": "kt-start", "UNIT_FOLDER_NAME": "kt-start"}
        for name, home in rows.items():
            with self.subTest(name):
                own = getattr(postmortem_repo_state, name)
                self.assertEqual(constant_in(home, name), getattr(own, "pattern", own))

    def test_each_copied_status_equals_the_status_its_writer_uses(self):
        # Each row names a status of this stage and the stage whose step
        # writes it: the build marks a unit as waiting, and the merge marks
        # a plan as merged.
        rows = {"WAITING_STATUS": "kt-build", "MERGED_STATUS": "kt-merge"}
        for name, home in rows.items():
            with self.subTest(name):
                self.assertEqual(constant_in(home, name), getattr(postmortem_repo_state, name))

    def run_task(self, which):
        """Return the text of the task that `postmortem_task.main` writes for
        the pass that which names, `candidates` or `draft`. It reads the
        RepoState from the run file of the postmortem stage and the model of
        the judge role from the file of models, so the test writes both. Each
        call checks the `model:` line, because that line is part of what each
        pass prints."""
        repo_state = a_repo_state(["u"], rule_pulls=["#9 (rules-x)"])
        # The folder of the test stands for both the checkout and the home.
        path = step.run_path(self.root, "u", self.root)
        step.write_run(path, repo_state, {"unit": "u"})
        # The script writes the task wherever `--out` names, so the path
        # need not be the RepoState's unit folder. It lies in a checks folder
        # that does not exist yet, which the script creates.
        out = os.path.join(self.root, "0001-u", "checks", "postmortem-task.md")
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
        step.write_run(step.run_path(self.root, "u", self.root), a_repo_state(["u"]),
                       {"unit": "u"})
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

    def test_a_task_lands_in_a_checks_folder_that_does_not_exist_yet(self):
        # run_task fails where the script writes no task, so a text that it
        # returns is the task in the folder that the script created.
        self.assertIn("### The `draft` pass", self.run_task("draft"))

    def test_both_passes_of_the_postmortem_task_fill(self):
        for which in postmortem_task.PASSES:
            with self.subTest(which):
                task = self.run_task(which)
                self.assertNotIn("{{", task)
                self.assertIn("#9 (rules-x)", task)

    def test_a_pass_holds_only_its_template(self):
        candidates, draft = self.run_task("candidates"), self.run_task("draft")
        self.assertIn("### The `candidates` pass", candidates)
        self.assertNotIn("### The `draft` pass", candidates)
        self.assertIn("### The `draft` pass", draft)
        self.assertNotIn("### The `candidates` pass", draft)


if __name__ == "__main__":
    unittest.main()
