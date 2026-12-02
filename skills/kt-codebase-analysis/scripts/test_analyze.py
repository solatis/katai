"""Tests of analyze.py that run the commands its steps print, as the lead and
its exploration agents run them, from a directory outside the skill."""

import contextlib
import io
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest

SCRIPTS_DIR = os.path.dirname(os.path.abspath(__file__))
SKILL_DIR = os.path.dirname(SCRIPTS_DIR)
SCRIPT = os.path.join(SCRIPTS_DIR, "analyze.py")

# The installer lies at the root of the clone, two folders above the skill's
# folder. The installer does not copy `test_*.py` (LEFT_OUT_PATTERNS of
# install.py), so this test and its import run only in the clone.
sys.path.insert(0, os.path.dirname(os.path.dirname(SKILL_DIR)))
import install  # noqa: E402

# The script's own folder goes first too, so that the import finds
# `analyze.py` also where the test runs from another folder.
sys.path.insert(0, SCRIPTS_DIR)
import analyze  # noqa: E402

# The deepen step prints this slot in its next command, and the lead fills it
# with the confidence it assessed.
CONFIDENCE_SLOT = "{exploring|low|medium|high|certain}"

# The longest walk has seven steps, so a walk that reaches this many loops.
MAX_STEPS = 12


def skill_text():
    with open(os.path.join(SKILL_DIR, "SKILL.md")) as f:
        return f.read()


def in_skill_dir(text):
    """Return text with the skill's folder in place of {{skill_dir}}, as the
    installer fills it in when it installs SKILL.md."""
    return install.fill(text, {"skill_dir": SKILL_DIR})


def load_command():
    """Return the command that SKILL.md names in its fenced block, which
    prints the first step."""
    m = re.search(r"^```\n(.*)\n```$", skill_text(), re.M)
    return in_skill_dir(m.group(1))


def approved_prefix():
    """Return the command that the allowed-tools line of SKILL.md approves,
    without the wildcard for its arguments."""
    m = re.search(r"^allowed-tools: Bash\((.*) \*\)$", skill_text(), re.M)
    return in_skill_dir(m.group(1))


def run(cmd, cwd):
    """Run a command line through the shell in cwd, with cwd as the home
    folder, and return what it prints."""
    # The survey reads the models of the roles below the home folder, and a
    # scratch home keeps the run off the files of this machine.
    done = subprocess.run(cmd, shell=True, cwd=cwd, capture_output=True, text=True,
                          env={**os.environ, "HOME": cwd})
    if done.returncode != 0:
        raise AssertionError(f"{cmd} exited {done.returncode}: {done.stderr}")
    return done.stdout


def next_command(output):
    """Return the command that a step names as its next step, or None after
    the last step."""
    m = re.search(r"^NEXT STEP:\n +Command: (.*)$", output, re.M)
    return m.group(1) if m else None


def agent_commands(output):
    """Return the commands that the survey step gives its agents to run."""
    return re.findall(r"^Command: (.*)$", output, re.M)


def walk(cmd, cwd, confidence):
    """Run a workflow from cmd to its last step, with confidence in place of
    the slot of each deepen round. Return each command run, with what it
    printed."""
    steps = []
    while cmd and len(steps) < MAX_STEPS:
        cmd = cmd.replace(CONFIDENCE_SLOT, confidence)
        out = run(cmd, cwd)
        steps.append((cmd, out))
        cmd = next_command(out)
    return steps


def titles(steps):
    return [out.splitlines()[0] for _, out in steps]


class StepScriptTest(unittest.TestCase):
    def setUp(self):
        self.cwd = tempfile.mkdtemp(prefix="codebase-analysis-")
        self.addCleanup(shutil.rmtree, self.cwd)

    def test_lead_walks_to_synthesize_for_each_confidence(self):
        cases = {
            "certain after the first round": (
                "certain",
                ["Scope", "Survey", "Deepen (Iteration 1 of 3)",
                 "Deepen Complete", "Synthesize"],
            ),
            # The title counts the rounds that ask for reading, so the last
            # of them reads "3 of 3".
            "never certain": (
                "low",
                ["Scope", "Survey", "Deepen (Iteration 1 of 3)",
                 "Deepen (Iteration 2 of 3)", "Deepen (Iteration 3 of 3)",
                 "Deepen Complete", "Synthesize"],
            ),
        }
        for name, (confidence, expected) in cases.items():
            with self.subTest(name):
                steps = walk(load_command(), self.cwd, confidence)
                self.assertEqual(
                    titles(steps), ["CODEBASE ANALYSIS - " + t for t in expected]
                )

    def test_survey_gives_every_agent_one_command_that_walks_the_explore_steps(self):
        survey = run(next_command(run(load_command(), self.cwd)), self.cwd)
        commands = set(agent_commands(survey))
        self.assertEqual(len(commands), 1)
        steps = walk(commands.pop(), self.cwd, "exploring")
        self.assertEqual(
            titles(steps),
            ["CODEBASE EXPLORE - " + t for t in ("Orient", "Map", "Extract", "Report")],
        )

    def test_every_printed_command_is_approved_by_allowed_tools(self):
        lead = walk(load_command(), self.cwd, "low")
        explore = walk(agent_commands(lead[1][1])[0], self.cwd, "exploring")
        prefix = approved_prefix() + " "
        for cmd, _ in lead + explore:
            self.assertTrue(cmd.startswith(prefix), cmd)

    def test_the_survey_names_the_model_of_the_explore_role(self):
        folder = os.path.join(self.cwd, ".local", "state", "katai")
        os.makedirs(folder)
        # The manifest lists pi as the agent of one file, which makes pi an
        # installed agent without defaults. Nothing reads the file's path or
        # hash.
        with open(os.path.join(folder, "install.json"), "w") as f:
            f.write('{"files": {"/x": {"sha256": "0", "agents": ["pi"]}}}')
        with open(os.path.join(folder, "models.json"), "w") as f:
            f.write('{"pi": {"explore": "p/small"}}')
        printed = io.StringIO()
        with contextlib.redirect_stdout(printed):
            self.assertEqual(analyze.main(["--step", "2"], home=self.cwd), 0)
        self.assertIn("model: explore -- pi p/small", printed.getvalue())

    def test_only_the_survey_fails_on_a_file_of_models_that_cannot_be_read(self):
        folder = os.path.join(self.cwd, ".local", "state", "katai")
        os.makedirs(folder)
        # A list where the object of agents goes is refused, although it is
        # JSON.
        with open(os.path.join(folder, "models.json"), "w") as f:
            f.write("[]")
        for step, status in {"1": 0, "2": 2, "3": 0, "4": 0}.items():
            with self.subTest(step=step):
                with contextlib.redirect_stdout(io.StringIO()), \
                        contextlib.redirect_stderr(io.StringIO()):
                    self.assertEqual(analyze.main(["--step", step], home=self.cwd), status)

    def test_first_step_runs_without_site_packages(self):
        isolated = load_command().replace("python3 ", "python3 -I -S ", 1)
        self.assertIsNotNone(next_command(run(isolated, self.cwd)))

    def test_values_out_of_range_fail_and_print_no_step(self):
        cases = {
            "step below 1": "--step 0",
            "step above 4": "--step 5",
            "iteration below 1": "--step 3 --iteration 0",
            "unknown confidence": "--step 3 --confidence sure",
            "unknown workflow": "survey --step 1",
        }
        for name, args in cases.items():
            with self.subTest(name):
                done = subprocess.run(
                    f'python3 "{SCRIPT}" {args}',
                    shell=True, cwd=self.cwd, capture_output=True, text=True,
                )
                self.assertNotEqual(done.returncode, 0)
                self.assertEqual(done.stdout, "")


if __name__ == "__main__":
    unittest.main()
