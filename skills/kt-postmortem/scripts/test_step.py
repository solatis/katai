"""Tests of step.py, with States that the tests build."""

import contextlib
import io
import os
import shlex
import shutil
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import step  # noqa: E402
from state import HANDED_SUFFIX, LESSONS_UNREAD, State, Stop, lessons_of  # noqa: E402


def a_state(waiting=(), candidates=None, rule_pulls=(), lessons="/h/lessons"):
    """Return a State as `state_or_stop` would read it: the values that the
    steps decide on from the arguments, and the checkout, the repository and
    the ownership as fixed lines that only the frame prints. waiting holds
    the units with a handed file, the file by which the merge marks a unit
    for its postmortem, and candidates maps a unit to the state of its
    candidates file. lessons is the path of the lessons folder, which the
    steps name in the paths of the unit's files."""
    by_label = {"checkout": ["/r (main)"], "github": ["owner/repo"], "owner": ["own"],
                "lessons": [lessons]}
    return State(by_label, list(waiting), dict(candidates or {}), list(rule_pulls))


def unread(state):
    """Return state with the line that a failed read of the lessons folder
    gives, `lessons unread: unknown (<reason>)`, here with the reason x."""
    return state._replace(by_label={**state.by_label, LESSONS_UNREAD: ["unknown (x)"]})


def heading(name):
    """Return the first line that `render_step` prints for the step name,
    `# <stage>: <the step's title>`."""
    return "# %s: %s" % (step.STAGE, step.STEPS[name].title)


def next_commands(text):
    """Return the commands of the section `## Next` of a printed step, by
    the words of their outcome, or {} where the step has no such section."""
    commands = {}
    for line in text.split("## Next", 1)[-1].splitlines():
        if line.startswith("- "):
            words, _, command = line[2:].partition(": `")
            commands[words] = command.rstrip("`")
    return commands


def argv_of(command):
    """Return the arguments of a printed command after `python3 "<script>"`,
    with "x" for each `<name>` that the session would fill in."""
    return ["x" if w.startswith("<") else w for w in shlex.split(command)[2:]]


# Each row holds a situation by name: its State and its facts, the values
# that the run file, the file where `open` keeps what it read, holds for a
# call, such as its unit. A row without `last_step` stands for the first step
# of a run. The tests of the texts in test_texts.py render every step in
# every row.
SITUATIONS = {
    "a unit without candidates": (a_state(["u"]), {"unit": "u"}),
    "candidates without the owner's answer": (a_state(["u"], {"u": "unanswered"}),
                                              {"unit": "u"}),
    "candidates with the owner's answer": (a_state(["u"], {"u": "picked"}), {"unit": "u"}),
    "two waiting units": (a_state(["u", "w"]), {"unit": "u"}),
    "a later step of a run": (a_state(["u"]), {"unit": "u", "last_step": "candidates"}),
    # The fresh read of `after` failed, so it found no waiting unit, while the
    # run is still the unit u's. `last_step` names `record`, the step before
    # `after`, so the row is no first step of a run.
    "a lessons folder that the fresh read could not read": (
        unread(a_state()),
        {"unit": "u", "last_step": "record"}),
}


class StepsTest(unittest.TestCase):
    def test_every_outcome_names_a_step_and_its_command_is_taken(self):
        for name, s in step.STEPS.items():
            for o in s.outcomes:
                with self.subTest(step=name, outcome=o.words):
                    # `open` is no row of STEPS, and an outcome may lead to
                    # it, as the outcome of the question which unit does.
                    self.assertIn(o.step, list(step.STEPS) + ["open"])
                    argv = argv_of(step.command("s.py", o.step, o.options))
                    self.assertEqual(step.parse_args(argv)[0], o.step)

    def test_a_step_that_only_open_prints_is_refused(self):
        # `candidates` is a row of STEPS, and `open` prints it as the first
        # step of a unit, but no outcome leads to it.
        for name in ("stop", "unit", "candidates", "nothing"):
            with self.subTest(name):
                with self.assertRaises(step.StepError):
                    step.parse_args([name, "--unit", "u"])

    def test_open_prints_the_step_that_the_files_of_the_lessons_folder_call_for(self):
        # Each row holds a State, the facts of `open` and the step it prints.
        cases = {
            "a Stop of the read": (Stop("no GitHub origin"), {}, "stop"),
            "one waiting unit": (a_state(["u"]), {}, "candidates"),
            "candidates without the owner's answer": (
                a_state(["u"], {"u": "unanswered"}), {}, "pick"),
            "candidates with the owner's answer": (a_state(["u"], {"u": "picked"}), {},
                                                   "draft"),
            "an answer that picks no lesson": (a_state(["u"], {"u": "picked none"}), {},
                                               "record"),
            "two waiting units without one named": (a_state(["u", "w"]), {}, "unit"),
            "two waiting units with one named": (a_state(["u", "w"], {"w": "unanswered"}),
                                                 {"unit": "w"}, "pick"),
            "a named unit without a handed file or candidates": (a_state(["u"]), {"unit": "x"},
                                                                 "stop"),
            # The unit u has a candidates file and no handed file, so no unit
            # waits.
            "candidates without a handed file": (a_state([], {"u": "picked"}), {}, "stop"),
            "no waiting unit": (a_state(), {}, "stop"),
            "a lessons folder that cannot be read": (
                unread(a_state(["u"])), {}, "stop"),
        }
        for name, (state, facts, expected) in cases.items():
            with self.subTest(name):
                self.assertEqual(step.first_step(state, facts), expected)

    def test_the_rules_print_above_the_first_step_of_a_run_and_no_later_one(self):
        # A parts function gives the names of the files of `steps/` that the
        # step prints, in order: `rules`, the text that says the postmortem
        # changes no rule file, and the step's own part. The frame is no part, and
        # `printed` puts it above the first step itself.
        for name in ("candidates", "pick", "draft", "record"):
            with self.subTest(name):
                first, facts = SITUATIONS["a unit without candidates"]
                self.assertEqual(step.STEPS[name].parts(first, facts), ["rules", name])
                later, facts = SITUATIONS["a later step of a run"]
                self.assertEqual(step.STEPS[name].parts(later, facts), [name])


class MainTest(unittest.TestCase):
    # A State that the test builds from the lessons folder of the test stands
    # for the read of the repository, and the run file lies in a home folder
    # of the test. The step `after` reads that folder again through
    # self.fresh, which a test replaces to make that read fail.
    def setUp(self):
        self.root = tempfile.mkdtemp(prefix="kt-postmortem-")
        self.addCleanup(shutil.rmtree, self.root)
        self.home = os.path.join(self.root, "home")
        self.lessons = os.path.join(self.root, "lessons")
        self.fresh = lessons_of
        os.makedirs(self.home)
        os.makedirs(self.lessons)

    def hand(self, unit):
        """Write the handed file of unit with the `Unit:` line, the one line of
        it that the stage reads."""
        with open(os.path.join(self.lessons, unit + HANDED_SUFFIX), "w") as f:
            f.write("Unit: %s\n" % unit)

    def answer(self, unit):
        """Write the candidates file of unit with an answer that picks L1."""
        with open(os.path.join(self.lessons, unit + "-candidates.md"), "w") as f:
            f.write("Unit: %s\n- L1. Place: x\n\n## Owner's answer\n\nPicked: L1\n" % unit)

    def read(self, cwd, home):
        """Return the State of the lessons folder of the test, as `open` reads it."""
        # The test made the folder, so its read gives no reason.
        waiting, candidates, _ = lessons_of(self.lessons)
        return a_state(waiting, candidates, lessons=self.lessons)

    def call(self, *argv):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            status = step.main(list(argv), cwd=self.root, home=self.home, read=self.read,
                               fresh=self.fresh)
        return status, out.getvalue(), err.getvalue()

    def walk(self, out, path):
        """Run the command of each outcome of path in turn, from the step that
        out printed, check that each call succeeds, and return what the last
        one printed."""
        for words in path:
            status, out, _ = self.call(*argv_of(next_commands(out)[words]))
            self.assertEqual(status, 0, out)
        return out

    def test_the_printed_commands_of_one_path_lead_to_its_last_step(self):
        # The postmortem of one unit, whose owner picks no lesson, ends at
        # `after` with no command.
        path = ["the reader returned candidates", "the owner picked no lesson",
                "the record is written"]
        self.hand("u")
        status, out, _ = self.call("open")
        self.assertEqual(status, 0)
        out = self.walk(out, path)
        self.assertIn(heading("after"), out)
        self.assertNotIn("## Next", out)

    def test_after_leads_to_the_next_unit_that_the_folder_holds_now(self):
        # u and w wait when `open` reads the folder. While u's postmortem
        # runs, w's handed file goes and v's comes, so only a fresh read at
        # `after` names v. The test does not delete u's own handed file, as
        # the session would, and `after` still leads past u, because
        # `next_unit` leaves out the run's unit.
        for unit in ("u", "w"):
            self.hand(unit)
        status, out, _ = self.call("open", "--unit", "u")
        self.assertEqual(status, 0)
        os.remove(os.path.join(self.lessons, "w" + HANDED_SUFFIX))
        self.hand("v")
        out = self.walk(out, ["the reader returned candidates", "the owner picked no lesson",
                              "the record is written"])
        command = next_commands(out)["another unit waits for its postmortem"]
        self.assertEqual(argv_of(command), ["open", "--unit", "v"])

    def test_after_leads_to_no_unit_that_holds_the_owner_s_answer(self):
        # Both units have the owner's answer and keep their files, as after a
        # draft that answers one line. The `after` of each names the other
        # and leads to neither. Were it to lead to the other, that unit would
        # resume at its draft, run the subagent of the draft again, and its
        # `after` would lead back to the first unit, without end.
        for unit in ("u", "w"):
            self.hand(unit)
            self.answer(unit)
        for unit, other in (("u", "w"), ("w", "u")):
            with self.subTest(unit):
                _, out, _ = self.call("open", "--unit", unit)
                out = self.walk(out, ["the reader answered one line, `no draft` or "
                                      "`no record`"])
                self.assertIn(heading("after"), out)
                self.assertNotIn("## Next", out)
                # `after-next.md` lists the waiting units with the owner's
                # answer as bullets, each on a line of its own.
                self.assertIn("- " + other, out)

    def test_after_names_why_the_lessons_folder_could_not_be_read(self):
        # The fresh read of `after` fails, as on a folder that lost its
        # permissions after `open`, while another unit still waits.
        for unit in ("u", "w"):
            self.hand(unit)
        _, out, _ = self.call("open", "--unit", "u")
        self.fresh = lambda folder: ([], {}, "%s: Permission denied" % folder)
        out = self.walk(out, ["the reader answered `no record`"])
        self.assertIn("Permission denied", out)
        self.assertNotIn("## Next", out)

    def test_an_open_that_asks_which_unit_starts_no_run_of_a_unit(self):
        # With two units waiting, `open` asks the owner, and a step of either
        # unit is refused until `open --unit` names one.
        for unit in ("u", "w"):
            self.hand(unit)
        _, out, _ = self.call("open")
        self.assertIn(heading("unit"), out)
        status, _, err = self.call("pick", "--unit", "u")
        # `main` refuses the call with exit status 2 and one line on stderr,
        # which tells the session to run `open`.
        self.assertEqual(status, 2)
        self.assertIn("open", err)

    def test_a_call_for_another_unit_is_refused(self):
        self.hand("u")
        self.call("open")
        # `checked_unit` refuses a unit other than the run's.
        status, out, err = self.call("pick", "--unit", "other")
        self.assertEqual(status, 2)
        self.assertEqual(out, "")
        self.assertIn("open", err)


if __name__ == "__main__":
    unittest.main()
