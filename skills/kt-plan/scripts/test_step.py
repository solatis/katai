"""Tests of step.py, with RepoStates that the tests build."""

import contextlib
import datetime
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
from repo_state import FAILURE, Note, RepoState, Stop, failure  # noqa: E402

NOTE = Note("/r/.katai/AGENTS.md", "no")
NO_KEYS = "branches none, titles none"


def a_repo_state(plans=(), seed_reports=(), owner="own", root_agents="Layout",
                 milestones="0 open", issues="0 in 90 days", ticket_keys=NO_KEYS, tools=None,
                 units_folder="/h/units"):
    """Return a RepoState with the values that the steps decide on, and others
    as the read gives them. tools maps an agent, such as `claude`, to the
    handover tool that its install recorded."""
    by_label = {"checkout": ["/r (main)"], "github": ["owner/repo"], "owner": [owner],
                "units": [units_folder], "milestones": [milestones], "issues": [issues],
                "ticket keys": [ticket_keys], "approvals": ["someone 3, none 1"],
                "root AGENTS.md": [root_agents],
                "local note": ["/r/.katai/AGENTS.md (excluded no)"]}
    return RepoState(by_label, list(plans), list(seed_reports), NOTE, dict(tools or {}))


def plan(name, status="draft", unit="u"):
    return {"unit": unit, "file": name + "-plan.md",
            "path": "/h/units/0001-%s/%s-plan.md" % (unit, name), "Status": status}


def report(unit="u", tracker=None, orientation=False, gitignore=False):
    return {"unit": unit, "path": "/h/units/0001-%s/seed.md" % unit, "tracker_skill": tracker,
            "orientation": orientation, "gitignore": gitignore}


def next_commands(text):
    """Return the command of each transition that a printed step names, by its
    label."""
    commands = {}
    for line in text.split("## Next", 1)[-1].splitlines():
        if line.startswith("- "):
            label, _, command = line[2:].partition(": `")
            commands[label] = command.rstrip("`")
    return commands


def argv_of(command):
    """Return the arguments of a printed command, each optional option left
    out."""
    words = shlex.split(command)[2:]
    argv, optional = [], False
    for w in words:
        if w.startswith("["):
            optional = True
        if not optional:
            argv.append("u" if w == "<unit>" else w)
        if w.endswith("]"):
            optional = False
    return argv


# Each row holds a context by name: its RepoState and its run state.
CONTEXTS = {
    "tickets by a skill": (a_repo_state(seed_reports=[report(tracker="kt-tracker")]), {}),
    "tickets as GitHub issues": (
        a_repo_state(seed_reports=[report()], issues="4 in 90 days"), {}),
    "tickets in another tracker": (
        a_repo_state(seed_reports=[report()], ticket_keys="branches AB-<n> 3/5, titles none"), {}),
    "no tracker": (a_repo_state(seed_reports=[report()]), {}),
    "the gitignore commit alone": (a_repo_state(seed_reports=[report(gitignore=True)],
                                                root_agents="Layout, Documentation strategy"),
                                   {}),
    "the orientation alone": (a_repo_state(seed_reports=[report(orientation=True)],
                                           root_agents="Layout, Documentation strategy"), {}),
    "all three of the first plan": (
        a_repo_state(seed_reports=[report(gitignore=True, orientation=True)]), {}),
    "the documentation structure alone": (a_repo_state(seed_reports=[report()]), {}),
    "a run that opened at the seed report": (a_repo_state(seed_reports=[report()]), {}),
    "none of the first plan": (a_repo_state(seed_reports=[report()],
                                            root_agents="Layout, Documentation strategy"), {}),
    "a shared repository without a documentation structure": (
        a_repo_state(seed_reports=[report()], owner="shared"), {}),
    "a run that opened at draft plans": (
        a_repo_state(plans=[plan("a")], seed_reports=[report()]), {"drafts": "yes"}),
    "a handover tool recorded": (
        a_repo_state(seed_reports=[report()], tools={"claude": "tool-h"}), {}),
    "no handover tool recorded": (a_repo_state(seed_reports=[report()]), {}),
}


class StepsTest(unittest.TestCase):
    def test_every_transition_names_a_step_and_its_command_is_taken(self):
        for name, s in step.STEPS.items():
            for t in s.transitions:
                with self.subTest(step=name, transition=t.label):
                    self.assertIn(t.to, list(step.STEPS) + ["open"])
                    argv = argv_of(step.command("s.py", t.to, t.options))
                    self.assertEqual(step.parse_args(argv)[0], t.to)

    def test_each_templates_function_returns_the_templates_of_its_context(self):
        cases = {
            "tickets by a skill": (step.tickets_templates,
                                   ["read-report", "tickets", "tickets-skill", "handing"]),
            "tickets as GitHub issues": (step.tickets_templates,
                                         ["read-report", "tickets", "tickets-github"]),
            "tickets in another tracker": (step.tickets_templates,
                                           ["read-report", "tickets", "tickets-other"]),
            "the gitignore commit alone": (step.answers_templates,
                                           ["answers", "gitignore", "facts"]),
            "the orientation alone": (step.answers_templates,
                                      ["answers", "orientation", "facts"]),
            "all three of the first plan": (
                step.answers_templates,
                ["answers", "gitignore", "orientation", "structure", "facts"]),
            "the documentation structure alone": (step.answers_templates,
                                                  ["answers", "structure", "facts"]),
            "none of the first plan": (step.answers_templates, ["answers", "facts"]),
            "a shared repository without a documentation structure": (
                step.answers_templates, ["answers", "facts"]),
            "a run that opened at draft plans": (step.review_templates,
                                                 ["review-resume", "review"]),
            "a run that opened at the seed report": (step.review_templates, ["review"]),
            "a handover tool recorded": (step.handover_templates,
                                         ["handover", "handover-tool", "handover-here"]),
            "no handover tool recorded": (step.handover_templates,
                                          ["handover", "handover-here"]),
        }
        for name, (templates, expected) in cases.items():
            with self.subTest(name):
                repo_state, run_state = CONTEXTS[name]
                self.assertEqual(templates(repo_state, run_state), expected)


class FirstStepAndFirstEnabledTest(unittest.TestCase):
    def test_each_context_opens_at_its_step(self):
        cases = {
            "a Stop": (Stop("no GitHub origin"), {}, "stop"),
            "nothing at this stage": (a_repo_state(), {}, "stop"),
            "one seed report": (a_repo_state(seed_reports=[report()]), {}, "rules"),
            "two units": (a_repo_state(seed_reports=[report("a"), report("b")]), {}, "unit"),
            "two units, one named": (a_repo_state(seed_reports=[report("a"), report("b")]),
                                     {"unit": "b"}, "rules"),
            "drafts": (a_repo_state(plans=[plan("x")]), {}, "review"),
            "drafts of one unit beside the seed report of another": (
                a_repo_state(plans=[plan("x", unit="a")], seed_reports=[report("b")]), {},
                "unit"),
            # `plan` puts each plan in unit u, which the run state of the next
            # two rows names.
            "plans all approved": (a_repo_state(plans=[plan("x", "approved")]), {"unit": "u"},
                                   "stop"),
            "plans approved and reviewed": (
                a_repo_state(plans=[plan("a", "reviewed"), plan("b", "approved")]),
                {"unit": "u"}, "stop"),
            "a units folder that could not be read": (
                a_repo_state(seed_reports=[report()])._replace(by_label={
                    **a_repo_state().by_label, "plan": ["unknown (/h/units: Permission denied)"]}),
                {}, "stop"),
            "plans all approved with the seed report left": (
                a_repo_state(plans=[plan("x", "approved")], seed_reports=[report()]), {},
                "stop"),
        }
        for name, (repo_state, run_state, expected) in cases.items():
            with self.subTest(name):
                self.assertEqual(step.first_step(repo_state, run_state), expected)

    def test_the_stop_of_an_unread_units_folder_carries_its_reason(self):
        repo_state = a_repo_state()._replace(by_label={
            **a_repo_state().by_label, "plan": ["unknown (/h/units: Permission denied)"]})
        self.assertIn("Permission denied", step.stop_reason(repo_state, {}))

    def test_a_seeded_report_whose_plans_are_all_approved_stops(self):
        # The approval marks the report planned as its last write, so a report
        # that still reads seeded beside approved plans was cut off there.
        seeded = {**report(), "Status": "seeded"}
        repo_state = a_repo_state(plans=[plan("x", "approved")], seed_reports=[seeded])
        reason = step.stop_reason(repo_state, {})
        self.assertIsNotNone(reason)
        self.assertIn(seeded["path"], reason)

    def test_each_command_names_the_first_enabled_step(self):
        repo_state = a_repo_state(seed_reports=[report()])
        texts = step.read_texts(step.STEPS_FOLDER)
        commands = next_commands(
            step.render_step("answer", repo_state, {"unit": "u"}, texts, "s.py"))
        for t in step.STEPS["answer"].transitions:
            with self.subTest(t.label):
                self.assertEqual(argv_of(commands[t.label])[0],
                                 step.first_enabled(t.to, repo_state, {"unit": "u"}))

    def test_each_transition_of_the_questions_and_of_a_resumed_review_leads_to_its_step(self):
        # GitHub issues are in use, so that the guard of the step `tickets`
        # passes and the transition that adds a work item prints it.
        repo_state = a_repo_state(seed_reports=[report()], issues="4 in 90 days")
        texts = step.read_texts(step.STEPS_FOLDER)
        # The expected steps are written by hand, so that a wrong step in the
        # stage's definition fails the test.
        cases = {
            "questions": {
                "nothing is left to ask, and a work item of the unit has no plan yet": "write",
                "nothing is left to ask, and every plan of the unit is checked": "review",
                "an answer changes the shape of a written plan": "write",
                "an answer changes a checked plan and no shape": "check",
                "an answer adds a work item": "tickets",
            },
            "review": {
                "the stage resumed, and a question of the plans waits or no review was sent":
                    "questions",
            },
        }
        for name, transitions in cases.items():
            commands = next_commands(
                step.render_step(name, repo_state, {"unit": "u"}, texts, "s.py"))
            for label, expected in transitions.items():
                with self.subTest(label):
                    self.assertEqual(argv_of(commands[label])[0], expected)

    def test_the_handover_shows_the_plans_and_names_both_forms_of_the_build_script(self):
        repo_state = a_repo_state(plans=[plan("a", "approved")], tools={"claude": "tool-h"})
        texts = step.read_texts(step.STEPS_FOLDER)
        text = step.render_step("handover", repo_state, {"unit": "u"}, texts,
                                "/s/kt-start/../kt-plan/scripts/step.py")
        self.assertIn("- a-plan.md", text)
        # `handover-here.md`, the last template, opens with this heading, so
        # `handover` holds the templates before it.
        handover, here = text.split("## Go on in this session")
        # `tools_entry` writes each recorded tool as `<tool>` (<agent>).
        self.assertIn("`tool-h` (claude)", handover)
        # The handover names the path without `..`, which the permission
        # rules that the installer writes into the agent's settings approve,
        # and the session in this turn runs the build by the path the plan
        # stage ran by.
        self.assertIn('python3 "/s/kt-build/scripts/step.py" open --unit u', handover)
        self.assertIn('python3 "/s/kt-start/../kt-plan/../kt-build/scripts/step.py" open --unit u',
                      here)
        self.assertNotIn("/s/kt-build/scripts/step.py", here)

    def test_each_tracker_evidence_gives_how_tickets_are_made(self):
        cases = {
            "no tracker": (a_repo_state(seed_reports=[report()]), step.NO_TICKETS, "rules"),
            "GitHub issues alone": (a_repo_state(seed_reports=[report()], milestones="1 open"),
                                    step.AS_GITHUB_ISSUES, "tickets"),
            "another tracker's keys beside GitHub issues": (
                a_repo_state(seed_reports=[report()], issues="4 in 90 days",
                             ticket_keys="branches AB-<n> 3/5, titles none"),
                step.IN_ANOTHER_TRACKER, "tickets"),
            "a skill named beside tracker evidence": (
                a_repo_state(seed_reports=[report(tracker="kt-tracker")], issues="4 in 90 days"),
                step.BY_SKILL, "tickets"),
            "a skill with no evidence": (
                a_repo_state(seed_reports=[report(tracker="kt-tracker")]), step.BY_SKILL,
                "tickets"),
            "one key-like name among many, beside GitHub issues": (
                a_repo_state(seed_reports=[report()], issues="40 in 90 days",
                             ticket_keys="branches lodash-<n> 1/30, titles none"),
                step.AS_GITHUB_ISSUES, "tickets"),
            "evidence that reads unknown": (
                a_repo_state(seed_reports=[report()], issues="unknown (gh: timeout)"),
                step.IN_ANOTHER_TRACKER, "tickets"),
        }
        for name, (repo_state, way, first) in cases.items():
            with self.subTest(name):
                self.assertEqual(step.tickets_made_by(repo_state, {}), way)
                self.assertEqual(step.first_enabled("tickets", repo_state, {}), first)


class MainTest(unittest.TestCase):
    # A RepoState that the test built stands for the read of the repository,
    # and the run file lies in a home folder of the test.
    def setUp(self):
        self.root = tempfile.mkdtemp(prefix="kt-plan-")
        self.addCleanup(shutil.rmtree, self.root)
        self.home = os.path.join(self.root, "home")
        os.makedirs(self.home)
        self.repo_state = a_repo_state(seed_reports=[report()], issues="4 in 90 days")

    def call(self, *argv):
        """Run main with argv and return the status, stdout and stderr."""
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            status = step.main(list(argv), cwd=self.root, home=self.home,
                               today=datetime.date(2026, 12, 1),
                               read=lambda cwd, home, today: self.repo_state)
        return status, out.getvalue(), err.getvalue()

    def test_the_printed_commands_of_one_path_lead_to_its_last_step(self):
        # The step `questions` runs twice: after the rules, while no plan is
        # written, and after the check, when every plan is checked.
        path = ["each work item has its ticket",
                "the rules are read, and each conflict is noted for the questions",
                "nothing is left to ask, and a work item of the unit has no plan yet",
                "each plan is written", "each answer is written down", "each plan is checked",
                "nothing is left to ask, and every plan of the unit is checked",
                "the owner answered the review", "the owner approved",
                "the plans are approved and the message is written"]
        # The step `handover` reads the unit folders, where the approval has
        # set the unit's plan to approved.
        units = os.path.join(self.root, "units")
        self.write_plan(os.path.join(units, "0001-u"), "approved")
        self.repo_state = a_repo_state(seed_reports=[report()], issues="4 in 90 days",
                                       units_folder=units)
        status, out, _ = self.call("open")
        for label in path:
            self.assertEqual(status, 0)
            status, out, _ = self.call(*argv_of(next_commands(out)[label]))
        self.assertEqual(status, 0)
        self.assertIn("# %s: %s" % (step.STAGE, step.STEPS["handover"].title), out)
        self.assertNotIn("## Next", out)

    def write_plan(self, folder, status, name="a"):
        """Write the plan name with the status into folder, a unit's folder."""
        os.makedirs(folder, exist_ok=True)
        with open(os.path.join(folder, name + "-plan.md"), "w") as f:
            f.write("Status: %s\nBranch: %s\nBase: main\n" % (status, name))

    def test_a_call_keeps_a_version_of_a_changed_file(self):
        # The seed report in the unit's folder has no kept copy yet, so the
        # first call of the run keeps it in a version folder.
        folder = os.path.join(self.root, "units", "0001-u")
        os.makedirs(folder)
        seed = os.path.join(folder, "seed.md")
        with open(seed, "w") as f:
            f.write("Status: seeded\n")
        self.repo_state = a_repo_state(seed_reports=[{**report(), "path": seed}])
        status, _, err = self.call("open")
        self.assertEqual(status, 0, err)
        self.assertEqual(len(os.listdir(os.path.join(folder, "versions"))), 1)

    def test_the_handover_takes_only_the_plans_of_its_unit(self):
        # A draft plan of another unit lies in that unit's folder beside the
        # folder of the unit u, and the handover lists only the plan of u.
        units = os.path.join(self.root, "units")
        self.write_plan(os.path.join(units, "0001-u"), "approved")
        self.write_plan(os.path.join(units, "0002-other"), "draft", "b")
        self.repo_state = a_repo_state(seed_reports=[report()], units_folder=units)
        self.call("open")
        status, out, err = self.call("handover", "--unit", "u")
        self.assertEqual(status, 0, err)
        self.assertIn("- a-plan.md", out)
        self.assertNotIn("b-plan.md", out)

    def test_the_handover_refuses_plans_that_are_not_approved_on_disk(self):
        # Each row prepares the units folder in one way that the approval
        # may have left it, and the step refuses with a line that names the
        # step approve.
        units = os.path.join(self.root, "units")
        folder = os.path.join(units, "0001-u")
        cases = {
            "a plan still draft": lambda: self.write_plan(folder, "draft"),
            "no plan of the unit": lambda: os.makedirs(folder, exist_ok=True),
            # A file where the units folder should be cannot be listed.
            "a folder that cannot be read": lambda: open(units, "w").close(),
        }
        for name, prepare in cases.items():
            with self.subTest(name):
                shutil.rmtree(units, ignore_errors=True)
                # The row before may have left a file where the folder goes.
                if os.path.isfile(units):
                    os.remove(units)
                prepare()
                self.repo_state = a_repo_state(seed_reports=[report()], units_folder=units)
                self.call("open")
                status, out, err = self.call("handover", "--unit", "u")
                self.assertEqual(status, 2)
                self.assertEqual(out, "")
                # Each refusal ends by naming the step that the session goes
                # back to, as "as the step approve says", whatever its
                # reason.
                self.assertRegex(err, r"\bstep approve\b")

    def test_a_later_call_reads_what_an_earlier_one_reported(self):
        self.repo_state = a_repo_state(seed_reports=[report("a"), report("b")])
        self.call("open", "--unit", "b")
        # The repository changes after `open`, and the later call still
        # prints the unit that `open` recorded.
        self.repo_state = a_repo_state()
        _, out, _ = self.call("approve")
        self.assertIn("/h/units/0001-b/seed.md", out)

    def test_a_run_without_a_unit_refuses_a_later_step(self):
        self.repo_state = a_repo_state(seed_reports=[report("a"), report("b")])
        self.call("open")
        status, out, err = self.call("rules")
        self.assertEqual(status, 2)
        self.assertEqual(out, "")
        self.assertIn("open --unit", err)

    def test_a_stop_of_a_unit_writes_no_run_file(self):
        self.repo_state = a_repo_state(plans=[plan("x", "approved")], seed_reports=[report()])
        self.call("open")
        status, _, err = self.call("write", "--unit", "u")
        self.assertEqual(status, 2)
        self.assertIn("open", err)

    def test_a_stop_ends_the_run_of_an_earlier_open(self):
        self.call("open")
        self.repo_state = Stop("no GitHub origin")
        self.call("open")
        status, _, err = self.call("write", "--unit", "u")
        self.assertEqual(status, 2)
        self.assertIn("open", err)

    def test_the_stop_text_quotes_the_label_of_a_failed_read(self):
        # The read fails with the stage's own `failure`, so the line that the
        # stop prints holds the label of `FAILURE`.
        self.repo_state = Stop(failure("boom"))
        _, out, _ = self.call("open")
        self.assertIn("%s: unknown (boom)" % FAILURE, out)
        # The text of `steps/stop.md` quotes the label in backticks, to tell
        # the owner which reasons mean a failed read. This form is in the
        # stop text and not in the reason line, so it checks that the text
        # and `FAILURE` name the same label.
        self.assertIn("`%s:" % FAILURE, out)

    def test_a_run_file_of_the_earlier_version_names_open(self):
        # The file holds what `open` wrote under the keys `state` and `facts`,
        # which a run file of another version of the script holds. On the run
        # file as `open` wrote it, the same call prints its step and exits 0,
        # so the exit status 2 of this test comes from the keys alone.
        self.call("open", "--unit", "u")
        path = step.run_path(step.checkout_top(self.root), self.home)
        with open(path) as f:
            run = json.load(f)
        with open(path, "w") as f:
            json.dump({"state": run["repo_state"], "facts": run["run_state"]}, f)
        status, _, err = self.call("rules", "--unit", "u")
        self.assertEqual((status, len(err.splitlines())), (2, 1))
        self.assertIn("open", err)

    def test_a_review_after_a_redirect_reads_no_answer_first(self):
        resume = step.read_texts(step.STEPS_FOLDER)["review-resume"].splitlines()[0]
        self.repo_state = a_repo_state(plans=[plan("a")], seed_reports=[report()])
        _, out, _ = self.call("open")
        # The first line of the template holds the unit's placeholder, so only
        # the text before it is compared.
        self.assertIn(resume.split("{{")[0], out)
        _, out, _ = self.call("review", "--unit", "u")
        self.assertNotIn(resume.split("{{")[0], out)

    def test_a_call_for_another_unit_is_refused(self):
        self.call("open")
        status, _, err = self.call("write", "--unit", "other")
        self.assertEqual(status, 2)
        self.assertIn("open", err)

    def test_a_call_without_open_names_open(self):
        status, out, err = self.call("write", "--unit", "u")
        self.assertEqual(status, 2)
        self.assertIn("open", err)
        self.assertEqual(out, "")

    def test_an_unwritable_run_file_gives_one_line(self):
        # The home folder is a file, so the folder of the run files cannot
        # be made.
        shutil.rmtree(self.home)
        open(self.home, "w").close()
        status, out, err = self.call("open")
        self.assertEqual(status, 2)
        self.assertEqual(out, "")
        self.assertEqual(len(err.splitlines()), 1)

    def test_the_frame_prints_above_the_first_step_and_not_above_a_stop(self):
        frame = step.read_texts(step.STEPS_FOLDER)["frame"].splitlines()[0]
        _, out, _ = self.call("open")
        self.assertTrue(out.startswith(frame))
        _, out, _ = self.call("write", "--unit", "u")
        self.assertNotIn(frame, out)
        self.repo_state = Stop("no GitHub origin")
        _, out, _ = self.call("open")
        self.assertNotIn(frame, out)


if __name__ == "__main__":
    unittest.main()
