"""Tests of step.py, with RepoStates that the tests build."""

import contextlib
import io
import json
import os
import shlex
import shutil
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import step  # noqa: E402
from repo_state import (RECORD_FILE, UNITS_UNREAD, RepoState, Stop,  # noqa: E402
                        is_full_draft, lessons_of, read_file, unit_files)


def a_repo_state(waiting=(), candidates=None, rule_pulls=(), units="/h/units", tools=None,
                 unit_statuses=None, folders=None, full_drafts=()):
    """Return a RepoState as `repo_state_or_stop` would read it: the values
    that the steps decide on from the arguments, and the checkout, the
    repository and the ownership as fixed lines. waiting holds the units whose
    record reads `Status: waiting`, by which the build marks a unit for its
    postmortem, and candidates maps a unit to the state of its candidates
    file. units is the path of the units folder. tools maps an agent to its
    handover tool, and by default no agent has one. unit_statuses maps a unit
    to the statuses of its plans, and by default no unit has a plan. folders
    maps each unit to its folder, and by default each unit of waiting,
    candidates and unit_statuses has the folder `0001-<unit>` in units.
    full_drafts holds the units whose draft is saved."""
    if folders is None:
        named = list(waiting) + list(candidates or {}) + list(unit_statuses or {})
        folders = {u: os.path.join(units, "0001-" + u) for u in named}
    by_label = {"checkout": ["/r (main)"], "main": ["/r"], "github": ["owner/repo"],
                "owner": ["own"], "units": [units]}
    return RepoState(by_label, dict(folders), list(waiting), dict(candidates or {}),
                     list(rule_pulls), tools or {}, dict(unit_statuses or {}), list(full_drafts))


def unread(repo_state):
    """Return repo_state with the line that a failed read of the unit folders
    gives, `units unread: unknown (<reason>)`, here with the reason x."""
    return repo_state._replace(by_label={**repo_state.by_label, UNITS_UNREAD: ["unknown (x)"]})


def heading(name):
    """Return the first line that `render_step` prints for the step name,
    `# <stage>: <the step's title>`."""
    return "# %s: %s" % (step.STAGE, step.STEPS[name].title)


def next_commands(text):
    """Return the commands of the section `## Next` of a printed step, by
    the label of their transition, or {} where the step has no such section."""
    if "\n## Next\n" not in text:
        return {}
    commands = {}
    for line in text.split("\n## Next\n", 1)[1].splitlines():
        if line.startswith("- "):
            label, _, command = line[2:].partition(": `")
            commands[label] = command.rstrip("`")
    return commands


def argv_of(command):
    """Return the arguments of a printed command after `python3 "<script>"`,
    with "x" for each `<name>` that the session would fill in."""
    return ["x" if w.startswith("<") else w for w in shlex.split(command)[2:]]


def read_json(path):
    with open(path) as f:
        return json.load(f)


def write_json(path, data):
    with open(path, "w") as f:
        json.dump(data, f)


# Each row has a name and holds a RepoState and a run state. The run state is
# what the run file holds besides the RepoState, such as the unit, and `open`
# writes the run file to keep what it read. A row without `last_step` stands
# for the first step of a run. The tests of the texts in test_texts.py render
# every step in every row.
CONTEXTS = {
    "a unit without candidates": (a_repo_state(["u"]), {"unit": "u"}),
    "candidates without the owner's answer": (a_repo_state(["u"], {"u": "unanswered"}),
                                              {"unit": "u"}),
    "candidates with the owner's answer": (a_repo_state(["u"], {"u": "picked"}),
                                           {"unit": "u"}),
    "two waiting units": (a_repo_state(["u", "w"]), {"unit": "u"}),
    "a later step of a run": (a_repo_state(["u"]), {"unit": "u", "last_step": "candidates"}),
    # The run read the waiting record of u at `open`, and the step `record`
    # wrote it as recorded since. The step `handover` follows `after`.
    "after the record": (a_repo_state(["u"]), {"unit": "u", "last_step": "after"}),
    "after the record with a handover tool": (a_repo_state(["u"], tools={"claude": "tool-h"}),
                                              {"unit": "u", "last_step": "after"}),
}


class StepsTest(unittest.TestCase):
    def test_every_transition_names_a_step_and_its_command_is_taken(self):
        for name, s in step.STEPS.items():
            for transition in s.transitions:
                with self.subTest(step=name, transition=transition.label):
                    # `open` is no step of STEPS, and a transition may lead to
                    # it, as the transition of the question which unit does.
                    self.assertIn(transition.to, list(step.STEPS) + ["open"])
                    argv = argv_of(step.command("s.py", transition.to, transition.options))
                    self.assertEqual(step.parse_args(argv)[0], transition.to)

    def test_a_step_that_only_open_prints_is_refused(self):
        # `candidates` is a step of STEPS, and `open` prints it as the first
        # step of a unit, but no transition leads to it.
        for name in ("stop", "unit", "candidates", "nothing"):
            with self.subTest(name):
                with self.assertRaises(step.StepError):
                    step.parse_args([name, "--unit", "u"])

    def test_open_prints_the_step_that_the_files_of_the_unit_folders_call_for(self):
        # Each row holds what the read returned, a RepoState or a Stop, the
        # run state of the call to `open` and the step that `open` prints.
        cases = {
            "a Stop of the read": (Stop("no GitHub origin"), {}, "stop"),
            "one waiting unit": (a_repo_state(["u"]), {}, "candidates"),
            "candidates without the owner's answer": (
                a_repo_state(["u"], {"u": "unanswered"}), {}, "pick"),
            "candidates with the owner's answer": (a_repo_state(["u"], {"u": "picked"}), {},
                                                   "draft"),
            "an answer that picks no lesson": (a_repo_state(["u"], {"u": "picked none"}), {},
                                               "record"),
            "two waiting units without one named": (a_repo_state(["u", "w"]), {}, "unit"),
            "two waiting units with one named": (a_repo_state(["u", "w"], {"w": "unanswered"}),
                                                 {"unit": "w"}, "pick"),
            # A unit without a waiting record had its postmortem or never
            # asked for one, so the stage opens its merge.
            "a named unit without a waiting record or candidates": (
                a_repo_state(["u"], folders={"u": "/h/units/0001-u", "x": "/h/units/0002-x"}),
                {"unit": "x"}, "handover"),
            # Every step of a unit names files in its folder.
            "a named unit without a folder": (a_repo_state(["u"]), {"unit": "x"}, "stop"),
            "a named unit without a waiting record whose plans are reviewed": (
                a_repo_state(unit_statuses={"x": ["reviewed", "reviewed"]}), {"unit": "x"},
                "handover"),
            # The build of x is not done, so its next stage is the build, and
            # the merge would only stop the approved plan as not reviewed.
            "a named unit without a waiting record whose plan is approved": (
                a_repo_state(unit_statuses={"x": ["reviewed", "approved"]}), {"unit": "x"},
                "stop"),
            "a named unit without a waiting record and unread unit folders": (
                unread(a_repo_state(unit_statuses={"x": ["reviewed"]})), {"unit": "x"}, "stop"),
            # The unit u has a candidates file and no waiting record, so no
            # unit waits.
            "candidates without a waiting record": (a_repo_state([], {"u": "picked"}), {},
                                                    "stop"),
            "no waiting unit": (a_repo_state(), {}, "stop"),
            "unit folders that cannot be read": (
                unread(a_repo_state(["u"])), {}, "stop"),
        }
        for name, (repo_state, run_state, expected) in cases.items():
            with self.subTest(name):
                self.assertEqual(step.first_step(repo_state, run_state), expected)

    def test_a_saved_draft_resumes_at_the_record(self):
        # Each row holds whether the unit's draft is saved, and the step that
        # `open` prints for its picked candidates.
        rows = {"draft saved": (["u"], "record"), "no draft": ([], "draft")}
        for name, (saved, expected) in rows.items():
            with self.subTest(name):
                repo_state = a_repo_state(["u"], {"u": "picked"}, full_drafts=saved)
                self.assertEqual(step.first_step(repo_state, {}), expected)

    def test_a_one_line_draft_is_no_full_draft(self):
        # Each row holds the text of the saved draft, None for none, and
        # whether it is a draft of the record.
        rows = {"none": (None, False), "one line": ("no record: x\n", False),
                "one line and its reason": ("no record: x\nThe channel is down.\n", False),
                "a draft": ("Unit: u\nPicked: L1\n", True)}
        for name, (text, expected) in rows.items():
            with self.subTest(name):
                self.assertEqual(is_full_draft(text), expected)

    def test_a_unit_whose_build_is_not_done_stops_with_the_build_s_command(self):
        repo_state = a_repo_state(unit_statuses={"x": ["approved"]})
        self.assertIn("kt-build x", step.stop_reason(repo_state, {"unit": "x"}))

    def test_the_handover_carries_the_line_of_after_only_after_it(self):
        # A run that went through `after` hands over its line, and a run that
        # `open` started at `handover` says that the unit has no postmortem
        # waiting. Each row holds the run state and whether the message names
        # the step `after`.
        rows = {"after the record": ({"unit": "u", "last_step": "after"}, True),
                "opened at the handover": ({"unit": "u"}, False)}
        for name, (run_state, after) in rows.items():
            with self.subTest(name):
                message = step.handover_values(a_repo_state(["u"]),
                                               {**run_state, "script": "s.py"})["message"]
                self.assertEqual("step `after`" in message, after)

    def test_the_handover_names_the_resolved_merge_script(self):
        # The postmortem's script runs by a path with `..` in it, as the
        # build runs it, and the merge's path keeps that prefix.
        script = "/s/kt-build/../kt-postmortem/scripts/step.py"
        texts = step.read_texts(step.STEPS_FOLDER)
        for name, with_tool in (("after the record with a handover tool", True),
                                ("after the record", False)):
            with self.subTest(name):
                repo_state, run_state = CONTEXTS[name]
                text = step.render_step("handover", repo_state, run_state, texts, script)
                # The texts of the step add `open --unit` and the unit after
                # each path of the merge's script.
                here = 'python3 "/s/kt-build/../kt-postmortem/../kt-merge/scripts/step.py" ' \
                       'open --unit u'
                self.assertIn(here, text)
                self.assertEqual('python3 "/s/kt-merge/scripts/step.py" open --unit u' in text,
                                 with_tool)
                self.assertEqual("tool-h" in text, with_tool)

    def test_the_rules_print_above_the_first_step_of_a_run_and_no_later_one(self):
        # A templates function gives the names of the files of `steps/` that
        # the step prints, in order: `rules`, the text that says the
        # postmortem changes no rule file, and the step's own template. The
        # frame is no template of a step, and `printed` puts it above the
        # first step itself.
        for name in ("candidates", "pick", "draft", "record"):
            with self.subTest(name):
                first, run_state = CONTEXTS["a unit without candidates"]
                self.assertEqual(step.STEPS[name].templates(first, run_state), ["rules", name])
                later, run_state = CONTEXTS["a later step of a run"]
                self.assertEqual(step.STEPS[name].templates(later, run_state), [name])


class MainTest(unittest.TestCase):
    # A RepoState that the test builds from the units folder of the test
    # stands for the read of the repository, and the run files lie in a home
    # folder of the test.
    def setUp(self):
        self.root = tempfile.mkdtemp(prefix="kt-postmortem-")
        self.addCleanup(shutil.rmtree, self.root)
        self.home = os.path.join(self.root, "home")
        self.units = os.path.join(self.root, "units")
        os.makedirs(self.home)
        os.makedirs(self.units)

    def hand(self, unit):
        """Write the waiting record of unit into the unit's folder
        `0001-<unit>`, as the build marks a unit for its postmortem."""
        folder = os.path.join(self.units, "0001-" + unit)
        os.makedirs(folder)
        with open(os.path.join(folder, RECORD_FILE), "w") as f:
            f.write("Status: waiting\nUnit: %s\nDate: 2026-12-07\n" % unit)

    def read(self, cwd, home):
        """Return the RepoState of the units folder of the test, as `open` reads it."""
        # The test made the folders, so their read gives no reason.
        folders, files, _ = unit_files(self.units)
        waiting, candidates = lessons_of(
            files, lambda u, n: read_file(os.path.join(folders[u], n)))
        return a_repo_state(waiting, candidates, units=self.units, folders=folders)

    def call(self, *argv):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            status = step.main(list(argv), cwd=self.root, home=self.home, read=self.read)
        return status, out.getvalue(), err.getvalue()

    def walk(self, out, path):
        """Run the command of each transition of path in turn, from the step
        that out printed, check that each call succeeds, and return what the
        last one printed."""
        for label in path:
            status, out, _ = self.call(*argv_of(next_commands(out)[label]))
            self.assertEqual(status, 0, out)
        return out

    def test_the_printed_commands_of_one_path_lead_to_its_last_step(self):
        # Each row is the path of the postmortem of one unit from `open`, by
        # the labels of the transitions. The owner picks no lesson in the
        # first, and the reader of the draft answers one line in the second.
        # Both end at `handover`, which opens the merge of the unit and has no
        # command of its own.
        rows = {
            "no lesson picked": ["the reader returned candidates",
                                 "the owner picked no lesson", "the record is written",
                                 "the owner was told how the postmortem ended"],
            "a one-line draft": ["the reader returned candidates", "the owner picked lessons",
                                 "the reader answered one line, `no draft` or `no record`",
                                 "the owner was told how the postmortem ended"],
        }
        self.hand("u")
        for name, path in rows.items():
            with self.subTest(name):
                status, out, _ = self.call("open", "--unit", "u")
                self.assertEqual(status, 0)
                out = self.walk(out, path)
                self.assertIn(heading("handover"), out)
                self.assertIn('kt-merge/scripts/step.py" open --unit u', out)
                self.assertNotIn("## Next", out)

    def test_a_call_keeps_a_version_of_a_changed_file(self):
        # 1. `open` keeps the waiting record, which has no copy yet.
        # 2. A later call finds no changed file and keeps nothing.
        # 3. After the session writes the candidates, a call keeps a second
        #    version.

        # 1. open
        self.hand("u")
        versions = os.path.join(self.units, "0001-u", "versions")
        _, out, _ = self.call("open", "--unit", "u")
        # The folder takes the step that the call names, `open`, and not the
        # step that it prints.
        self.assertEqual(os.listdir(versions), ["0001-%s-open" % step.STAGE])
        # 2. call with no change
        command = argv_of(next_commands(out)["the reader returned candidates"])
        self.call(*command)
        self.assertEqual(len(os.listdir(versions)), 1)
        # 3. write the candidates and call again
        with open(os.path.join(self.units, "0001-u", "candidates.md"), "w") as f:
            f.write("Unit: u\n- L1. a lesson\n")
        self.call(*command)
        self.assertEqual(len(os.listdir(versions)), 2)

    def test_two_units_of_one_checkout_keep_two_runs(self):
        # The build of u and the build of w hand both units over in the same
        # checkout. The `open` of w comes between two calls of u, and the
        # call of u still reads u's run.
        for unit in ("u", "w"):
            self.hand(unit)
        _, out_u, _ = self.call("open", "--unit", "u")
        self.call("open", "--unit", "w")
        command = next_commands(out_u)["the reader returned candidates"]
        status, out, err = self.call(*argv_of(command))
        self.assertEqual(status, 0, err)
        self.assertIn(heading("pick"), out)
        self.assertIn(os.path.join(self.units, "0001-u", "candidates.md"), out)

    def test_a_stop_removes_the_run_of_its_unit_and_no_other(self):
        # u and w each have a run. The unit folders then cannot be read,
        # and `open --unit u` stops, which removes u's run and keeps w's.
        for unit in ("u", "w"):
            self.hand(unit)
            self.call("open", "--unit", unit)
        read = self.read
        self.read = lambda cwd, home: unread(read(cwd, home))
        status, out, _ = self.call("open", "--unit", "u")
        self.assertEqual(status, 0)
        self.assertIn(heading("stop"), out)
        self.assertFalse(os.path.exists(step.run_path(self.root, "u", self.home)))
        self.assertTrue(os.path.exists(step.run_path(self.root, "w", self.home)))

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
        # The run file of a call is keyed on its unit, and no `open` wrote
        # one for the unit `other`.
        status, out, err = self.call("pick", "--unit", "other")
        self.assertEqual(status, 2)
        self.assertEqual(out, "")
        self.assertIn("open", err)

    def test_a_run_file_of_the_earlier_version_names_open(self):
        # `open --unit u` starts a run only for a unit whose record waits.
        self.hand("u")
        self.call("open", "--unit", "u")
        path = step.run_path(self.root, "u", self.home)
        run = read_json(path)
        # The file holds what `open` wrote, under the keys `state` and
        # `facts` that a run file of the earlier version has.
        write_json(path, {"state": run["repo_state"], "facts": run["run_state"]})
        # On the run file as `open` wrote it, the same call prints its step
        # and exits 0, so the exit status 2 of this test comes from the keys
        # alone.
        status, _, err = self.call("pick", "--unit", "u")
        self.assertEqual((status, len(err.splitlines())), (2, 1))
        self.assertIn("open", err)


if __name__ == "__main__":
    unittest.main()
