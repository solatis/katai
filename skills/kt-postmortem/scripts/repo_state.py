#!/usr/bin/env python3
"""Read the repository state of the postmortem stage of katai, for the step
script of `kt-postmortem`.

The postmortem stage is the part of katai's workflow, opened by the skill
`kt-postmortem`, that records the lessons of a reviewed unit of work. The
repository state is what the stage acts on: values from git, from GitHub
through `gh`, from the install's manifest and from the repository's units
folder. The units folder lies outside every checkout and holds one folder per
unit of work, with the unit's plans and the record of its postmortem.
`repo_state_or_stop` returns it as a RepoState, or a Stop where the stage
cannot run here: a folder in no git checkout, a checkout whose top folder is
the home folder, as where git keeps the whole home folder and every project
below it, a bare main checkout, an origin on no GitHub host, or a failure of
the read itself. The read changes no file and writes nothing to git. It
keeps the text that GitHub returns, such as branch names, as data that it
never runs. The RepoState keeps the labelled values in `by_label`, a map
from each label, such as `github`, to the list of the values under it. A
value that the read cannot get reads `unknown (<reason>)`. The lists and
maps of the read, such as the waiting units, are fields of their own.
"""

import json
import os
import re
import signal
import subprocess
import sys
from collections import namedtuple

SCRIPTS = os.path.dirname(os.path.abspath(__file__))
# The skill of the standards, beside this one by the same relative path in
# the clone and in an install. The step script and the task script import it
# from here, and the read imports `handover_tools` from its scripts folder.
STANDARDS = os.path.join(os.path.dirname(os.path.dirname(SCRIPTS)), "kt-standards")
sys.path.insert(0, os.path.join(STANDARDS, "scripts"))
import handover_tools  # noqa: E402

# The lines a stage stops on.
NO_REPOSITORY = "no repository of its own"
BARE_MAIN = "no main checkout (bare)"
NO_GITHUB = "no GitHub origin"
# The label of the reason a stage stops on when the read itself fails. The
# step `stop` prints the line `repository state: unknown (<reason>)`.
FAILURE = "repository state"
# One call of git or GitHub may take this long, and a call that takes longer
# is cut off and its value is unknown.
CALL_SECONDS = 20
# katai's state folder below the home folder, which the path stands in once
# in this skill. `state_dir` builds a repository's folder on it, and the step
# script builds the folder of its run files on it. A run file is where `open`
# keeps what it read for the later calls of the run.
STATE_FOLDER = (".local", "state", "katai")
# A reason longer than this is cut, so that one error does not flood the output.
REASON_CHARS = 120
# git and gh never ask on a terminal, git takes no optional lock (without this
# `git status` may rewrite the index), and gh does not check for an update of
# itself, which would write its state file.
QUIET_ENV = {
    "GIT_TERMINAL_PROMPT": "0",
    "GIT_OPTIONAL_LOCKS": "0",
    "GH_PROMPT_DISABLED": "1",
    "GH_NO_UPDATE_NOTIFIER": "1",
}

GITHUB_COM = "github.com"
# The SSH, HTTPS and ssh:// forms of an address on a GitHub host, the last
# with an optional port. Each captures the host and the path. An origin in
# another form, such as http:// or an HTTPS address with a user in it,
# counts as no GitHub origin, as in the `repo_state.py` of the merge and of the
# build.
ORIGIN_FORMS = (re.compile(r"git@([^:/]+):(.+)"),
                re.compile(r"https://([^:/@]+)/(.+)"),
                re.compile(r"ssh://git@([^:/]+)(?::[0-9]+)?/(.+)"))
# A host name as DNS writes it. `state_dir` makes the host a folder of its
# path, and such a name is never "." or "..".
HOST_NAME = re.compile(r"[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)*")
# GitHub's character sets for an account name and for a repository name.
GITHUB_OWNER = re.compile(r"[a-z0-9-]+")
GITHUB_NAME = re.compile(r"[a-z0-9._-]+")
# The owner's open pull requests that the read lists to find the rules pull
# requests among them. `gh pr list` gives the newest first, and the read
# does not say where it cut the list. With more open pull requests, the
# reader's task, which names the rules pull requests, misses the oldest.
OPEN_PR_LIMIT = 200
# The branch of a pull request that changes a rule starts with this prefix,
# as "Changing a rule" of the standards' `rule-changes.md` names it.
RULES_PREFIX = "rules-"

# The files of a unit's folder that the postmortem reads. A unit is the set
# of work items that one seed, the first stage of katai, started together.
# The candidates file holds the unit's candidate lessons, the lessons that
# the reader proposes and the owner picks from, which the step `candidates`
# writes. A plan is `<work-item>-plan.md`, a copy of the plan stage's
# `PLAN_SUFFIX`, which a test pins.
CANDIDATES_FILE = "candidates.md"
PLAN_SUFFIX = "-plan.md"
# A plan's header lines come first, and the build's repo_state.py reads its first
# 20 lines for them, so a `Status:` line further down is text of the plan.
PLAN_HEADER_LINES = 20
# The unit's record. The build writes it with `Status: waiting` once every
# plan of the unit reads reviewed, which marks the unit as waiting for its
# postmortem, and the step `record` writes it again with `Status: recorded`.
# The build's `RECORD_FILE` and `RECORDED_STATUS` and the seed's
# `RECORD_FILE` are copies of these, which tests pin. `WAITING_STATUS` is a
# copy of the build's, which writes it.
RECORD_FILE = "postmortem.md"
RECORDED_STATUS = "recorded"
WAITING_STATUS = "waiting"
# The status that the merge writes into a plan once its work item landed, a
# copy of the merge's `MERGED_STATUS`, which a test pins. The plan stays in
# its folder for the history of the unit, and the postmortem reads it as
# gone.
MERGED_STATUS = "merged"
# The folder of a unit's folder that holds the tasks and the answers of its
# readers, a copy of the plan stage's `CHECKS_FOLDER`, which a test pins.
CHECKS_FOLDER = "checks"
# The reader's draft of the record in the checks folder, which the step
# `draft` saves and the step `record` reads.
DRAFT_ANSWER = "postmortem-draft.md"
# The folder of the repository's katai folder that holds one folder per
# unit, and the name of a unit's folder there: a number of four digits, a
# hyphen and the unit's slug, such as `0001-unit-folders`. Both are copies of
# the seed's, which numbers the folders, and a test pins them.
UNITS_FOLDER = "units"
UNIT_FOLDER_NAME = re.compile(r"([0-9]{4})-(.+)")
# The heading below which the step `pick`, the step where the owner picks the
# lessons to keep, appends the owner's answer to the candidates.
ANSWER_HEADING = "## Owner's answer"
# The line of the owner's answer where the owner picked no lesson, which the
# step `pick` writes in place of the numbers picked.
PICKED_NONE = "Picked: none"

# top is the top folder of the checkout that the stage runs in, and main the
# folder of the repository's main checkout.
Checkout = namedtuple("Checkout", "top main")
# One entry of `git worktree list`.
Worktree = namedtuple("Worktree", "path bare")
# Why the stage cannot run here: the stop line of the read, or the reason the
# read itself failed. It holds no other value, because none was read.
Stop = namedtuple("Stop", "reason")
# The label of the line that says why the units folder or a unit folder
# could not be read. The stop of the step script names it. It differs from
# the label `units` of the folder's path, which every RepoState holds.
UNITS_UNREAD = "units unread"
# The repository state of the postmortem stage, what it decides on.
# - by_label maps a label, such as "checkout", "main", "github", "owner" or
#   "units", to its values in the order they were read. "main" is the folder
#   of the main checkout, which the reader opens.
# - unit_folders maps the slug of each unit to the absolute path of its
#   folder, the one with the highest number of that slug.
# - waiting holds the units whose record reads `Status: waiting`, in the
#   order of their folders.
# - candidates maps each unit with a candidates file to "unanswered" where
#   the file holds no answer of the owner, "picked none" where the answer
#   picks no lesson, and "picked" where it picks lessons.
# - rule_pulls holds "#<n> (<branch>)" for each of the owner's open pull
#   requests whose branch starts with `rules-`, or None where they could not
#   be read.
# - handover_tools maps each installed agent whose install recorded a
#   handover tool to that tool.
# - unit_statuses maps each unit with a plan in its folder to the `Status:`
#   of each of its plans, in the order of their files.
# - full_drafts holds the units whose checks folder holds a saved draft of
#   the record, and not a one-line answer.
RepoState = namedtuple("RepoState", "by_label unit_folders waiting candidates rule_pulls"
                       " handover_tools unit_statuses full_drafts")


# ---------------------------------------------------------------------------
# Parsing and formatting, without git or gh
# ---------------------------------------------------------------------------

def printable(text):
    """Return text with each control character replaced by a space, so that
    a value from GitHub cannot start a line of its own in the text that the
    step prints for the session."""
    return "".join(c if c.isprintable() else " " for c in text)


def unknown_value(reason):
    return "unknown (%s)" % reason


def unknown(label, reason):
    return "%s: %s" % (label, unknown_value(reason))


def failure(reason):
    """Return the one line a stage stops on when the read cannot go on."""
    return unknown(FAILURE, printable(reason)[:REASON_CHARS])


def origin_address(url):
    """Return (host, "owner/repo") of an address in a GitHub form, lowercased, or None.

    The SSH, HTTPS and ssh:// forms of one repository give the same value, so
    every clone and worktree of it finds the same state folder. Whether the
    host is a GitHub host is a question for `gh`, which read_github asks.
    """
    lowered = url.strip().lower()
    for form in ORIGIN_FORMS:
        m = form.fullmatch(lowered)
        if m and HOST_NAME.fullmatch(m.group(1)):
            rest = m.group(2).rstrip("/")
            rest = rest[:-len(".git")] if rest.endswith(".git") else rest
            owner, _, name = rest.partition("/")
            if GITHUB_OWNER.fullmatch(owner) and GITHUB_NAME.fullmatch(name) \
                    and name not in (".", ".."):
                return m.group(1), owner + "/" + name
    return None


def is_own(login, repo):
    """Return True when the signed-in user is the owner of the repository's GitHub address."""
    # `origin_address` lowercased repo already.
    return login.lower() == repo.split("/")[0]


def state_dir(home, host, repo):
    """Return katai's folder for a repository, which lives outside every checkout of it.

    The host is part of the path, so that two GitHub hosts that both hold an
    "owner/repo" keep apart.
    """
    owner, name = repo.split("/")
    return os.path.join(home, *STATE_FOLDER, host, owner, name)


def same_path(a, b):
    return os.path.realpath(a) == os.path.realpath(b)


def parse_worktrees(text):
    """Return the Worktrees of `git worktree list --porcelain`, the main checkout first."""
    trees = []
    for block in text.strip().split("\n\n"):
        # Each line is a key and its value, and a key that stands alone, such
        # as `bare`, gets the value "".
        fields = dict(line.partition(" ")[::2] for line in block.splitlines())
        if "worktree" in fields:
            trees.append(Worktree(fields["worktree"], "bare" in fields))
    return trees


def format_checkout(top, main):
    if same_path(top, main):
        return "checkout: %s (main)" % top
    return "checkout: %s (linked, main %s)" % (top, main)


def latest_folders(names):
    """Return the newest folder of each unit slug among names, the entries of
    the units folder, as a mapping from the slug to the folder's name. The
    folder with the highest number is the newest, so `0001-a` and `0003-a`
    give `a` the folder `0003-a`. A name that is not four digits, a hyphen
    and a slug, such as `notes`, belongs to no unit. Only the newest folder
    of a slug can hold a unit in flight, because the seed refuses a slug
    while a unit, seed report or plan of that slug is in flight."""
    latest = {}
    for name in sorted(names):
        m = UNIT_FOLDER_NAME.fullmatch(name)
        if not m:
            continue
        # Two folders of one slug differ only in their four digits, so the
        # sorted names bring the higher number last.
        latest[m.group(2)] = name
    return latest


def is_full_draft(text):
    """Return whether text, a saved draft or None for none, holds a draft of
    the record and not a one-line answer such as `no draft`."""
    # A one-line answer is saved for the history of the unit, and the next
    # run asks the reader again, which may reach what this one could not. Its
    # first line tells it apart, also where the reader added a line of reason.
    lines = [l.strip() for l in (text or "").splitlines() if l.strip()]
    return bool(lines) and not lines[0].startswith(("no draft", "no record"))


def answer_of(text):
    """Return the state of a candidates file: "unanswered", "picked none" or
    "picked"."""
    # The step `pick` appends the heading as a line of its own, so only such a
    # line counts, and the heading's words inside a line of a lesson do not.
    # Below it, `pick.md` writes `Picked: none` as a line of its own where the
    # owner picked no lesson.
    lines = text.splitlines()
    if ANSWER_HEADING not in lines:
        return "unanswered"
    answer = lines[lines.index(ANSWER_HEADING) + 1:]
    return "picked none" if PICKED_NONE in answer else "picked"


def plan_status(text):
    """Return the value of the first `Status:` line among the header lines
    of a plan or a record, or None."""
    for line in text.splitlines()[:PLAN_HEADER_LINES]:
        key, sep, value = line.partition(":")
        if sep and key == "Status":
            return value.strip()
    return None


def lessons_of(files, read):
    """Return (the waiting units, the states of the candidates files) of the
    units in files, which maps each unit to the names of its folder's files.
    The waiting units come in the order of files. read returns the text of
    one file by its unit and name, or None."""
    waiting, candidates = [], {}
    for unit, names in files.items():
        # A record without a `Status:` line was written before records had
        # one and holds a finished postmortem, so it does not wait.
        record = read(unit, RECORD_FILE) if RECORD_FILE in names else None
        if record is not None and plan_status(record) == WAITING_STATUS:
            waiting.append(unit)
        # A candidates file that cannot be read gives no state, as one that
        # is missing.
        text = read(unit, CANDIDATES_FILE) if CANDIDATES_FILE in names else None
        if text is not None:
            candidates[unit] = answer_of(text)
    return waiting, candidates


def statuses_by_unit(files, read):
    """Return the statuses of the plans of each unit that are still in
    flight, keyed by the unit, and no entry for a unit without such a plan.
    files maps each unit to the names of its folder's files, and read
    returns the text of one file by its unit and name, or None."""
    statuses = {}
    for unit, names in files.items():
        found = [plan_status(read(unit, n) or "") for n in names if n.endswith(PLAN_SUFFIX)]
        # A merged plan stays on disk for the history of the unit. The unit
        # is judged by its other plans, as if the merge had deleted it.
        found = [s for s in found if s != MERGED_STATUS]
        if found:
            statuses[unit] = found
    return statuses


def rule_pulls_of(prs):
    """Return "#<n> (<branch>)" for each pull request of prs whose branch
    starts with `rules-`, in their order."""
    return [printable("#%s (%s)" % (p.get("number"), p.get("headRefName")))
            for p in prs if (p.get("headRefName") or "").startswith(RULES_PREFIX)]


# ---------------------------------------------------------------------------
# Running git and gh
# ---------------------------------------------------------------------------

def decode(data):
    return data.decode("utf-8", "replace")


def kill_group(p):
    """Kill a command that runs in its own session, with every process it started."""
    try:
        os.killpg(p.pid, signal.SIGKILL)
    except (AttributeError, OSError):
        p.kill()
    # Waiting for the killed command collects its exit, and a command that
    # has not ended after a second is left to the system.
    try:
        p.communicate(timeout=1)
    except subprocess.TimeoutExpired:
        pass


def run(args, cwd, seconds, env=None):
    """Return (exit status, stdout, stderr) of a command, as text.

    The command runs with this process's environment, QUIET_ENV and env on
    top, in that order. The status is None when the command cannot start or
    runs out of time, and stderr then holds the reason. The command gets its
    own session, so that a timeout also kills a helper such as ssh, which
    would keep the pipes open.
    """
    full_env = dict(os.environ)
    full_env.update(QUIET_ENV)
    full_env.update(env or {})
    try:
        p = subprocess.Popen(args, cwd=cwd, env=full_env,
                             stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                             stderr=subprocess.PIPE, start_new_session=True)
    # A reason that opens with the program's name and a colon is one that
    # the program wrote, and `read_checkout` reads `git:` as git's refusal, so
    # a command that cannot start words its reason another way.
    except FileNotFoundError:
        return None, "", "%s not found" % args[0]
    except OSError as e:
        return None, "", "%s could not start: %s" % (args[0], e.strerror or e)
    try:
        out, err = p.communicate(timeout=seconds)
    except subprocess.TimeoutExpired:
        kill_group(p)
        return None, "", "%s timed out after %d s" % (args[0], round(seconds))
    return p.returncode, decode(out), decode(err)


def runner(cwd, host=None, execute=run):
    """Return a function that runs one command in cwd, within CALL_SECONDS.

    With a host, each command runs with GH_HOST set to it, so that every `gh`
    call reaches the GitHub host of origin and none follows a GH_HOST of the
    session. execute runs the command, as run does; a test passes its own.
    """
    env = {"GH_HOST": host} if host else {}

    def call(*args):
        return execute(list(args), cwd, CALL_SECONDS, env)
    return call


def stdout_or_reason(result, program):
    """Return (stdout, None) for a command that exited 0, else (None, reason)."""
    status, out, err = result
    if status == 0:
        return out, None
    # `run` words this reason itself, with the program's name and briefly.
    if status is None:
        return None, err
    lines = [line.strip() for line in err.splitlines() if line.strip()]
    first = lines[0] if lines else "exit status %d" % status
    return None, printable("%s: %s" % (program, first))[:REASON_CHARS]


def git_out(call, *args):
    return stdout_or_reason(call("git", *args), "git")


def gh_out(call, *args):
    return stdout_or_reason(call("gh", *args), "gh")


def read_file(path):
    """Return the text of a file, or None when it does not exist or cannot be read."""
    try:
        with open(path, encoding="utf-8", errors="replace") as f:
            return f.read()
    except OSError:
        return None


# ---------------------------------------------------------------------------
# Reading the repository
# ---------------------------------------------------------------------------

def read_checkout(call, home):
    """Return (Checkout, None), or (None, the line a stage stops on)."""
    top, reason = git_out(call, "rev-parse", "--show-toplevel")
    # In a bare repository itself, git finds no top folder.
    if top is None:
        bare, _ = git_out(call, "rev-parse", "--is-bare-repository")
        if bare is not None and bare.strip() == "true":
            return None, BARE_MAIN
        # `stdout_or_reason` opens the reason with `git:` only where git ran
        # and refused, as outside any repository. Any other reason is a read
        # that failed.
        return None, NO_REPOSITORY if reason.startswith("git:") else failure(reason)
    top = top.strip()
    # The home directory counts as no repository of its own, because a home
    # directory kept in git holds every project below it.
    if same_path(top, home):
        return None, NO_REPOSITORY
    listing, reason = git_out(call, "worktree", "list", "--porcelain")
    if listing is None:
        return None, failure(reason)
    trees = parse_worktrees(listing)
    # A linked worktree of a bare clone has a top folder, and git lists the
    # bare clone first, marked bare, as its main checkout. A listing without
    # an entry has no main checkout either.
    if not trees or trees[0].bare:
        return None, BARE_MAIN
    return Checkout(top, trees[0].path), None


def is_github_host(call, host):
    """Return True for github.com and for each host that gh has a login for.

    gh reads its login from its own configuration, without a network call.
    Where gh is missing or has no login for the host, no `gh` call of the read
    could reach it, so the host counts as no GitHub host.
    """
    if host == GITHUB_COM:
        return True
    out, _ = gh_out(call, "config", "get", "-h", host, "user")
    return bool(out and out.strip())


def read_github(call):
    """Return (host, "owner/repo") of origin, or None when origin is missing or on no GitHub host."""
    url, _ = git_out(call, "remote", "get-url", "origin")
    address = origin_address(url) if url else None
    return address if address and is_github_host(call, address[0]) else None


def read_login(call):
    out, reason = gh_out(call, "api", "user", "-q", ".login")
    return (out.strip(), None) if out and out.strip() else (None, reason or "gh returned no login")


def read_rule_pulls(call, repo):
    """Return (lines, None), with one line "#<n> (<branch>)" for each of the
    owner's open pull requests whose branch starts with `rules-`, or
    (None, reason) where gh could not list them. The owner is the user
    signed in to gh, whom `--author @me` names."""
    out, reason = gh_out(call, "pr", "list", "-R", repo, "--state", "open", "--author", "@me",
                         "--limit", str(OPEN_PR_LIMIT), "--json", "number,headRefName")
    if out is None:
        return None, reason
    try:
        prs = json.loads(out)
    except ValueError:
        return None, "gh returned no JSON"
    if not isinstance(prs, list):
        return None, "gh returned no list"
    return rule_pulls_of([p for p in prs if isinstance(p, dict)]), None


def read_file_names(folder):
    """Return (the sorted names of the files of folder, None), or (None,
    reason) where it cannot be read. A folder that does not exist yet holds
    no file."""
    try:
        names = os.listdir(folder)
        return sorted(n for n in names if os.path.isfile(os.path.join(folder, n))), None
    except FileNotFoundError:
        return [], None
    except OSError as e:
        return None, "%s: %s" % (folder, e.strerror or e)


def unit_folders(units):
    """Return (the folder of each slug in units, as a mapping from the slug
    to the folder's absolute path, None), or (None, reason) where the folder
    cannot be listed. A units folder that does not exist yet holds no
    unit."""
    try:
        names = [n for n in os.listdir(units) if os.path.isdir(os.path.join(units, n))]
    except FileNotFoundError:
        return {}, None
    except OSError as e:
        return None, "%s: %s" % (units, e.strerror or e)
    return {slug: os.path.join(units, name)
            for slug, name in sorted(latest_folders(names).items(),
                                     key=lambda item: item[1])}, None


def unit_files(units):
    """List the folder of each unit in the units folder units and the files
    in it. Returns (folders, files, None), where folders maps each unit to
    its folder's path and files maps it to the names of the files there,
    both in the order of the folders' numbers. Returns ({}, {}, reason) where
    the units folder or a unit folder cannot be listed."""
    folders, reason = unit_folders(units)
    if folders is None:
        return {}, {}, reason
    files = {}
    for unit, folder in folders.items():
        names, reason = read_file_names(folder)
        # A folder that cannot be listed may hold a waiting unit's record,
        # so the read stops with its path rather than leave the unit out.
        if names is None:
            return {}, {}, reason
        files[unit] = names
    return folders, files, None


# ---------------------------------------------------------------------------
# The repository state
# ---------------------------------------------------------------------------

def owner_line(login, repo):
    """Return the ownership line from (login, reason). The record of a unit
    carries it, and "Changing a rule" of `rule-changes.md` says where a
    later change lands by it. A repository of an organization counts as
    shared, because its address names the organization and not the owner."""
    who, reason = login
    if who is None:
        return unknown("owner", reason)
    return "owner: " + ("own" if is_own(who, repo) else "shared")


def label_values(lines):
    """Group `label: value` lines by their label, in the order of the lines.
    The reads of the other stages give a label several lines. Here each label
    has one line, and the steps read its first value."""
    values = {}
    for line in lines:
        # A line is cut at its first colon and space, so that a value may
        # hold a colon.
        label, _, value = line.partition(": ")
        values.setdefault(label, []).append(value)
    return values


def read_repo_state(call, checkout, github, home):
    """Read the repository state of the postmortem stage and return it as a
    RepoState.

    github is (host, "owner/repo") of origin.
    """
    host, repo = github
    # A manifest of another shape means a broken install. Its HandoverError
    # opens with the manifest's path, and `repo_state_or_stop` turns it into a
    # Stop whose reason, cut at REASON_CHARS, still holds that path, so a
    # broken install shows before the postmortem's work.
    tools = handover_tools.read_handover_tools(home)
    units = os.path.join(state_dir(home, host, repo), UNITS_FOLDER)
    folders, files, units_reason = unit_files(units)

    def read(unit, name):
        return read_file(os.path.join(folders[unit], name))

    waiting, candidates = lessons_of(files, read)
    # The postmortem reads only the statuses of each unit's plans, to judge
    # whether a unit whose record does not wait is ready for its merge.
    statuses = statuses_by_unit(files, read)
    drafts = [u for u, f in folders.items()
              if is_full_draft(read_file(os.path.join(f, CHECKS_FOLDER, DRAFT_ANSWER)))]
    rules, rules_reason = read_rule_pulls(call, repo)
    login = read_login(call)
    lines = ([format_checkout(checkout.top, checkout.main), "github: " + repo, "host: " + host,
              "main: " + checkout.main, "units: " + units, owner_line(login, repo)]
             + [unknown(label, reason) for label, reason in
                ((UNITS_UNREAD, units_reason), ("rule pull requests", rules_reason))
                if reason])
    return RepoState(label_values(lines), folders, waiting, candidates, rules, tools, statuses,
                     drafts)


def repo_state_or_stop(cwd, home, execute=run):
    """Return the RepoState of the repository that cwd is in, or the Stop that
    says why the stage cannot run or the read failed."""
    # The host is known only once `read_github` returns it, so the first two
    # reads run without one.
    try:
        checkout, stop = read_checkout(runner(cwd, execute=execute), home)
        if stop:
            return Stop(stop)
        github = read_github(runner(cwd, execute=execute))
        if github is None:
            return Stop(NO_GITHUB)
        return read_repo_state(runner(cwd, host=github[0], execute=execute), checkout, github,
                               home)
    # The stage prints the reason as the step `stop`, the only step of a
    # Stop, where a traceback would reach the model as text to act on.
    except Exception as e:
        return Stop(failure("%s: %s" % (type(e).__name__, e)))


def to_json(repo_state):
    """Return the RepoState as a mapping that `json` can write."""
    return repo_state._asdict()


def from_json(data):
    """Return the RepoState that `to_json` wrote."""
    return RepoState(**data)
