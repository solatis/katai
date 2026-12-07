"""Tests of reader_task.py, run by `python3 -m unittest` in this folder."""

import contextlib
import io
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

import reader_task
import role_models

SCRIPTS = os.path.dirname(os.path.abspath(__file__))
# The installer lies at the root of the clone, three folders above this one.
# This test stays in the clone, because the installer does not copy
# `test_*.py`, so the import runs only there.
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.dirname(SCRIPTS))))
import install  # noqa: E402


class DiffOutlineTest(unittest.TestCase):
    def test_each_kind_of_line_is_kept_or_dropped(self):
        header = "diff --git a/f.py b/f.py\nindex 1..2 100644\n"
        # Each row holds the lines after the header, the lines the auditor
        # sees, and the lines the attacker sees.
        cases = {
            "a file line": ("+++ b/f.py", ["+++ b/f.py"], ["+++ b/f.py"]),
            "the old name of a file": ("--- a/f.py", [], ["--- a/f.py"]),
            "a span line": ("@@ -1 +1 @@", ["@@ -1 +1 @@"], ["@@ -1 +1 @@"]),
            "a removed line": ("@@ -1 +0,0 @@\n-x", ["@@ -1 +0,0 @@"], ["@@ -1 +0,0 @@", "-x"]),
            "a removed line that opens with two dashes": (
                "@@ -1 +0,0 @@\n--x", ["@@ -1 +0,0 @@"], ["@@ -1 +0,0 @@", "--x"]),
            "an added line": ("@@ -0,0 +1 @@\n+x", ["@@ -0,0 +1 @@"], ["@@ -0,0 +1 @@"]),
            # An added line `++ x` prints as `+++ x` after the first hunk of
            # its file, and it names no file.
            "an added line ++ x after the first hunk": (
                "@@ -0,0 +1 @@\n+++ x", ["@@ -0,0 +1 @@"], ["@@ -0,0 +1 @@"]),
        }
        for name, (lines, auditor, attacker) in cases.items():
            with self.subTest(name):
                diff = header + lines + "\n"
                self.assertEqual(reader_task.diff_outline(diff, False), "\n".join(auditor))
                self.assertEqual(reader_task.diff_outline(diff, True), "\n".join(attacker))


class FillTest(unittest.TestCase):
    def test_both_fills_agree_on_every_text(self):
        values = {"skill_dir": "/s", "scope": "a...b"}
        # Each row holds a text and what both fills give for it, or None
        # where both refuse it.
        cases = {
            "a text without a placeholder": ("plain {x}", "plain {x}"),
            "one name twice": ("{{scope}} and {{scope}}", "a...b and a...b"),
            "two names": ("{{skill_dir}}/{{scope}}", "/s/a...b"),
            "an unknown name": ("{{home}}", None),
            "a hyphen in the name": ("{{skill-dir}}", None),
            "a capital in the name": ("{{Skill_dir}}", None),
        }
        for name, (text, expected) in cases.items():
            with self.subTest(name):
                if expected is None:
                    with self.assertRaises(reader_task.TaskError):
                        reader_task.fill(text, values)
                    with self.assertRaises(install.InstallError):
                        install.fill(text, values)
                else:
                    self.assertEqual(reader_task.fill(text, values), expected)
                    self.assertEqual(install.fill(text, values), expected)


def request(argv, is_range=True):
    """Return the Request that main builds for argv, with the scope's kind given."""
    return reader_task.Request(reader_task.parse_args(argv + ["--out", "t.md"]), is_range)


# Each row holds the arguments of one kind of call, whether its scope is a
# range, and the fragments of its task in their order.
REQUESTS = {
    "a read": (["read", "a...b", "1"], True, ["read", "read-rows"]),
    "a read of an explanation": (["read-explanation", "e.md"], False,
                                 ["read-explanation", "read-rows"]),
    "an audit of a range": (["audit", "a...b"], True,
                            ["audit", "audit-range", "audit-comments", "audit-checks", "audit-answer"]),
    "an audit of a path": (["audit", "src"], False,
                           ["audit", "audit-comments", "audit-checks", "audit-answer"]),
    "an audit of a range with a plan": (
        ["audit", "a...b", "--plan", "p.md"], True,
        ["audit", "audit-range", "audit-comments", "audit-checks", "audit-reconcile",
         "audit-answer"]),
    "an audit of code": (["audit", "a...b", "--focus", "code"], True,
                         ["audit", "audit-range", "audit-code"]),
    "an audit of tests": (["audit", "a...b", "--focus", "tests"], True,
                          ["audit", "audit-range", "audit-code"]),
    "an audit of code with a plan": (
        ["audit", "a...b", "--focus", "code", "--plan", "p.md"], True,
        ["audit", "audit-range", "audit-code"]),
    "an attack": (["attack-build", "a...b"], True, ["attack-build"]),
}


def fragments_of(argv, is_range):
    r = request(argv, is_range)
    return reader_task.TASK_KINDS[r.args.kind].fragments(r)


class FragmentsTest(unittest.TestCase):
    def test_each_request_gets_its_fragments(self):
        for name, (argv, is_range, expected) in REQUESTS.items():
            with self.subTest(name):
                self.assertEqual(fragments_of(argv, is_range), expected)


class ParseArgsTest(unittest.TestCase):
    def test_a_usage_error_prints_one_line(self):
        err = io.StringIO()
        with contextlib.redirect_stderr(err), self.assertRaises(SystemExit) as raised:
            reader_task.parse_args(["audit", "a...b", "--focus", "docs", "--out", "t.md"])
        self.assertEqual(raised.exception.code, 2)
        self.assertEqual(len(err.getvalue().splitlines()), 1)
        self.assertTrue(err.getvalue().startswith("reader_task: "))


class AttackTextsTest(unittest.TestCase):
    def test_a_range_that_changes_nothing_is_refused(self):
        with self.assertRaises(reader_task.TaskError):
            reader_task.attack_texts("a...a", "")


class TaskFilesTest(unittest.TestCase):
    def test_every_file_of_tasks_is_a_fragment_of_some_task(self):
        used = {f for argv, is_range, _ in REQUESTS.values() for f in fragments_of(argv, is_range)}
        on_disk = {n[: -len(".md")] for n in os.listdir(reader_task.TASKS) if n.endswith(".md")}
        self.assertEqual(on_disk, used)

    # A path variable, such as `${CLAUDE_SKILL_DIR}` or `{{skill_dir}}`, is a
    # name that an agent or the installer fills in when it loads a file. The
    # files of `tasks/` are no SKILL.md, so neither fills them. The
    # placeholders that `reader_task.py` fills are held by
    # `test_each_task_is_written_whole`.
    def test_no_fragment_holds_a_path_variable(self):
        for name, text in reader_task.read_fragments(sorted(
                n[: -len(".md")] for n in os.listdir(reader_task.TASKS)
                if n.endswith(".md"))).items():
            with self.subTest(name):
                self.assertNotIn("${", text)
                self.assertNotIn("{{skill_dir}}", text)


@contextlib.contextmanager
def working_directory(path):
    before = os.getcwd()
    os.chdir(path)
    try:
        yield
    finally:
        os.chdir(before)


def git_in(repo, *args):
    return subprocess.run(["git", "-C", repo] + list(args), check=True,
                          capture_output=True, text=True).stdout.strip()


class InputPathTest(unittest.TestCase):
    def test_the_input_copy_is_named_by_the_last_task_of_the_name(self):
        # Each row holds the path of a task and the path of its input's copy.
        rows = {
            "plain": ("x-plan-attack-task.md", "x-plan-attack-input.md"),
            "part": ("x-read-1-task-2.md", "x-read-1-input-2.md"),
            "no -task": ("t.md", "t-input.md"),
            "slug holds -task": (os.path.join("d", "fix-task-queue-plan-attack-task.md"),
                                 os.path.join("d", "fix-task-queue-plan-attack-input.md")),
            "folder holds -task": (os.path.join("a-task.md", "t.md"),
                                   os.path.join("a-task.md", "t-input.md")),
        }
        for name, (task, expected) in rows.items():
            with self.subTest(name):
                self.assertEqual(reader_task.input_path(task), expected)


@unittest.skipUnless(shutil.which("git"), "git is not on PATH")
class TaskInARepositoryTest(unittest.TestCase):
    # Each test builds a repository in a temporary folder: a base commit with
    # one Python file, and a branch commit that changes it and adds two files.
    # The step check finds a step number `# 2.` without words in `b.py`, so
    # it exits 1, and
    # it cannot read `notes.txt`, which it names on a `skipped` line.
    def setUp(self):
        self.repo = tempfile.mkdtemp(prefix="reader-task-")
        self.addCleanup(shutil.rmtree, self.repo)
        git_in(self.repo, "init", "-q")
        self.write("a.py", "def f():\n    return 1\n")
        git_in(self.repo, "add", "-A")
        git_in(self.repo, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "base")
        self.base = git_in(self.repo, "rev-parse", "HEAD")
        self.write("a.py", "def f():\n    return 2\n")
        self.write("notes.txt", "a note\n")
        self.write("b.py", "def g():\n    # 2.\n    x()\n")
        git_in(self.repo, "add", "-A")
        git_in(self.repo, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "branch")
        self.range = self.base + "...HEAD"
        self.out = os.path.join(self.repo, "task.md")
        # The models of the roles are read below a scratch home. Its manifest
        # lists pi as the agent of one file, which makes pi an installed
        # agent, and nothing reads the file's path or hash. Its user file
        # gives pi's judge a model.
        self.home = tempfile.mkdtemp(prefix="reader-task-home-")
        self.addCleanup(shutil.rmtree, self.home)
        self.write_home(role_models.MANIFEST_PATH,
                        '{"files": {"/x": {"sha256": "0", "agents": ["pi"]}}}')
        self.write_home(role_models.USER_MODELS_PATH, '{"pi": {"judge": "p/strong"}}')
        # An explanation lies outside the repository, as the build's "How it
        # works" lies in the folder of its unit.
        self.explanation = os.path.join(self.home, "explanation.md")
        self.write_home(("explanation.md",), "The input enters at a.py:2.\n")

    def write_home(self, parts, text):
        path = os.path.join(self.home, *parts)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w") as f:
            f.write(text)

    def write(self, name, text):
        with open(os.path.join(self.repo, name), "w") as f:
            f.write(text)

    def run_main(self, *argv):
        """Run main in the repository and return the status, stdout and stderr."""
        out, err = io.StringIO(), io.StringIO()
        with working_directory(self.repo), contextlib.redirect_stdout(out), \
                contextlib.redirect_stderr(err):
            status = reader_task.main(list(argv) + ["--out", self.out], home=self.home)
        return status, out.getvalue(), err.getvalue()

    def task(self):
        with open(self.out) as f:
            return f.read()

    def test_each_task_is_written_whole(self):
        # The audit with a plan copies the plan beside its task, so the test
        # writes the plan first.
        self.write("p.md", "Status: approved\n")
        cases = {
            "a read of a range": ["read", self.range, "1"],
            "a read with --whole": ["read", self.range, "1", "--whole"],
            "a read of an explanation": ["read-explanation", self.explanation],
            "an audit of a range": ["audit", self.range, "--lines"],
            "an audit of a path": ["audit", "a.py"],
            "an audit of a range with a plan": ["audit", self.range, "--plan", "p.md"],
            "an audit of code": ["audit", self.range, "--lines", "--focus", "code"],
            "an attack": ["attack-build", self.range],
        }
        for name, argv in cases.items():
            with self.subTest(name):
                # Every placeholder of the fragments has a text, and every
                # text has a placeholder.
                with working_directory(self.repo):
                    r = reader_task.Request(reader_task.parse_args(argv + ["--out", self.out]),
                                            reader_task.scope_is_range(argv[1]))
                    kind = reader_task.TASK_KINDS[r.args.kind]
                    names = kind.fragments(r)
                    texts = reader_task.read_fragments(names)
                    used = {n for t in texts.values() for n in reader_task.PLACEHOLDER.findall(t)}
                    self.assertEqual(used, set(kind.placeholders(r)))
                status, out, _ = self.run_main(*argv)
                self.assertEqual(status, 0)
                self.assertIn("subagent: " + kind.subagent, out)
                # Every reader runs in the judge role, READER_ROLE of
                # reader_task.py.
                self.assertIn("model: judge -- pi p/strong", out)
                self.assertNotIn("{{", self.task())
                # Each task names the checkout that the script ran in, as git
                # gives it, with the links of the scratch folder resolved.
                self.assertIn(os.path.realpath(self.repo), self.task())

    def test_a_read_of_an_explanation_names_it_by_its_absolute_path(self):
        # main runs in the repository, so the call names the explanation in
        # the scratch home by a path relative to the repository.
        relative = os.path.relpath(self.explanation, self.repo)
        self.assertEqual(self.run_main("read-explanation", relative)[0], 0)
        self.assertIn(os.path.realpath(self.explanation), self.task())

    def test_an_unknown_range_fails_for_each_task_and_writes_no_file(self):
        # The part list refuses the range of the read. The step check refuses
        # the range of the audit, and git refuses the range of the attack.
        # `placeholders_of_read_explanation` refuses an explanation that does
        # not exist.
        cases = {
            "a read": ["read", "nosuch...HEAD", "1"],
            "an audit": ["audit", "nosuch...HEAD"],
            "an attack": ["attack-build", "nosuch...HEAD"],
            "a read of a missing explanation": [
                "read-explanation", os.path.join(self.home, "missing.md")],
        }
        for name, argv in cases.items():
            with self.subTest(name):
                status, out, err = self.run_main(*argv)
                self.assertEqual(status, 2)
                self.assertEqual(out, "")
                self.assertEqual(len(err.splitlines()), 1)
                self.assertFalse(os.path.exists(self.out))

    def test_a_malformed_user_file_fails_for_each_task_and_writes_no_file(self):
        self.write_home(role_models.USER_MODELS_PATH, '{"pi": {"review": "m"}}')
        for name, argv in {"a read": ["read", self.range, "1"],
                           "an audit": ["audit", self.range],
                           "an attack": ["attack-build", self.range]}.items():
            with self.subTest(name):
                status, out, err = self.run_main(*argv)
                self.assertEqual(status, 2)
                self.assertEqual(out, "")
                self.assertEqual(len(err.splitlines()), 1)
                self.assertFalse(os.path.exists(self.out))

    def test_an_empty_range_fails_for_the_attack(self):
        status, _, _ = self.run_main("attack-build", self.base + "..." + self.base)
        self.assertEqual(status, 2)
        self.assertFalse(os.path.exists(self.out))

    def test_a_path_fails_for_the_attack(self):
        status, _, _ = self.run_main("attack-build", "a.py")
        self.assertEqual(status, 2)
        self.assertFalse(os.path.exists(self.out))

    # The part list cuts the files in path order, so part 1 opens with
    # `a.py`.
    def test_a_read_holds_the_spans_of_its_part(self):
        self.assertEqual(self.run_main("read", self.range, "1")[0], 0)
        self.assertIn("a.py:2-2", self.task())

    def test_a_whole_read_holds_every_line_of_a_long_change(self):
        # A file of 400 lines on top of setUp's branch makes the change longer
        # than the part list's default size of 300 lines, which cuts it, so
        # without `--whole` the change has a part 2.
        self.write("long.py", "".join("x = %d\n" % n for n in range(400)))
        git_in(self.repo, "add", "-A")
        git_in(self.repo, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "long")
        self.assertEqual(self.run_main("read", self.range, "2")[0], 0)
        self.assertEqual(self.run_main("read", self.range, "1", "--whole")[0], 0)
        for span in ("a.py:2-2", "b.py:1-3", "long.py:1-400"):
            self.assertIn(span, self.task())

    def test_an_audit_keeps_the_skipped_lines_before_the_findings(self):
        self.assertEqual(self.run_main("audit", self.range)[0], 0)
        task = self.task()
        self.assertLess(task.index("skipped notes.txt"), task.index("b.py:2"))

    def test_a_task_lands_in_a_checks_folder_that_does_not_exist_yet(self):
        self.out = os.path.join(self.home, "units", "0001-u", "checks", "a-read-task.md")
        self.assertEqual(self.run_main("read", self.range, "1")[0], 0)
        self.assertIn("a.py:2-2", self.task())

    def test_a_reader_task_keeps_the_input_its_reader_reads(self):
        self.write("x-plan.md", "Status: approved\n")
        self.out = os.path.join(self.repo, "x-task.md")
        copy = os.path.join(self.repo, "x-input.md")
        # Each row holds the call and whether a copy of the reader's input
        # lies beside the task. A read of a range reads git, which keeps the
        # commits, so it keeps no copy.
        rows = {
            "audit of a plan": (["audit", "x-plan.md"], "Status: approved\n"),
            "audit with --plan": (["audit", self.range, "--plan", "x-plan.md"],
                                  "Status: approved\n"),
            "read-explanation": (["read-explanation", self.explanation],
                                 "The input enters at a.py:2.\n"),
            "read": (["read", self.range, "1"], None),
        }
        for name, (argv, expected) in rows.items():
            with self.subTest(name):
                if os.path.exists(copy):
                    os.remove(copy)
                self.assertEqual(self.run_main(*argv)[0], 0)
                if expected is None:
                    self.assertFalse(os.path.exists(copy))
                else:
                    with open(copy) as f:
                        self.assertEqual(f.read(), expected)

    def test_a_task_that_cannot_be_written_leaves_no_copy(self):
        self.write("x-plan.md", "Status: approved\n")
        # A folder stands at the task's path, so the move of the task fails
        # after both files were written beside their places.
        self.out = os.path.join(self.repo, "x-plan-audit-code-task.md")
        os.mkdir(self.out)
        status, _, err = self.run_main("audit", "x-plan.md")
        self.assertEqual(status, 2)
        self.assertEqual(len(err.splitlines()), 1)
        self.assertFalse(os.path.exists(os.path.join(self.repo, "x-plan-audit-code-input.md")))

    def test_a_rerun_that_cannot_write_its_task_keeps_the_earlier_round(self):
        # The first round writes the task and the copy. Then a folder stands
        # where the second round writes its task, so that round fails.
        self.write("x-plan.md", "Status: approved\n")
        copy = os.path.join(self.repo, "x-plan-audit-code-input.md")
        self.out = os.path.join(self.repo, "x-plan-audit-code-task.md")
        self.run_main("audit", "x-plan.md")
        self.write("x-plan.md", "Status: reviewed\n")
        os.remove(self.out)
        os.mkdir(self.out)
        before = sorted(os.listdir(self.repo))
        status, _, _ = self.run_main("audit", "x-plan.md")
        self.assertEqual(status, 2)
        with open(copy) as f:
            self.assertEqual(f.read(), "Status: approved\n")
        # The failed round leaves no file of its own under any name.
        self.assertEqual(sorted(os.listdir(self.repo)), before)

    def test_an_out_file_that_cannot_be_written_prints_one_line(self):
        # The repository is a folder, so no file can be written at its path.
        self.out = self.repo
        status, out, err = self.run_main("read", self.range, "1")
        self.assertEqual(status, 2)
        self.assertEqual(out, "")
        self.assertEqual(len(err.splitlines()), 1)


if __name__ == "__main__":
    unittest.main()
