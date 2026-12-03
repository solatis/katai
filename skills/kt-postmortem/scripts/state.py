#!/usr/bin/env python3
"""Read what the postmortem stage of katai acts on, for the step script of
`kt-postmortem`.

The values come from git, from GitHub through `gh`, and from the
repository's lessons folder. `state_or_stop` returns them as a State, or a
Stop where the stage cannot run here: a folder that is no repository of its
own, a bare main checkout, an origin on no GitHub host, or a failure of the
read itself. The read changes no file and writes nothing to git. It keeps
the text that GitHub returns, such as branch names, as data that it never
runs. A value that it cannot read is `unknown (<reason>)` under its label.
"""

import json
import os
import re
import signal
import subprocess
from collections import namedtuple

SCRIPTS = os.path.dirname(os.path.abspath(__file__))
# The skill of the standards, beside this one by the same relative path in
# the clone and in an install.
STANDARDS = os.path.join(os.path.dirname(os.path.dirname(SCRIPTS)), "kt-standards")

# The lines a stage stops on.
NO_REPOSITORY = "no repository of its own"
BARE_MAIN = "no main checkout (bare)"
NO_GITHUB = "no GitHub origin"
# The label of the reason a stage stops on when the read itself fails.
FAILURE = "state"
# One call of git or GitHub may take this long, and a call that takes longer
# is cut off and its value is unknown.
CALL_SECONDS = 20
# katai's state folder below the home folder. `state_dir` and the run files of
# the step script build on it, so that the path stands once in the skill.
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
# with an optional port. Each captures the host and the path.
ORIGIN_FORMS = (re.compile(r"git@([^:/]+):(.+)"),
                re.compile(r"https://([^:/@]+)/(.+)"),
                re.compile(r"ssh://git@([^:/]+)(?::[0-9]+)?/(.+)"))
# A host name as DNS writes it, which can name a folder and never "." or "..".
HOST_NAME = re.compile(r"[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)*")
# GitHub's character sets for an account name and for a repository name.
GITHUB_OWNER = re.compile(r"[a-z0-9-]+")
GITHUB_NAME = re.compile(r"[a-z0-9._-]+")
# The owner's open pull requests that the read lists to find the rules pull
# requests among them.
OPEN_PR_LIMIT = 200
# The branch of a pull request that changes a rule starts with this prefix,
# as "Changing a rule" of the standards' `rule-changes.md` names it.
RULES_PREFIX = "rules-"

# The ending of the file that marks a unit as waiting for its postmortem, a
# copy of `HANDED_SUFFIX` of the merge's step script, which writes the file.
# A test pins the two.
HANDED_SUFFIX = "-handed.md"
# The line that names the unit of a handed file or a candidates file, a copy
# of `UNIT_LINE` of the merge's step script, which writes the handed file. A
# test pins the two.
UNIT_LINE = "Unit: %s"
# The ending of the file of a unit's candidate lessons, which the step
# `candidates` writes.
CANDIDATES_SUFFIX = "-candidates.md"
# The heading below which the step `pick` appends the owner's answer to the
# candidates.
ANSWER_HEADING = "## Owner's answer"
# The line of the owner's answer where the owner picked no lesson, which the
# step `pick` writes in place of the numbers picked.
PICKED_NONE = "Picked: none"

Checkout = namedtuple("Checkout", "top main")
# One entry of `git worktree list`.
Worktree = namedtuple("Worktree", "path bare")
# Why the stage cannot run here: the stop line of the read, or the reason the
# read itself failed. It holds no other value, because none was read.
Stop = namedtuple("Stop", "reason")
# The label of why the lessons folder could not be read.
LESSONS_UNREAD = "lessons unread"
# What the postmortem stage decides on.
# - by_label maps a label, such as "checkout", "github", "owner" or
#   "lessons", to its values in the order they were read.
# - waiting holds the units with a handed file in the lessons folder, in the
#   order of their files.
# - candidates maps each unit with a candidates file to "unanswered" where
#   the file holds no answer of the owner, "picked none" where the answer
#   picks no lesson, and "picked" where it picks lessons.
# - rule_pulls holds "#<n> (<branch>)" for each of the owner's open pull
#   requests whose branch starts with `rules-`, or None where they could not
#   be read.
State = namedtuple("State", "by_label waiting candidates rule_pulls")


# ---------------------------------------------------------------------------
# Parsing and formatting, without git or gh
# ---------------------------------------------------------------------------

def printable(text):
    """Return text with each control character replaced by a space, so data cannot start a line."""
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
        fields = dict(line.partition(" ")[::2] for line in block.splitlines())
        if "worktree" in fields:
            trees.append(Worktree(fields["worktree"], "bare" in fields))
    return trees


def format_checkout(top, main):
    if same_path(top, main):
        return "checkout: %s (main)" % top
    return "checkout: %s (linked, main %s)" % (top, main)


def names_unit(text, unit):
    """Return whether a line of text is `Unit: <unit>`."""
    return UNIT_LINE % unit in (text or "").splitlines()


def answer_of(text):
    """Return the state of a candidates file: "unanswered", "picked none" or
    "picked"."""
    before, heading, answer = text.partition(ANSWER_HEADING)
    if not heading:
        return "unanswered"
    return "picked none" if PICKED_NONE in answer.splitlines() else "picked"


def waiting_and_candidates(names, read):
    """Return the units that wait for their postmortem and the state of each
    candidates file, from the names of the lessons folder's files, in the
    order the units come in, and a function that reads one file by its
    name."""
    waiting, candidates = [], {}
    for name in names:
        # `<unit>-handed.md` marks a unit that the merge completed, and
        # `<unit>-candidates.md` holds the reader's candidates, with the
        # owner's answer below its heading once the owner picked.
        # Each counts only where its `Unit:` line names the slug of its name,
        # because the record of a unit such as `x-handed` is `x-handed.md`,
        # which would otherwise read as the handed file of `x`.
        if name.endswith(HANDED_SUFFIX):
            unit = name[: -len(HANDED_SUFFIX)]
            if names_unit(read(name), unit):
                waiting.append(unit)
        elif name.endswith(CANDIDATES_SUFFIX):
            unit = name[: -len(CANDIDATES_SUFFIX)]
            text = read(name)
            if names_unit(text, unit):
                candidates[unit] = answer_of(text)
    return waiting, candidates


def rule_pulls_of(prs):
    """Return "#<n> (<branch>)" for each pull request of prs whose branch
    starts with `rules-`, in their order."""
    return ["#%s (%s)" % (p.get("number"), printable(p.get("headRefName") or ""))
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
    except FileNotFoundError:
        return None, "", "%s not found" % args[0]
    except OSError as e:
        return None, "", "%s: %s" % (args[0], e.strerror or e)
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
    if top is None:
        bare, _ = git_out(call, "rev-parse", "--is-bare-repository")
        if bare is not None and bare.strip() == "true":
            return None, BARE_MAIN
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
    # git lists the main checkout first, and marks it bare in a bare clone. A
    # listing without an entry has no main checkout either.
    if not trees or trees[0].bare:
        return None, BARE_MAIN
    return Checkout(top, trees[0].path), None


def is_github_host(call, host):
    """Return True for github.com and for each host that gh has a login for.

    gh reads its login from its own configuration, without a network call.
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
    """Return (the owner's open pull requests whose branch starts with
    `rules-`, as "#<n> (<branch>)", None), or (None, reason)."""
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


def read_lessons(folder):
    """Return (the names of the files of the lessons folder, None), or
    (None, reason) where it cannot be read. A folder that does not exist yet
    holds no file."""
    try:
        names = os.listdir(folder)
        return sorted(n for n in names if os.path.isfile(os.path.join(folder, n))), None
    except FileNotFoundError:
        return [], None
    except OSError as e:
        return None, "%s: %s" % (folder, e.strerror or e)


def lessons_of(folder):
    """Return (the waiting units, the states of the candidates files,
    reason) of the lessons folder, with reason None where it was read and
    no unit where it was not."""
    names, reason = read_lessons(folder)
    if names is None:
        return [], {}, reason
    waiting, candidates = waiting_and_candidates(
        names, lambda n: read_file(os.path.join(folder, n)))
    return waiting, candidates, None


# ---------------------------------------------------------------------------
# The State
# ---------------------------------------------------------------------------

def owner_line(login, repo):
    """Return the ownership line from (login, reason)."""
    who, reason = login
    if who is None:
        return unknown("owner", reason)
    return "owner: " + ("own" if is_own(who, repo) else "shared")


def label_values(lines):
    """Group `label: value` lines by their label, in the order of the lines."""
    values = {}
    for line in lines:
        # A line is cut at its first colon and space, so that a value may
        # hold a colon.
        label, _, value = line.partition(": ")
        values.setdefault(label, []).append(value)
    return values


def read_state(call, checkout, github, home):
    """Read what the postmortem acts on and return it as a State.

    github is (host, "owner/repo") of origin.
    """
    host, repo = github
    lessons = os.path.join(state_dir(home, host, repo), "lessons")
    waiting, candidates, lessons_reason = lessons_of(lessons)
    rules, rules_reason = read_rule_pulls(call, repo)
    login = read_login(call)
    lines = ([format_checkout(checkout.top, checkout.main), "github: " + repo, "host: " + host,
              "lessons: " + lessons, owner_line(login, repo)]
             + [unknown(label, reason) for label, reason in
                ((LESSONS_UNREAD, lessons_reason), ("rule pull requests", rules_reason))
                if reason])
    return State(label_values(lines), waiting, candidates, rules)


def state_or_stop(cwd, home, execute=run):
    """Return the State of the repository that cwd is in, or the Stop that
    says why the stage cannot run or the read failed."""
    try:
        checkout, stop = read_checkout(runner(cwd, execute=execute), home)
        if stop:
            return Stop(stop)
        github = read_github(runner(cwd, execute=execute))
        if github is None:
            return Stop(NO_GITHUB)
        return read_state(runner(cwd, host=github[0], execute=execute), checkout, github, home)
    # The stage prints the reason as its one step, where a traceback would
    # reach the model as text to act on.
    except Exception as e:
        return Stop(failure("%s: %s" % (type(e).__name__, e)))


def to_json(state):
    """Return the State as a mapping that `json` can write."""
    return state._asdict()


def from_json(data):
    """Return the State that `to_json` wrote."""
    return State(**data)
