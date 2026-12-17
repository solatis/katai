#!/usr/bin/env python3
"""Read the repository state of the plan stage, for the step script of `kt-plan`.

The repository state is what the plan stage acts on: values from git, from
GitHub through `gh`, from the repository's unit folders and from the handover
tools that the install's manifest records. `repo_state_or_stop` returns it as
a RepoState, or a Stop where the stage cannot run here: a folder that is no
repository of its own, a bare main checkout, an origin on no GitHub host, or
a failure of the read itself. The
read changes no file and runs no `git fetch`, because the plan stage cuts no
branch. It keeps the text that GitHub returns, such as titles and branch
names, as data that it never runs.

Once it knows the repository's GitHub host, the read runs each `gh` call for
the repository's data side by side, and gives each of them CALL_SECONDS. A
value that it cannot read is `unknown (<reason>)` under its label.
"""

import concurrent.futures
import datetime
import json
import os
import re
import signal
import subprocess
import sys
from collections import Counter, namedtuple

# The skill kt-standards lies beside this one, by the same relative path in
# the clone and in an install (AGENTS.md, Layout), and `handover_tools` is
# imported from its scripts folder.
STANDARDS = os.path.join(os.path.dirname(os.path.dirname(os.path.dirname(
    os.path.abspath(__file__)))), "kt-standards")
sys.path.insert(0, os.path.join(STANDARDS, "scripts"))
import handover_tools  # noqa: E402

# The lines a stage stops on. The home directory counts as no repository of
# its own, because a home directory kept in git holds every project below it.
NO_REPOSITORY = "no repository of its own"
BARE_MAIN = "no main checkout (bare)"
NO_GITHUB = "no GitHub origin"
# The label of the reason a stage stops on when the read itself fails, so the
# line reads `repository state: unknown (<reason>)`.
FAILURE = "repository state"
# One call of git or GitHub may take this long, and a call that takes longer
# is cut off and its value is unknown. No load-time limit of an agent bounds
# the whole read, because the step script runs as a command of its own.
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

# The windows of history the values are read from: the days of the issue
# counts, the merged pull requests whose names show the ticket keys, and the
# owner's merged pull requests whose approvals name a reviewer.
HISTORY_DAYS = 90
MERGED_SAMPLE = 30
APPROVAL_SAMPLE = 20

# A ticket key of a tracker, such as "ABC-123", in a branch name or a title.
TICKET_KEY = re.compile(r"(?<![A-Za-z0-9])([A-Za-z]{2,})-[0-9]+")
PLAN_KEYS = ("Status",)
# A plan's header lines come first in the file, so a key further down is text.
PLAN_HEADER_LINES = 20
NOTE_PATH = os.path.join(".katai", "AGENTS.md")
# A plan is `<work-item>-plan.md` at the top of its unit's folder, and the
# readers' tasks and answers lie in the unit's `checks/` folder. The seed
# report is `seed.md` beside the plans. The seed writes it, and a test pins
# this copy of its name to the seed's.
PLAN_SUFFIX = "-plan.md"
SEED_FILE = "seed.md"
CHECKS_FOLDER = "checks"
# The final statuses of a seed report and of a plan. The step `approve` of
# this stage writes `planned` into the seed report, and the merge writes
# `merged` into a plan. A test pins the copy of `merged` to the merge's.
PLANNED_STATUS = "planned"
MERGED_STATUS = "merged"
# A unit's folder is named by a number of four digits, a hyphen and the
# unit's slug, such as `0001-unit-folders`, inside the units folder. The
# seed creates it, and a test pins both copies to the seed's.
UNIT_FOLDER_NAME = re.compile(r"([0-9]{4})-(.+)")
UNITS_FOLDER = "units"
# The headings of the sections of a seed report that the plan stage looks
# for before it reads the report.
WHERE = "Where"
PROPOSED_COMMITS = "Proposed commits"
ORIENTATION = "Orientation"
# A fence opens and closes a block whose lines are no headings.
FENCES = ("```", "~~~")
# The title of a heading leaves out a number before it, as in `# 1. Outcome`,
# and a period at its end, as in `# 1. Outcome.`.
HEADING = re.compile(r"(#+)\s+(?:[0-9]+\.\s*)?(.*?)\.?\s*$")
NUMBERED_LINE = re.compile(r"\s*[0-9]+\.\s+(.*)")
# The skill of the tracker on a seed report's `steps:` line.
TRACKER_STEP = re.compile(r"\btracker\s+([^,\s]+)")

Checkout = namedtuple("Checkout", "top main")
# One entry of `git worktree list`. Its branch is None for a detached head.
Worktree = namedtuple("Worktree", "path branch bare")
# The local note of the main checkout: its path, and "yes" or "no" for
# whether git ignores it, or `unknown (<reason>)` where git could not tell.
Note = namedtuple("Note", "path excluded")
# Why the stage cannot run here: the stop line of the read, or the reason the
# read itself failed. It holds no other value, because none was read.
Stop = namedtuple("Stop", "reason")
# The repository state of the plan stage, which is what it decides on.
# - by_label maps a label, such as "units" or "ticket keys", to its values in
#   the order they were read.
# - plans holds one mapping per plan with its unit, its file, its path and
#   its header keys.
# - seed_reports holds one mapping per seed report: its unit, its path, the
#   skill that its `steps:` line names for the tracker, and what
#   `seed_features` found in it.
# - note is the Note of the main checkout. The plan stage appends to the note
#   and reads no value from it.
# - handover_tools maps each installed agent whose install recorded a
#   handover tool to that tool.
RepoState = namedtuple("RepoState", "by_label plans seed_reports note handover_tools")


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


def units_dir(home, host, repo):
    """Return the folder that holds one folder per unit of the repository, inside the repository's katai folder."""
    return os.path.join(state_dir(home, host, repo), UNITS_FOLDER)


def latest_folders(names):
    """Return the newest folder of each unit slug among names, the entries of
    the units folder, as a mapping from the slug to the folder's name. The
    folder with the highest number is the newest, so `0001-a` and `0003-a`
    give `a` the folder `0003-a`. A name that is not four digits, a hyphen
    and a slug, such as `notes`, belongs to no unit. Only the newest folder
    of a slug can hold a unit in flight, because the seed refuses a slug
    while a unit, seed report or plan of that slug is in flight."""
    latest = {}
    for m in filter(None, map(UNIT_FOLDER_NAME.fullmatch, names)):
        # Two folders of one slug differ only in their four digits, so the
        # greater name has the higher number.
        if m.group(2) not in latest or m.group(0) > latest[m.group(2)]:
            latest[m.group(2)] = m.group(0)
    return latest


def same_path(a, b):
    return os.path.realpath(a) == os.path.realpath(b)


def parse_worktrees(text):
    """Return the Worktrees of `git worktree list --porcelain`, the main checkout first."""
    trees = []
    for block in text.strip().split("\n\n"):
        fields = dict(line.partition(" ")[::2] for line in block.splitlines())
        if "worktree" in fields:
            branch = fields.get("branch")
            trees.append(Worktree(fields["worktree"],
                                  branch[len("refs/heads/"):] if branch else None,
                                  "bare" in fields))
    return trees


def format_checkout(top, main):
    if same_path(top, main):
        return "checkout: %s (main)" % top
    return "checkout: %s (linked, main %s)" % (top, main)


def dig(value, *keys):
    """Return value[k1][k2]... of parsed JSON, or None where a level is missing or null."""
    for k in keys:
        try:
            value = value[k]
        except (KeyError, IndexError, TypeError):
            return None
    return value


def nodes(connection):
    """Return the nodes of a GraphQL connection that are objects."""
    return [n for n in (dig(connection, "nodes") or []) if isinstance(n, dict)]


def key_forms(text):
    """Return the ticket key forms in a text, such as {"ABC-<n>"} for "ABC-12 fix the parser"."""
    return {m.group(1) + "-<n>" for m in TICKET_KEY.finditer(text)}


def common_key_form(texts):
    """Return the key form most texts carry, with the count of texts that carry it, or "none"."""
    counts = Counter(f for t in texts for f in key_forms(t))
    if not counts:
        return "none"
    form, n = counts.most_common(1)[0]
    return "%s %d/%d" % (form, n, len(texts))


def format_ticket_keys(prs):
    return "ticket keys: branches %s, titles %s" % (
        common_key_form([printable(p.get("headRefName") or "") for p in prs]),
        common_key_form([printable(p.get("title") or "") for p in prs]))


def issue_count(opened, closed, both):
    """Return the issues opened or closed in a window, from the three search counts."""
    return opened + closed - both


def plan_header(text):
    """Return the header values of a plan by key, from the first line that names each key."""
    values = {}
    for line in text.splitlines()[:PLAN_HEADER_LINES]:
        key, sep, value = line.partition(":")
        if sep and key in PLAN_KEYS and key not in values:
            values[key] = value.strip()
    return values


def plan_of(unit, folder, name, text):
    """Return the plan in file `name` of `folder` as a mapping: the unit's
    slug, the file's name and absolute path, and the plan's header values by
    key."""
    return {"unit": unit, "file": name, "path": os.path.join(folder, name), **plan_header(text)}


def headings(lines):
    """Return the index, the level and the title of each heading of a
    markdown text, given as its lines."""
    found, fenced = [], False
    for i, line in enumerate(lines):
        # A line inside a fenced block is no heading, because a sketch may
        # hold a line that opens with `#`.
        if line.startswith(FENCES):
            fenced = not fenced
            continue
        m = None if fenced else HEADING.match(line)
        if m:
            found.append((i, len(m.group(1)), m.group(2)))
    return found


def section_lines(lines, title):
    """Return the lines of the section whose heading is title, or None where
    the text has no such heading."""
    marks = headings(lines)
    for n, (i, level, t) in enumerate(marks):
        if t == title:
            # The section ends at the next heading of its level or above.
            end = next((j for j, lv, _ in marks[n + 1:] if lv <= level), len(lines))
            return lines[i + 1:end]
    return None


def format_root_agents(text):
    """Return the line of the root `AGENTS.md`, with its second-level headings."""
    if text is None:
        return "root AGENTS.md: none"
    titles = [t for _, level, t in headings(text.splitlines()) if level == 2]
    return "root AGENTS.md: " + (", ".join(titles) or "no sections")


def seed_features(text):
    """Return what the plan stage must know of a seed report before it is
    read: whether it has an Orientation section, and whether its first list
    of Proposed commits opens with the commit that adds `.katai/` to
    `.gitignore`."""
    lines = text.splitlines()
    commits = section_lines(lines, PROPOSED_COMMITS) or []
    # The first commit is the first numbered line of the section, and it
    # counts when it names both `.katai/` and `.gitignore`, whatever form the
    # unit's subjects have.
    first = next((m.group(1) for m in map(NUMBERED_LINE.match, commits) if m), "")
    return {"orientation": section_lines(lines, ORIENTATION) is not None,
            "gitignore": ".katai/" in first and ".gitignore" in first}


def where_value(lines, label):
    """Return the value of the first `<label>: ` line of a seed report's
    Where section, without the source after ` -- `, or None."""
    for line in section_lines(lines, WHERE) or []:
        if line.startswith(label + ": "):
            return line[len(label) + 2:].partition(" -- ")[0].strip()
    return None


def seed_report_of(unit, folder, text):
    """Return the seed report in `folder` as a mapping: the unit's slug, the
    report's absolute path, its `Status` where its header lines hold one, the
    skill that takes its tracker step or None, and its features."""
    m = TRACKER_STEP.search(where_value(text.splitlines(), "steps") or "")
    tracker = m.group(1) if m and m.group(1) != "none" else None
    return {"unit": unit, "path": os.path.join(folder, SEED_FILE), **plan_header(text),
            "tracker_skill": tracker, **seed_features(text)}


def format_approvals(prs):
    """Return each approving login with its count, most first, then the pull requests with none."""
    approvers = [{dig(r, "author", "login") for r in nodes(pr.get("reviews"))} - {None}
                 for pr in prs]
    counts = Counter(login for a in approvers for login in a)
    parts = ["%s %d" % (printable(login), n)
             for login, n in sorted(counts.items(), key=lambda c: (-c[1], c[0]))]
    return "approvals: " + ", ".join(parts + ["none %d" % sum(1 for a in approvers if not a)])


def note_line(note):
    """Return the local note's line: where it is and whether git ignores it."""
    return "local note: %s (excluded %s)" % (note.path, note.excluded)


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


def gh_json(call, *args):
    """Return (parsed JSON, None) of a gh command, or (None, reason)."""
    out, reason = gh_out(call, *args)
    if out is None:
        return None, reason
    try:
        return json.loads(out), None
    except ValueError:
        return None, "gh returned no JSON"


def graphql(call, query, **variables):
    """Return (data, None) of a GraphQL query, or (None, reason).

    Each variable goes to gh as a raw string field, which gh never reads as a
    file name or a number.
    """
    args = ["api", "graphql", "-f", "query=" + query]
    for k, v in sorted(variables.items()):
        args += ["-f", "%s=%s" % (k, v)]
    data, reason = gh_json(call, *args)
    if reason:
        return None, reason
    if not isinstance(dig(data, "data"), dict):
        return None, "gh returned no data"
    return data["data"], None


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


def read_base(call, repo):
    """Return (base, None) from origin's HEAD, else GitHub's default branch, or (None, reason)."""
    ref, _ = git_out(call, "symbolic-ref", "--quiet", "refs/remotes/origin/HEAD")
    if ref and ref.strip().startswith("refs/remotes/origin/"):
        return ref.strip()[len("refs/remotes/origin/"):], None
    out, reason = gh_out(call, "repo", "view", repo, "--json", "defaultBranchRef",
                         "-q", ".defaultBranchRef.name")
    if not (out and out.strip()):
        return None, reason or "no default branch"
    return printable(out.strip()), None


def since_date(today):
    return (today - datetime.timedelta(days=HISTORY_DAYS)).isoformat()


TRACKER_QUERY = """
query($owner: String!, $name: String!, $opened: String!, $closed: String!, $both: String!) {
  repository(owner: $owner, name: $name) { milestones(states: OPEN) { totalCount } }
  opened: search(query: $opened, type: ISSUE, first: 0) { issueCount }
  closed: search(query: $closed, type: ISSUE, first: 0) { issueCount }
  both: search(query: $both, type: ISSUE, first: 0) { issueCount }
}"""


def read_tracker(call, repo, since):
    """Return the milestones and issues lines, the evidence of whether GitHub issues are in use."""
    owner, name = repo.split("/")
    scope = "repo:%s is:issue " % repo
    data, reason = graphql(call, TRACKER_QUERY, owner=owner, name=name,
                           opened=scope + "created:>=" + since, closed=scope + "closed:>=" + since,
                           both=scope + "created:>=%s closed:>=%s" % (since, since))
    if data is None:
        return [unknown("milestones", reason), unknown("issues", reason)]
    counts = [dig(data, k, "issueCount") or 0 for k in ("opened", "closed", "both")]
    return ["milestones: %d open" % (dig(data, "repository", "milestones", "totalCount") or 0),
            "issues: %d in %d days" % (issue_count(*counts), HISTORY_DAYS)]


MERGED_QUERY = """
query($owner: String!, $name: String!, $base: String!) {
  repository(owner: $owner, name: $name) {
    pullRequests(states: MERGED, baseRefName: $base, first: %d,
                 orderBy: {field: CREATED_AT, direction: DESC}) {
      nodes { title headRefName }
    }
  }
}""" % MERGED_SAMPLE


def read_merged(call, repo, base):
    """Return (the merged pull requests of the base created last, newest first, None), or (None, why)."""
    if base is None:
        return None, "base unknown"
    owner, name = repo.split("/")
    data, reason = graphql(call, MERGED_QUERY, owner=owner, name=name, base=base)
    if data is None:
        return None, reason
    return nodes(dig(data, "repository", "pullRequests")), None


def exclude_state(result):
    """Return "yes" where `git check-ignore -q` found its path ignored and "no" where it did not.

    result is the call's (status, stdout, stderr), as `run` returns it. A call
    that failed gives `unknown (<reason>)`.
    """
    # check-ignore exits 0 for an ignored path and 1 for a path it does not
    # ignore. Any other status, or none after a timeout, is a failure.
    if result[0] in (0, 1):
        return "yes" if result[0] == 0 else "no"
    return unknown_value(stdout_or_reason(result, "git")[1])


APPROVALS_QUERY = """
query($merged: String!) {
  merged: search(query: $merged, type: ISSUE, first: %d) { nodes { ... on PullRequest {
    reviews(states: APPROVED, first: 20) { nodes { author { login } } }
  } } }
}""" % APPROVAL_SAMPLE


def read_approvals(call, repo):
    """Return the approvals line of the owner's last merged pull requests here."""
    data, reason = graphql(call, APPROVALS_QUERY,
                           merged="repo:%s is:pr author:@me is:merged sort:created-desc" % repo)
    if data is None:
        return unknown("approvals", reason)
    return format_approvals(nodes(data.get("merged")))


def unit_folders(units):
    """Return (the folder of each slug in units, as a mapping from the slug
    to the folder's absolute path, None), or (None, reason) where the folder
    cannot be listed. A units folder that does not exist yet holds no unit."""
    try:
        names = [n for n in os.listdir(units) if os.path.isdir(os.path.join(units, n))]
    except FileNotFoundError:
        names = []
    except OSError as e:
        return None, "%s: %s" % (units, e.strerror or e)
    return {slug: os.path.join(units, name) for slug, name in latest_folders(names).items()}, None


def in_flight_files(plans, reports):
    """Return (the plans that do not read `merged`, the seed reports that do
    not read `planned`) among plans and reports."""
    # A merged plan and a planned seed report stay on disk for the history
    # of the unit, and every stage reads them as gone.
    return ([p for p in plans if p.get("Status") != MERGED_STATUS],
            [r for r in reports if r.get("Status") != PLANNED_STATUS])


def read_plans(units):
    """Return (the plans, the seed reports, None) of every unit folder in
    units that are still in flight, in the order of the folders, or ([], [],
    reason) where a folder cannot be read."""
    folders, reason = unit_folders(units)
    if reason:
        return [], [], reason
    plans, reports = [], []
    # The folders' paths differ only in their numbers and slugs, so sorting
    # by path keeps the plans in a fixed order from one read to the next.
    for unit, folder in sorted(folders.items(), key=lambda f: f[1]):
        # A unit folder that cannot be listed stops the read with its path,
        # as the units folder does.
        try:
            names = sorted(n for n in os.listdir(folder)
                           if os.path.isfile(os.path.join(folder, n)))
        except OSError as e:
            return [], [], "%s: %s" % (folder, e.strerror or e)
        plans += [plan_of(unit, folder, n, read_file(os.path.join(folder, n)) or "")
                  for n in names if n.endswith(PLAN_SUFFIX)]
        # A unit is named by its folder, so the report carries the unit and
        # no file name of its own.
        if SEED_FILE in names:
            reports.append(seed_report_of(unit, folder,
                                          read_file(os.path.join(folder, SEED_FILE)) or ""))
    return (*in_flight_files(plans, reports), None)


def read_note(call, checkout):
    """Return the local note of the main checkout, which every worktree shares.

    The exclude file, a `.gitignore` line and the global excludes all count
    for whether git ignores it.
    """
    # The main checkout's `.gitignore` decides, also when the stage runs in a
    # linked worktree whose branch has another one.
    return Note(os.path.join(checkout.main, NOTE_PATH),
                exclude_state(call("git", "-C", checkout.main, "check-ignore", "-q", NOTE_PATH)))


# ---------------------------------------------------------------------------
# The RepoState
# ---------------------------------------------------------------------------

def owner_line(login, repo):
    """Return the ownership line from (login, reason)."""
    who, reason = login
    if who is None:
        return unknown("owner", reason)
    return "owner: " + ("own" if is_own(who, repo) else "shared")


def ticket_keys_line(merged):
    prs, reason = merged
    return unknown("ticket keys", reason) if prs is None else format_ticket_keys(prs)


def label_values(lines):
    """Group `label: value` lines by their label, in the order of the lines."""
    values = {}
    for line in lines:
        # A line is cut at its first colon and space, so that a value may
        # hold a colon, as the title of a pull request does.
        label, _, value = line.partition(": ")
        values.setdefault(label, []).append(value)
    return values


def read_repo_state(call, pool, checkout, github, home, since):
    """Read the repository state of the plan stage and return it as a
    RepoState.

    github is (host, "owner/repo") of origin.
    """
    host, repo = github
    login = pool.submit(read_login, call)
    tracker = pool.submit(read_tracker, call, repo, since)
    approvals = pool.submit(read_approvals, call, repo)
    # The base is read before the call that needs it: from origin's HEAD at
    # once, or from GitHub, which costs one call in turn.
    base, base_reason = read_base(call, repo)
    merged = pool.submit(read_merged, call, repo, base) if base else None
    plans, seed_reports, plans_reason = read_plans(units_dir(home, host, repo))
    note = read_note(call, checkout)
    lines = ([format_checkout(checkout.top, checkout.main), "github: " + repo,
              "units: " + units_dir(home, host, repo), owner_line(login.result(), repo)]
             + tracker.result()
             + [ticket_keys_line(merged.result() if merged else (None, base_reason)),
                approvals.result(),
                format_root_agents(read_file(os.path.join(checkout.top, "AGENTS.md"))),
                note_line(note)]
             + ([unknown("plan", plans_reason)] if plans_reason else []))
    # A manifest of another shape raises HandoverError, which
    # `repo_state_or_stop` turns into a Stop whose reason names the manifest's
    # path.
    tools = handover_tools.read_handover_tools(home)
    return RepoState(label_values(lines), plans, seed_reports, note, tools)


def repo_state_or_stop(cwd, home, today, execute=run):
    """Return the RepoState of the repository that cwd is in, or the Stop that
    says why the stage cannot run or the read failed."""
    try:
        checkout, stop = read_checkout(runner(cwd, execute=execute), home)
        if stop:
            return Stop(stop)
        github = read_github(runner(cwd, execute=execute))
        if github is None:
            return Stop(NO_GITHUB)
        call = runner(cwd, host=github[0], execute=execute)
        # One worker per call of GitHub that runs side by side.
        with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
            return read_repo_state(call, pool, checkout, github, home, since_date(today))
    # The stage prints the reason as its one step, where a traceback would
    # reach the model as text to act on.
    except Exception as e:
        return Stop(failure("%s: %s" % (type(e).__name__, e)))


def to_json(repo_state):
    """Return the RepoState as a mapping that `json` can write."""
    return {**repo_state._asdict(), "note": repo_state.note._asdict()}


def from_json(data):
    """Return the RepoState that `to_json` wrote."""
    return RepoState(**{**data, "note": Note(**data["note"])})
