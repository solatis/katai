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
from unittest import mock

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import step  # noqa: E402
from repo_state import FAILURE, Note, RepoState, Stop, failure  # noqa: E402

NOTE = Note("/r/.katai/AGENTS.md", "a note\n", "yes", "/r/.claude/AGENTS.md", None)


# The model lines of the scouts' roles, as `role_models` writes them.
MODEL_LINES = {"explore": "model: explore -- claude haiku", "trace": "model: trace -- claude sonnet"}


def a_repo_state(note=NOTE, milestones="0 open", plans=(), seed_reports=(), branches=(),
                 pulls=(), tracked="0", sync="0 0", unset=None, tools=None,
                 units_folder="/h/units", waiting=()):
    """Return a RepoState with the values that the steps decide on, and
    others as the read gives them.
    waiting holds the units whose record reads `Status: waiting`, and None
    stands for a units folder that could not be read."""
    by_label = {"checkout": ["/r (main)"], "github": ["owner/repo"], "owner": ["own"],
                "units": [units_folder], "milestones": [milestones],
                "tracked changes": [tracked], "base vs origin": [sync], "merge style": ["squash"]}
    return RepoState(by_label, list(plans), list(seed_reports), list(branches), list(pulls), note,
                     dict(MODEL_LINES), dict(unset or {}), dict(tools or {}),
                     None if waiting is None else list(waiting))


# The Work items section of a seed report, as the step `report` asks for it.
WORK_ITEMS = ("# Work items\n\n1. Retry uploads   (new)\n     slug: retry   branch: retry   base: main\n\n")


def plan(name, status="approved", branch=None, base="main", unit="u", ticket="none"):
    return {"unit": unit, "file": name + "-plan.md", "path": "/h/units/0001-%s/%s-plan.md"
            % (unit, name), "Status": status, "Ticket": ticket, "Branch": branch or name,
            "Base": base}


def report(unit, work_items=()):
    """Return a seed report as the RepoState holds it."""
    return {"unit": unit, "work_items": list(work_items)}


def branch(name, state="no pull request", number=None, commits=0, worktree=None):
    return {"name": name, "state": state, "number": number, "worktree": worktree,
            "commits": commits, "local": True}


def pull(number, head):
    return {"number": number, "head": head, "base": "main", "sha": "abc", "checks": "SUCCESS",
            "merge": "CLEAN", "review": "none", "threads": 0, "comments": 0}


# Each row holds a context by name: its RepoState and its run state.
CONTEXTS = {
    "a note that git ignores": (a_repo_state(), {}),
    "a note that git does not ignore": (a_repo_state(note=NOTE._replace(excluded="no")), {}),
    "a note at the earlier place": (
        a_repo_state(note=NOTE._replace(text=None, earlier_text="old\n")), {}),
    "no note": (a_repo_state(note=NOTE._replace(text=None)), {}),
    "tickets reported": (a_repo_state(), {"unit_kind": "tickets"}),
    "a description reported": (a_repo_state(), {"unit_kind": "description"}),
    "an open milestone": (a_repo_state(milestones="1 open"), {}),
    "an open milestone, and existing tickets reported": (
        a_repo_state(milestones="1 open"), {"source": "tickets"}),
    "candidates cut from goals": (a_repo_state(milestones="1 open"), {"unit_kind": "candidates"}),
    "a note at the earlier place, moved already": (
        a_repo_state(note=NOTE._replace(text=None, earlier_text="old\n")), {"note_moved": "yes"}),
    "no open milestone": (a_repo_state(), {}),
    "a role without a model": (a_repo_state(unset={"pi": ["explore", "trace"]}), {}),
    "a handover tool recorded": (a_repo_state(tools={"claude": "tool-h"}), {}),
}


class StepsTest(unittest.TestCase):
    def test_every_transition_names_a_step_and_its_command_is_taken(self):
        for name, s in step.STEPS.items():
            for t in s.transitions:
                with self.subTest(step=name, transition=t.label):
                    # `open` is no step of STEPS, and the step `models` leads
                    # back to it.
                    self.assertIn(t.to, {"open", *step.STEPS})
                    argv = argv_of(step.command("s.py", t.to, t.options), unit="x")
                    self.assertEqual(step.parse_args(argv)[0], t.to)

    def test_each_templates_function_returns_the_templates_of_its_context(self):
        cases = {
            ("project_templates", "a note that git ignores"):
                ["project", "asked-once", "how-to-ask", "names", "branches-and-commits",
                 "tracker"],
            ("project_templates", "a note that git does not ignore"):
                ["project", "project-exclude", "asked-once", "how-to-ask", "names",
                 "branches-and-commits", "tracker"],
            ("context_templates", "tickets reported"): ["context-tickets", "context", "tracker"],
            ("context_templates", "a description reported"): ["context", "tracker"],
            ("context_templates", "a note at the earlier place"):
                ["move-note", "context", "tracker"],
            ("candidates_templates", "an open milestone"):
                ["candidates", "candidates-milestones", "tracker"],
            ("candidates_templates", "no open milestone"):
                ["candidates", "candidates-tickets", "tracker"],
            ("candidates_templates", "a note at the earlier place"):
                ["move-note", "candidates", "candidates-tickets", "tracker"],
            ("triage_templates", "candidates cut from goals"): ["check-and-cut"],
            ("triage_templates", "an open milestone"): ["triage"],
            ("candidates_templates", "an open milestone, and existing tickets reported"):
                ["candidates", "candidates-tickets", "tracker"],
            ("context_templates", "a note at the earlier place, moved already"):
                ["context", "tracker"],
        }
        for (function, name), expected in cases.items():
            with self.subTest(function=function, context=name):
                self.assertEqual(getattr(step, function)(*CONTEXTS[name]), expected)

    def test_a_step_that_only_reports_holds_no_move_of_the_note(self):
        s, run_state = CONTEXTS["a note at the earlier place"]
        for name in ("argument", "resume"):
            with self.subTest(name):
                self.assertNotIn("move-note", step.STEPS[name].templates(s, run_state))

    def test_a_call_that_no_step_prints_is_refused(self):
        cases = {
            "a step that STEPS does not hold": ["plan"],
            "an option that no transition leading to the step carries": ["shape", "--unit", "x"],
            "a kind of unit outside its cases": ["context", "--unit-kind", "bugs"],
            "an option without a value": ["challenge", "--unit"],
            "a step that only open prints": ["stop"],
        }
        for name, argv in cases.items():
            with self.subTest(name):
                with self.assertRaises(step.StepError):
                    step.parse_args(argv)


class FirstStepTest(unittest.TestCase):
    def test_each_context_opens_with_its_step(self):
        cases = {
            "a Stop": (Stop("no GitHub origin"), {}, "stop"),
            "no note": (CONTEXTS["no note"][0], {}, "project"),
            "a note in place": (a_repo_state(), {}, "argument"),
            "a note at the earlier place": (CONTEXTS["a note at the earlier place"][0], {},
                                            "argument"),
            "no note, opened by kt-start-next": (CONTEXTS["no note"][0], {"next": "yes"},
                                                 "project"),
            "a note in place, opened by kt-start-next": (a_repo_state(), {"next": "yes"},
                                                         "candidates"),
            "a note at the earlier place, opened by kt-start-next": (
                CONTEXTS["a note at the earlier place"][0], {"next": "yes"}, "candidates"),
            "a role without a model": (a_repo_state(unset={"pi": ["explore"]}), {}, "models"),
            "a role without a model and no note": (
                CONTEXTS["no note"][0]._replace(roles_without_model={"pi": ["explore"]}), {},
                "models"),
        }
        for name, (s, run_state, expected) in cases.items():
            with self.subTest(name):
                self.assertEqual(step.first_step(s, run_state), expected)


class StageOfTest(unittest.TestCase):
    def test_each_row_of_the_table_gives_its_stage_and_command(self):
        cases = {
            "a draft plan": (plan("a", status="draft"), [], [], "plan, review not approved"),
            "an approved plan without a branch": (plan("a"), [], [], "build waits"),
            "a branch with commits and no pull request": (
                plan("a"), [branch("a", commits=2)], [], "build, partly landed"),
            "an open pull request": (
                plan("a"), [branch("a", "open", 5, 2)], [pull(5, "a")],
                "build, checks and review"),
            "a merged pull request and the plan still present": (
                plan("a"), [branch("a", "merged", 5, 2)], [], "merged outside the stages"),
            "a merged pull request whose branch is gone from the clone": (
                plan("a"), [{**branch("a", "merged", 5, None), "local": False}], [],
                "merged outside the stages"),
            "an open pull request of a reviewed plan": (
                plan("a", status="reviewed"), [branch("a", "open", number=5, commits=2)], [pull(5, "a")],
                "merge, the build review approved"),
            # The merged pull request is tested before the status, because
            # the merge of a reviewed plan's pull request outside the stages
            # leaves its plan behind.
            "a merged pull request of a reviewed plan": (
                plan("a", status="reviewed"), [branch("a", "merged", number=5, commits=2)], [],
                "merged outside the stages"),
            "an open pull request of a reviewed plan whose head ended red": (
                plan("a", status="reviewed"), [branch("a", "open", number=5, commits=2)],
                [{**pull(5, "a"), "checks": "FAILURE"}], "build, checks and review"),
            # The merge, typed with the ticket, takes the plan into its run and
            # stops it, because it has no open pull request.
            "a closed pull request of a reviewed plan": (
                plan("a", status="reviewed"), [branch("a", "closed", number=5, commits=2)], [],
                "merge, the build review approved"),
        }
        for name, (p, branches, pulls, expected) in cases.items():
            with self.subTest(name):
                self.assertEqual(step.stage_of(p, branches, pulls, [])[0], expected)

    def test_the_command_names_the_ticket_or_the_slug(self):
        cases = {
            "a ticket on the Ticket line": (plan("a", ticket="#12 existing"), "kt-build #12"),
            "no ticket": (plan("a"), "kt-build a"),
        }
        for name, (p, expected) in cases.items():
            with self.subTest(name):
                self.assertEqual(step.stage_of(p, [], [], [])[1], expected)

    def test_an_open_pull_request_names_the_stage_its_status_waits_for(self):
        # Each row holds the plan, its pull request's checks, the units whose
        # record waits, and the command. The unit of the plans is u, which
        # `plan` gives each plan.
        cases = {"a reviewed plan": (plan("a", status="reviewed"), "SUCCESS", [], "kt-merge a"),
                 "an approved plan": (plan("a"), "SUCCESS", [], "kt-build a"),
                 "a reviewed plan of a waiting unit": (
                     plan("a", status="reviewed"), "SUCCESS", ["u"], "kt-postmortem u"),
                 "a reviewed plan of another waiting unit": (
                     plan("a", status="reviewed"), "SUCCESS", ["w"], "kt-merge a"),
                 "a red head of a waiting unit": (
                     plan("a", status="reviewed"), "FAILURE", ["u"], "kt-build a"),
                 # None stands for a units folder that could not be read.
                 "a reviewed plan and an unread units folder": (
                     plan("a", status="reviewed"), "SUCCESS", None, "kt-postmortem u once the "
                     "units folder can be read")}
        for name, (p, checks, waiting, expected) in cases.items():
            with self.subTest(name):
                command = step.stage_of(p, [branch("a", "open", number=5, commits=2)],
                                        [{**pull(5, "a"), "checks": checks}], waiting)[1]
                # The command names the stage's skill first, with the ticket,
                # the slug or the unit, and may add what the stage resumes at.
                self.assertEqual(command.split(",")[0], expected)

    def test_a_list_that_could_not_be_read_gives_an_unknown_stage(self):
        self.assertTrue(step.stage_of(plan("a"), None, [], [])[0].startswith("unknown"))


class InFlightAndLeftoversTest(unittest.TestCase):
    def test_each_row_is_in_flight_a_leftover_or_neither(self):
        a = plan("a", unit="u")
        # Each row holds the RepoState's lists, the names in flight and the
        # leftovers.
        cases = {
            "a seed report of a unit with a plan": (
                {"plans": [a], "seed_reports": [report("u")]}, ["a-plan.md"], []),
            "a seed report of a unit without a plan": (
                {"seed_reports": [report("v")]}, ["seed report of v"], []),
            "a pull request that a plan names": (
                {"plans": [a], "pulls": [pull(3, "a")]}, ["a-plan.md"], []),
            "a pull request that no plan names": (
                {"pulls": [pull(4, "other")]}, ["pull request #4 (other)"], []),
            "a rules- branch with an open pull request": (
                {"branches": [branch("rules-x", "open", 7)], "pulls": [pull(7, "rules-x")]},
                ["pull request #7 (rules-x)"], []),
            "a rules- branch whose pull request merged": (
                {"branches": [branch("rules-y", "merged", 8)]}, [],
                ["branch merged: 1 (rules-y #8)"]),
            "a closed branch": (
                {"branches": [branch("old", "closed", 9)]}, [], ["branch closed: 1 (old #9)"]),
            # The unit w waits for its postmortem and has no plan left, as
            # after a typed `kt-merge`, while the unit u still has its plan.
            "a waiting unit without a plan": (
                {"plans": [a], "waiting": ["u", "w"]}, ["a-plan.md", "unit w"], []),
            # An unread units folder may hide units that wait for their
            # postmortem, so the list has one entry that leaves them to the
            # owner.
            "an unread units folder": ({"waiting": None}, ["waiting records"], []),
        }
        for name, (lists, in_flight, leftovers) in cases.items():
            with self.subTest(name):
                s = a_repo_state(**lists)
                self.assertEqual([e[0] for e in step.in_flight(s)], in_flight)
                self.assertEqual(step.leftovers(s), leftovers)

    def test_the_slugs_in_flight_hold_units_work_items_and_plans(self):
        # The work item retry has only a seed report, so no plan or branch holds
        # its slug yet.
        s = a_repo_state(seed_reports=[report("x", ["retry"])], plans=[plan("a-x", unit="a")],
                    waiting=["w"])
        self.assertEqual(step.slugs_in_flight(s), ["a", "a-x", "retry", "w", "x"])

    def test_untracked_files_are_no_leftover_and_tracked_changes_are(self):
        s = a_repo_state(tracked="2")
        s.by_label["untracked"] = ["5"]
        self.assertEqual(step.leftovers(s), ["tracked changes: 2"])


class InvokedPathTest(unittest.TestCase):
    def test_the_path_keeps_the_form_it_was_run_by(self):
        through = os.path.join(step.SKILL, "..", "kt-start-next", "..", "kt-start", "scripts",
                               "step.py")
        cases = {
            "a path through the folder of kt-start-next": (through, through),
            "another program, as under a test": ("/usr/bin/unittest",
                                                 os.path.abspath(step.__file__)),
        }
        for name, (argv0, expected) in cases.items():
            with self.subTest(name):
                self.assertEqual(step.invoked_path(argv0), expected)


class PrintedTest(unittest.TestCase):
    def test_the_frame_prints_above_the_first_step_of_a_run_that_seeds_or_reports(self):
        texts = {**step.read_texts(step.STEPS_FOLDER), "frame": "FRAME {{github}}"}
        # Each row holds the call, the RepoState, and whether the frame prints.
        cases = {
            "the first step of a run": ("open", a_repo_state(), True),
            "a later step": ("shape", a_repo_state(), False),
            "a stop": ("open", Stop("no GitHub origin"), False),
            "a first start, which seeds the project": ("open", CONTEXTS["no note"][0], False),
        }
        for name, (call, s, framed) in cases.items():
            with self.subTest(name):
                text = step.printed(call, s, {}, texts, "s.py")
                self.assertEqual(text.startswith("FRAME owner/repo"), framed)


class StepTextsTest(unittest.TestCase):
    def setUp(self):
        self.texts = step.read_texts(step.STEPS_FOLDER)

    # The step `handover` reads the Work items section of the seed report, which
    # no context writes, so the read returns the section of WORK_ITEMS.
    @mock.patch.object(step, "written_work_items", lambda path: WORK_ITEMS)
    def test_every_step_fills_in_every_context(self):
        for name in step.STEPS:
            contexts = ({"a Stop": (Stop("no GitHub origin"), {})} if name == "stop"
                        else CONTEXTS)
            for context_name, (s, run_state) in contexts.items():
                with self.subTest(step=name, context=context_name):
                    text = step.render_step(name, s, run_state, self.texts, "s.py")
                    self.assertNotIn("{{", text)

    def test_the_scouts_step_names_the_model_line_of_each_role(self):
        text = step.render_step("scouts", a_repo_state(), {}, self.texts, "s.py")
        for line in MODEL_LINES.values():
            with self.subTest(line):
                self.assertIn(line, text)
        # Each row of the table of the scouts holds the question, the scout,
        # the answer and the role, and the role is the last column.
        roles = {"kt-locator": "explore", "kt-tracer": "trace", "kt-sweeper": "trace"}
        for scout, role in roles.items():
            with self.subTest(scout):
                self.assertRegex(text, r"\| `%s` +\|[^|\n]+\| %s +\|" % (scout, role))

    def test_every_file_of_steps_is_a_template_of_some_step(self):
        used = {"frame"} | {t for name, st in step.STEPS.items() if name != "stop"
                            for s, run_state in CONTEXTS.values()
                            for t in st.templates(s, run_state)}
        used |= set(step.STEPS["stop"].templates(Stop("x"), {}))
        self.assertEqual(set(self.texts), used)

    def test_no_text_names_a_plugin_skill_or_a_path_variable(self):
        for name, text in self.texts.items():
            with self.subTest(name):
                self.assertNotIn("kt:", text)
                self.assertNotIn("${", text)
                self.assertNotIn("{{skill_dir}}", text)


def next_commands(text):
    """Return the command of each transition a printed step names, by its label."""
    commands = {}
    for line in text.splitlines():
        if line.startswith("- ") and ": `python3 " in line:
            label, _, command = line[2:].partition(": `")
            commands[label] = command.rstrip("`")
    return commands


def argv_of(command, unit="u"):
    """Return the arguments of a printed command, with the unit filled in and
    each optional option left out."""
    words = shlex.split(command)[2:]
    argv, optional = [], False
    for w in words:
        if w.startswith("["):
            optional = True
        if not optional:
            argv.append(unit if w == "<unit>" else w)
        if w.endswith("]"):
            optional = False
    return argv


class MainTest(unittest.TestCase):
    # A RepoState that the test built stands for the read of the repository,
    # and the run file lies in a home folder of the test.
    def setUp(self):
        self.root = tempfile.mkdtemp(prefix="kt-start-")
        self.addCleanup(shutil.rmtree, self.root)
        self.home = os.path.join(self.root, "home")
        os.makedirs(self.home)
        self.units = os.path.join(self.home, "units")
        self.repo_state = a_repo_state(units_folder=self.units)

    def call(self, *argv):
        """Run main with argv and return the status, stdout and stderr."""
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            status = step.main(list(argv), cwd=self.root, home=self.home,
                               today=datetime.date(2026, 12, 1),
                               read=lambda cwd, home, today: self.repo_state)
        return status, out.getvalue(), err.getvalue()

    def test_a_call_uses_the_run_state_it_was_given(self):
        tickets = step.read_texts(step.STEPS_FOLDER)["context-tickets"].splitlines()[0]
        self.call("open")
        _, out, _ = self.call("context", "--unit-kind", "tickets")
        self.assertIn(tickets, out)
        _, out, _ = self.call("context", "--unit-kind", "description")
        self.assertNotIn(tickets, out)

    def test_a_later_call_reads_what_an_earlier_one_reported(self):
        self.call("open")
        self.call("challenge", "--unit", "upload-retries")
        _, out, _ = self.call("report")
        self.assertIn(os.path.join(self.units, "0001-upload-retries", "seed.md"), out)

    def test_a_resumed_report_writes_into_the_folder_it_claimed(self):
        self.call("open")
        self.call("challenge", "--unit", "a")
        self.call("report")
        _, out, _ = self.call("report")
        self.assertEqual(os.listdir(self.units), ["0001-a"])
        self.assertEqual(self.run_state_of_run()["unit_folder"],
                         os.path.join(self.units, "0001-a"))
        self.assertIn(os.path.join(self.units, "0001-a", "seed.md"), out)

    def test_a_call_keeps_a_version_of_a_changed_file(self):
        # Every call keeps a version of each file that differs from its
        # latest copy, or has none.
        #
        # 1. The first call of `report` keeps nothing, because the run has
        #    no folder yet when it keeps, and then claims an empty folder.
        # 2. The session writes `seed.md`, which has no copy yet.
        # 3. The next call makes one version folder that holds it.

        # 1. claim the folder
        self.call("open")
        self.call("challenge", "--unit", "a")
        self.call("report")
        versions = os.path.join(self.units, "0001-a", "versions")
        self.assertFalse(os.path.exists(versions))
        # 2. write the report
        self.write_report()
        # 3. call again
        status, _, err = self.call("report")
        self.assertEqual(status, 0, err)
        self.assertEqual(os.listdir(versions), ["0001-%s-report" % step.STAGE])

    def test_a_reshape_after_the_report_renames_the_claimed_folder(self):
        # 1. The run claims `0001-old` and writes the report there.
        # 2. A reshape gives the unit the slug `new`.
        # 3. The report renames the folder to `0001-new`.

        # 1. claim and write
        self.call("open")
        self.call("challenge", "--unit", "old")
        self.call("report")
        self.write_report()
        # 2. reshape
        self.call("shape")
        self.call("challenge", "--unit", "new")
        # 3. report again
        _, out, _ = self.call("report")
        self.assertEqual(os.listdir(self.units), ["0001-new"])
        self.assertIn(os.path.join(self.units, "0001-new", "seed.md"), out)
        # The report written under the old slug moved with the folder, and so
        # did `versions/`, where the call `shape` kept the report. What a
        # version holds is the subject of the test above.
        self.assertEqual(sorted(os.listdir(os.path.join(self.units, "0001-new"))),
                         ["seed.md", "versions"])

    def test_a_claim_past_the_last_number_fails(self):
        units = os.path.join(self.root, "full")
        os.makedirs(os.path.join(units, "9999-a"))
        with self.assertRaises(OSError):
            step.claim_unit_folder(units, "b")
        self.assertEqual(os.listdir(units), ["9999-a"])

    def test_two_claims_that_gave_up_one_number_try_two_numbers(self):
        names = ["0004-x", "0005-a", "0005-b"]
        self.assertEqual(step.number_after_giving_up(names, "0005-a"), 6)
        self.assertEqual(step.number_after_giving_up(names, "0005-b"), 7)

    def test_a_run_whose_rename_was_not_recorded_finds_the_renamed_folder(self):
        os.makedirs(os.path.join(self.units, "0001-new"))
        run_state = {"unit": "new", "unit_folder": os.path.join(self.units, "0001-old")}
        self.assertEqual(step.claim_or_rename_unit_folder(self.units, run_state),
                         os.path.join(self.units, "0001-new"))

    def test_a_folder_shares_its_number_only_with_another_unit_folder(self):
        # Each row holds the names of the units folder, the name of the
        # folder a claim created and whether another folder has its number.
        rows = {"alone": (["0004-x", "0005-a"], "0005-a", False),
                "another slug": (["0005-b", "0005-a"], "0005-a", True),
                "no unit folder": (["0005", "0005-a"], "0005-a", False)}
        for name, (names, claimed, expected) in rows.items():
            with self.subTest(name):
                self.assertEqual(step.shares_number(names, claimed), expected)

    def test_a_claim_takes_the_next_free_number(self):
        # Each row holds the folders already in the units folder, None for
        # no units folder, the slug of the new unit and its folder.
        rows = {"no units folder": (None, "a", "0001-a"),
                "beside a finished unit": (["0003-a"], "a", "0004-a")}
        for name, (existing, unit, expected) in rows.items():
            with self.subTest(name):
                units = os.path.join(self.root, name)
                for folder in existing or []:
                    os.makedirs(os.path.join(units, folder, "x"))
                path = step.claim_unit_folder(units, unit)
                self.assertEqual(path, os.path.join(units, expected))
                self.assertEqual(sorted(os.listdir(units)), sorted((existing or []) + [expected]))
                # The finished unit's folder keeps the entry it held.
                for folder in existing or []:
                    self.assertEqual(os.listdir(os.path.join(units, folder)), ["x"])

    def test_the_printed_commands_of_one_path_lead_to_the_handover(self):
        # The path of a description: the argument, the context, the shape,
        # the challenge round, the report and the handover, which reads the
        # report from the unit's folder.
        path = ["the argument describes new work", "the context of the unit is loaded",
                "each work item is shaped, and the unit has its slug",
                "the choices are settled"]
        status, out, _ = self.call("open")
        for label in path:
            self.assertEqual(status, 0)
            status, out, _ = self.call(*argv_of(next_commands(out)[label]))
        self.assertEqual(status, 0)
        self.assertIn("# %s: %s" % (step.STAGE, step.STEPS["report"].title), out)
        self.write_report()
        status, out, err = self.call(*argv_of(next_commands(out)["the report and the note are written"],
                                             unit=self.run_state_of_run()["unit"]))
        self.assertEqual(status, 0, err)
        self.assertIn("# %s: %s" % (step.STAGE, step.STEPS["handover"].title), out)
        self.assertNotIn("## Next", out)

    def run_state_of_run(self):
        """Return the run state that the run file of this checkout holds."""
        with open(step.run_path(self.root, self.home)) as f:
            return json.load(f)["run_state"]

    def write_report(self, work_items=WORK_ITEMS):
        """Write the seed report into the unit's folder that the run claimed."""
        with open(os.path.join(self.run_state_of_run()["unit_folder"], "seed.md"), "w") as f:
            f.write("# Where\n\ninvoked: none\n\n# Brief\n\nB.\n\n%s# Decisions\n\nnone\n"
                    % work_items)

    def test_the_handover_shows_the_work_items_and_names_the_resolved_plan_script(self):
        # Each row holds the handover tools that the install recorded, and
        # whether the step prints the handover.
        cases = {"a tool recorded": ({"claude": "tool-h"}, True), "no tool": ({}, False)}
        for name, (tools, handed) in cases.items():
            with self.subTest(name):
                self.repo_state = a_repo_state(tools=tools, units_folder=self.units)
                self.call("open")
                self.call("challenge", "--unit", "u")
                self.call("report")
                self.write_report()
                status, out, err = self.call("handover", "--unit", "u")
                self.assertEqual(status, 0, err)
                self.assertIn("1. Retry uploads", out)
                self.assertEqual("`tool-h` (claude)" in out, handed)
                self.assertEqual("NEXT -- you MUST do this now" in out, handed)
                # The command of the session that goes on runs the plan
                # script by the path the seed ran by.
                self.assertIn('open --unit u', out)
                if handed:
                    resolved = os.path.normpath(step.plan_script(step.invoked_path(sys.argv[0])))
                    self.assertIn('python3 "%s" open --unit u' % resolved, out)
                    self.assertNotIn("/../", resolved)

    def test_a_handover_without_a_written_report_names_the_step_report(self):
        self.call("open")
        self.call("challenge", "--unit", "u")
        self.call("report")
        status, out, err = self.call("handover", "--unit", "u")
        self.assertEqual(status, 2)
        self.assertIn("report", err)
        self.assertEqual(out, "")
        self.write_report(work_items="")
        status, _, err = self.call("handover", "--unit", "u")
        self.assertEqual(status, 2)
        self.assertIn("# Work items", err)

    def test_a_call_without_open_names_open(self):
        status, out, err = self.call("shape")
        self.assertEqual(status, 2)
        self.assertIn("open", err)
        self.assertEqual(out, "")

    def test_a_call_for_another_unit_is_refused(self):
        self.call("open")
        self.call("challenge", "--unit", "a")
        status, _, err = self.call("challenge", "--unit", "b")
        self.assertEqual(status, 2)
        self.assertIn("open", err)

    def test_the_move_of_the_note_prints_once_in_a_run(self):
        move = step.read_texts(step.STEPS_FOLDER)["move-note"].splitlines()[0]
        self.repo_state = CONTEXTS["a note at the earlier place"][0]
        _, out, _ = self.call("open", "--next", "yes")
        self.assertIn(move, out)
        for argv in (["triage"], ["ask"], ["context", "--unit-kind", "tickets"]):
            _, out, _ = self.call(*argv)
            self.assertNotIn(move, out)

    def test_the_challenge_after_a_reshape_takes_a_new_slug(self):
        self.call("open")
        self.call("challenge", "--unit", "a")
        self.call("shape")
        status, out, _ = self.call("challenge", "--unit", "b")
        self.assertEqual(status, 0)
        _, out, _ = self.call("report")
        self.assertIn(os.path.join(self.units, "0001-b", "seed.md"), out)

    def test_a_stop_ends_the_run_of_an_earlier_open(self):
        self.call("open")
        self.repo_state = Stop("no GitHub origin")
        self.call("open")
        status, _, err = self.call("shape")
        self.assertEqual(status, 2)
        self.assertIn("open", err)

    def test_a_run_file_of_another_version_is_one_line(self):
        cases = {
            "a repository state that lacks fields":
                lambda run: {"repo_state": {"by_label": {}}},
            # The file of the earlier version holds what `open` wrote, under
            # the keys `state` and `facts`.
            "the earlier version":
                lambda run: {"state": run["repo_state"], "facts": run["run_state"]},
        }
        for name, rewrite in cases.items():
            with self.subTest(name):
                self.call("open")
                path = step.run_path(self.root, self.home)
                with open(path) as f:
                    run = json.load(f)
                with open(path, "w") as f:
                    json.dump(rewrite(run), f)
                # On the run file as `open` wrote it, the same call prints
                # its step and exits 0, so the exit status 2 here comes from
                # the keys alone.
                status, _, err = self.call("shape")
                self.assertEqual(status, 2)
                self.assertEqual(len(err.splitlines()), 1)
                self.assertIn("open", err)

    def test_the_stop_text_quotes_the_label_of_a_failed_read(self):
        self.repo_state = Stop(failure("boom"))
        _, out, _ = self.call("open")
        # `failure("boom")` returns the line "<FAILURE>: unknown (boom)": the
        # label FAILURE, then `unknown_value`, which writes every value that
        # the read could not get as `unknown (<reason>)`.
        self.assertIn("%s: unknown (boom)" % FAILURE, out)
        self.assertIn("`%s:" % FAILURE, out)

    def test_an_unwritable_run_file_is_one_line(self):
        # The home folder is a file, so the folder of the run files cannot
        # be made.
        shutil.rmtree(self.home)
        open(self.home, "w").close()
        status, out, err = self.call("open")
        self.assertEqual(status, 2)
        self.assertEqual(out, "")
        self.assertEqual(len(err.splitlines()), 1)


if __name__ == "__main__":
    unittest.main()
