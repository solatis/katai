"""Tests of the texts of `kt-plan` against the stage's definition and against
the texts of the clone that they rest on."""

import contextlib
import importlib.util
import io
import os
import re
import shutil
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import attack_task  # noqa: E402
import repo_state  # noqa: E402
import step  # noqa: E402
from test_step import CONTEXTS  # noqa: E402

# The report text of the seed, which says which sections a seed report holds.
REPORT_TEXT = os.path.join(os.path.dirname(step.SKILL), "kt-start", "steps", "report.md")


def load_repo_state(skill):
    """Return the module `repo_state.py` of another stage's scripts folder,
    under a name of its own, because this folder holds a `repo_state` module
    too."""
    path = os.path.join(os.path.dirname(step.SKILL), skill, "scripts", "repo_state.py")
    spec = importlib.util.spec_from_file_location(skill.replace("-", "_") + "_repo_state", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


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
    # The stage's definition is checked against the files of `steps/` on disk,
    # where a missing file would otherwise show only when a session reaches
    # that step.
    def setUp(self):
        self.texts = step.read_texts(step.STEPS_FOLDER)

    def test_every_step_fills_in_every_context(self):
        for context, (repo_state, run_state) in CONTEXTS.items():
            run_state = {**run_state, "unit": "u"}
            # A step that a run has no use for is never printed in it.
            for name in {step.first_enabled(n, repo_state, run_state) for n in step.STEPS}:
                # The step `handover` prints only where the approval set the
                # unit's plans to approved, and the step reads only the
                # unit, the file, the path and the status of each plan in
                # `repo_state.plans`.
                shown = (repo_state._replace(plans=[{"unit": "u", "file": "a-plan.md",
                                                     "path": "/h/units/0001-u/a-plan.md",
                                                     "Status": "approved"}])
                         if name == "handover" else repo_state)
                with self.subTest(context=context, step=name):
                    self.assertTrue(step.render_step(name, shown, run_state, self.texts, "s.py"))

    def test_every_file_of_steps_is_a_template_of_some_step(self):
        used = {"frame"}
        for repo_state, run_state in CONTEXTS.values():
            for name, s in step.STEPS.items():
                if step.first_enabled(name, repo_state, run_state) == name:
                    used |= set(s.templates(repo_state, {**run_state, "unit": "u"}))
        self.assertEqual(set(self.texts) - used, set())

    def test_no_text_names_a_plugin_skill_or_a_path_variable(self):
        plugin = re.compile(r"`/?kt:|\$\{CLAUDE_|\{\{skill_dir\}\}")
        for name, text in self.texts.items():
            with self.subTest(name):
                self.assertIsNone(plugin.search(text))


class TextsOfTheCloneTest(unittest.TestCase):
    def test_each_skill_that_reaches_the_build_allows_its_script(self):
        # Each row holds a skill that runs the plan stage's script, kt-plan
        # included, and the path by which it runs it. kt-start-next runs the
        # seed's script through the folder of kt-start, and the seed runs the
        # plan stage's script through the folder of kt-plan. The plan stage
        # builds the build's path from that path.
        rows = {"kt-plan": "{{skill_dir}}/scripts/step.py",
                "kt-start": "{{skill_dir}}/../kt-plan/scripts/step.py",
                "kt-start-next": "{{skill_dir}}/../kt-start/../kt-plan/scripts/step.py"}
        for skill, script in rows.items():
            with self.subTest(skill):
                with open(os.path.join(os.path.dirname(step.SKILL), skill, "SKILL.md")) as f:
                    text = f.read()
                self.assertIn('Bash(python3 "%s" *)' % step.build_script(script), text)

    def test_each_copied_file_name_equals_the_name_its_writer_uses(self):
        # The seed is the home of these names, because it claims the unit's
        # folder and writes its report there. The stages share no code, so
        # the plan stage keeps copies, which must equal the seed's.
        kt_start = load_repo_state("kt-start")
        for name in ("SEED_FILE", "UNITS_FOLDER"):
            with self.subTest(name):
                self.assertEqual(getattr(repo_state, name), getattr(kt_start, name))
        self.assertEqual(repo_state.UNIT_FOLDER_NAME.pattern, kt_start.UNIT_FOLDER_NAME.pattern)

    def test_the_merged_status_equals_the_merges(self):
        # The merge writes `merged` into a plan, so it is the home of the
        # status, and this stage reads a plan that holds it as gone.
        self.assertEqual(repo_state.MERGED_STATUS, load_repo_state("kt-merge").MERGED_STATUS)

    def test_the_report_text_of_kt_start_holds_what_the_reader_looks_for(self):
        with open(REPORT_TEXT) as f:
            text = f.read()
        for heading in ("`# Where`", "`# Orientation`", "`# Proposed commits`"):
            with self.subTest(heading):
                self.assertIn(heading, text)
        self.assertIn("`steps: tracker <skill | none>,", text)

    def test_the_attack_task_of_a_plan_fills(self):
        root = tempfile.mkdtemp(prefix="attack-")
        self.addCleanup(shutil.rmtree, root)
        plan, out = os.path.join(root, "x-plan.md"), os.path.join(root, "task.md")
        with open(plan, "w") as f:
            f.write("Status: draft\n\n# 1. Outcome\n\nThe uploads retry.\n\n# 2. Rationale\n")
        write_models(root)
        printed = io.StringIO()
        with contextlib.redirect_stdout(printed):
            self.assertEqual(attack_task.main([plan, "--out", out], home=root), 0)
        with open(out) as f:
            task = f.read()
        self.assertIn(plan, task)
        self.assertIn("The uploads retry.", task)
        # The Outcome section of the task ends before the plan's next
        # heading, so no Rationale reaches the attacker.
        self.assertNotIn("Rationale\n", task.split("## The Outcome")[1].split("##")[0])
        self.assertNotIn("{{", task)
        self.assertIn("prompt: Read %s" % out, printed.getvalue())
        self.assertIn("model: judge -- pi p/strong", printed.getvalue())

    def test_a_task_lands_in_a_checks_folder_that_does_not_exist_yet(self):
        root = tempfile.mkdtemp(prefix="attack-")
        self.addCleanup(shutil.rmtree, root)
        plan = os.path.join(root, "0001-u", "a-plan.md")
        out = os.path.join(root, "0001-u", "checks", "a-plan-attack-task.md")
        os.makedirs(os.path.dirname(plan))
        with open(plan, "w") as f:
            f.write("# Outcome\n\nThe uploads retry.\n")
        write_models(root)
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(attack_task.main([plan, "--out", out], home=root), 0)
        self.assertTrue(os.path.isfile(out))

    def test_a_file_of_models_that_cannot_be_read_writes_no_task(self):
        root = tempfile.mkdtemp(prefix="attack-")
        self.addCleanup(shutil.rmtree, root)
        plan, out = os.path.join(root, "x-plan.md"), os.path.join(root, "task.md")
        with open(plan, "w") as f:
            f.write("# Outcome\n\nThe uploads retry.\n")
        write_models(root)
        # A list where the object of agents goes is refused, although it is
        # JSON.
        with open(os.path.join(root, ".local", "state", "katai", "models.json"), "w") as f:
            f.write("[]")
        err, printed = io.StringIO(), io.StringIO()
        with contextlib.redirect_stderr(err), contextlib.redirect_stdout(printed):
            self.assertEqual(attack_task.main([plan, "--out", out], home=root), 2)
        self.assertEqual(len(err.getvalue().splitlines()), 1)
        self.assertEqual(printed.getvalue(), "")
        self.assertFalse(os.path.exists(out))

    def test_the_attack_task_keeps_the_plan_it_attacks(self):
        root = tempfile.mkdtemp(prefix="attack-")
        self.addCleanup(shutil.rmtree, root)
        plan = os.path.join(root, "x-plan.md")
        out = os.path.join(root, "x-plan-attack-task.md")
        with open(plan, "w") as f:
            f.write("# Outcome\n\nThe uploads retry.\n")
        write_models(root)
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(attack_task.main([plan, "--out", out], home=root), 0)
        with open(os.path.join(root, "x-plan-attack-input.md")) as f:
            self.assertEqual(f.read(), "# Outcome\n\nThe uploads retry.\n")

    def test_an_attack_task_that_cannot_be_written_leaves_no_copy(self):
        root = tempfile.mkdtemp(prefix="attack-")
        self.addCleanup(shutil.rmtree, root)
        plan = os.path.join(root, "x-plan.md")
        with open(plan, "w") as f:
            f.write("# Outcome\n\nThe uploads retry.\n")
        write_models(root)
        # A folder at the task's path makes the move of the task fail, after
        # both files were written beside their places.
        os.mkdir(os.path.join(root, "x-plan-attack-task.md"))
        err = io.StringIO()
        with contextlib.redirect_stderr(err), contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(attack_task.main(
                [plan, "--out", os.path.join(root, "x-plan-attack-task.md")], home=root), 2)
        self.assertEqual(len(err.getvalue().splitlines()), 1)
        self.assertFalse(os.path.exists(os.path.join(root, "x-plan-attack-input.md")))

    def test_a_plan_that_is_no_utf8_is_one_line(self):
        root = tempfile.mkdtemp(prefix="attack-")
        self.addCleanup(shutil.rmtree, root)
        plan = os.path.join(root, "x-plan.md")
        with open(plan, "wb") as f:
            f.write(b"# Outcome\n\xe9\n")
        err = io.StringIO()
        # The home holds no file of models, which reads as no install, so
        # only the plan's bytes fail.
        with contextlib.redirect_stderr(err):
            self.assertEqual(attack_task.main([plan, "--out", os.path.join(root, "t.md")],
                                              home=root), 2)
        self.assertEqual(len(err.getvalue().splitlines()), 1)


if __name__ == "__main__":
    unittest.main()
