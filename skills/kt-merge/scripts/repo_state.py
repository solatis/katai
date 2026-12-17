#!/usr/bin/env python3
"""Read the repository state of the merge stage of katai, for the step script
of `kt-merge`.

The repository state is what the merge stage acts on: values from git, from
GitHub through `gh`, and from the repository's unit folders.
`repo_state_or_stop` returns it as a RepoState, or a Stop where the stage
cannot run here: a folder that is no repository of its own, a bare main
checkout, an origin on no GitHub host, or a failure of the read itself. The
read changes no file of the checkout and writes nothing into
katai's folders. It writes two things to git: the `git fetch` of origin,
which moves the remote-tracking branches, and the fetch of each head commit
of a pull request that this clone lacks, which the step check needs and
which moves no branch. It keeps the text that GitHub returns, such as titles
and branch names, as data that it never runs.

Once it knows the repository's GitHub host, the read runs `git fetch` and
each `gh` call for the repository's data side by side, and gives each of
them CALL_SECONDS. A value that it cannot read is `unknown (<reason>)` under
its label. It runs the step check of the standards over each open pull
request of the owner, because CI does not run that check and a message that
says it passed is a claim. `read_fresh` reads the owner's open pull requests
and the heads of the local branches again, for a step that lands a pull
request as it is on GitHub now.
"""

import concurrent.futures
import json
import os
import re
import signal
import subprocess
import sys
from collections import namedtuple

SCRIPTS = os.path.dirname(os.path.abspath(__file__))
# The skill kt-standards lies beside this one, by the same relative path in
# the clone and in an install. The read runs its step check, and the step
# script imports `unit_versions` from its scripts folder.
STANDARDS = os.path.join(os.path.dirname(os.path.dirname(SCRIPTS)), "kt-standards")
CHECK_STEPS = os.path.join(STANDARDS, "scripts", "check_steps.py")
sys.path.insert(0, os.path.join(STANDARDS, "scripts"))
# The step check denies the mark of an opening bracket, the word owner and a
# comma, which carries a date of a decision, because a comment does not say
# who decided something. It also denies the paths of the record folder
# that `read_record_folder` finds, because a comment cites a record by its
# number.
OWNER_MARK = r"\(owner,"
# A commit's full SHA-1 or SHA-256 name. A value from GitHub or from origin is
# passed to git only in this form, so it can never read as an option.
COMMIT_NAME = re.compile(r"[0-9a-f]{40}|[0-9a-f]{64}")
# The prefix of git's names for the branches of a repository.
HEADS = "refs/heads/"

# The lines a stage stops on.
NO_REPOSITORY = "no repository of its own"
BARE_MAIN = "no main checkout (bare)"
NO_GITHUB = "no GitHub origin"
# The label of the reason a stage stops on when the read itself fails, so the
# line reads `repository state: unknown (<reason>)`.
FAILURE = "repository state"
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

# The merged pull requests whose checks show a CI that keeps no file in the
# repository, the owner's last pull requests whose heads give a plan's branch
# its state, and the owner's open pull requests.
MERGED_SAMPLE = 30
PR_LIST_LIMIT = 200
OPEN_PR_LIMIT = 50

# The header lines of a plan that the merge acts on.
PLAN_KEYS = ("Status", "Ticket", "Branch", "Base", "PR title", "Lands on",
             "Reviewer", "Merge style", "Commit checks", "PR body", "Steps")
NOTE_PATH = os.path.join(".katai", "AGENTS.md")
# A plan's header lines come first in the file, so a key further down is text.
PLAN_HEADER_LINES = 20
RECORD_FOLDER_NAMES = ("adr", "adrs", "decisions")
# A plan is `<work-item>-plan.md` at the top of its unit's folder, and the
# readers' tasks and answers lie in the unit's `checks/` folder. The plan
# stage writes both, and a test pins these copies to its names.
PLAN_SUFFIX = "-plan.md"
CHECKS_FOLDER = "checks"
# A unit's folder is named by a number of four digits, a hyphen and the
# unit's slug, such as `0001-unit-folders`, inside the units folder. The
# seed creates it, and a test pins both copies to the seed's.
UNIT_FOLDER_NAME = re.compile(r"([0-9]{4})-(.+)")
UNITS_FOLDER = "units"
# The last status of a plan, which the step `cleanup` writes once its work
# item landed and every reason of the plan is in the code or the documents.
# The plan stays on disk for the history of its unit.
MERGED_STATUS = "merged"

Checkout = namedtuple("Checkout", "top main worktrees")
# One entry of `git worktree list`. Its branch is None for a detached head.
Worktree = namedtuple("Worktree", "path branch bare")
# Why the stage cannot run here: the stop line of the read, or the reason the
# read itself failed. It holds no other value, because none was read.
Stop = namedtuple("Stop", "reason")
# The repository state of the merge stage, which is what it decides on.
# - by_label maps a label, such as "base" or "ci", to its values in the order
#   they were read.
# - plans holds one mapping per plan with its unit, its file, its path and
#   its header keys.
# - branches holds one mapping per local branch other than the base, and one
#   per plan's branch that is no local branch: its name, the state and the
#   number of its pull request, the worktree that holds it, whether it is
#   local, and the commit of its local head or None. It is None where the
#   local branches could not be read.
# - pulls holds one mapping per open pull request of the owner: its number,
#   head, base, the head's commit and its first 12 characters, checks, merge
#   state, review decision, the counts of threads and comments, and the
#   logins that request changes. It is None where they could not be read.
# - step_checks maps the number of each open pull request, as text, to the
#   last line of its step check.
# - worktrees holds the path of every worktree that git lists, also one on a
#   detached head.
# - unit_folders maps each unit to the path of its folder.
RepoState = namedtuple("RepoState", "by_label plans branches pulls step_checks worktrees "
                                    "unit_folders")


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


def state_lines(home, host, repo):
    """Return the lines of the two folders of the repository's katai folder
    that the merge reads: the units and the worktrees."""
    return ["%s: %s" % (name, os.path.join(state_dir(home, host, repo), name))
            for name in (UNITS_FOLDER, "worktrees")]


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


def status_counts(porcelain):
    """Return (tracked changes, untracked entries) of `git status --porcelain` output."""
    entries = [line for line in porcelain.splitlines() if line.strip()]
    untracked = sum(1 for line in entries if line.startswith("??"))
    return len(entries) - untracked, untracked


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


def has_checks(pr):
    """Return True when the head commit of a pull request carries checks or commit statuses."""
    return dig(pr, "commits", "nodes", 0, "commit", "statusCheckRollup") is not None


def format_ci(workflows, buildkite, merged):
    """Return the CI line: each CI the files show, else the checks of the merged pull requests.

    merged is (the last merged pull requests, reason). A CI that keeps no file
    in the repository shows only as checks on the pull requests, and it counts
    where more than half of them carry checks.
    """
    parts = ["github-actions (%s)" % ", ".join(sorted(workflows))] if workflows else []
    parts += ["buildkite"] if buildkite else []
    if parts:
        return "ci: " + ", ".join(parts)
    prs, reason = merged
    if prs is None:
        return unknown("ci", reason)
    checked = sum(1 for pr in prs if has_checks(pr))
    if 2 * checked > len(prs):
        return "ci: pull request checks (%d of %d merged)" % (checked, len(prs))
    return "ci: none"


def branch_state(name, prs):
    """Return (state, number) of a local branch from the pull requests whose head it is.

    An open pull request wins over every other one on the same branch, and
    without one the newest decides. The state is "no pull request" with no number when none
    has the branch as its head.
    """
    heads = [p for p in prs if p.get("headRefName") == name]
    pick = max([p for p in heads if p.get("state") == "OPEN"] or heads,
               key=lambda p: p.get("number") or 0, default=None)
    if pick is None:
        return "no pull request", None
    return (pick.get("state") or "").lower(), pick.get("number")


def branch_entries(branches, held, prs):
    """Return one mapping per local branch: its name, the state and number of
    its pull request, and the worktree that holds it, or None.

    held maps a branch to the worktree that has it checked out. prs is None
    when GitHub could not be read, and each state is then "unknown".
    """
    entries = []
    for b in branches:
        state, number = branch_state(b, prs) if prs is not None else ("unknown", None)
        entries.append({"name": b, "state": state, "number": number,
                        "worktree": held.get(b), "local": True})
    return entries


def is_other_person(author, login):
    """Return True for an author who is a person other than the signed-in user, never a bot."""
    name = (dig(author, "login") or "")
    return bool(name) and dig(author, "__typename") != "Bot" \
        and not name.endswith("[bot]") and name.lower() != login.lower()


def comments_after(pr, pushed, login):
    """Return how many comments other people wrote on a pull request after its last push.

    The count holds the comments on the conversation, the text of each review
    and the line comments of each review.
    """
    def counts(item, time_key):
        return (item.get(time_key) or "") > pushed and is_other_person(item.get("author"), login)
    talk = [c for c in nodes(pr.get("comments")) if counts(c, "createdAt")]
    reviews = [r for r in nodes(pr.get("reviews")) if counts(r, "submittedAt")]
    return len(talk) + sum((1 if (r.get("body") or "").strip() else 0)
                           + (dig(r, "comments", "totalCount") or 0) for r in reviews)


def open_threads(pr, login):
    """Return how many unresolved review threads another person started on a pull request."""
    return sum(1 for t in nodes(pr.get("reviewThreads")) if not t.get("isResolved")
               and is_other_person(dig(t, "comments", "nodes", 0, "author"), login))


def last_push(pr):
    """Return the time of a pull request's last push, as GitHub's ISO text.

    GitHub reports no push time for a commit, so this is the later of the
    head commit's commit time and the pull request's last force push.
    """
    return max(dig(pr, "commits", "nodes", 0, "commit", "committedDate") or "",
               dig(pr, "timelineItems", "nodes", 0, "createdAt") or "")


def pull_request(pr, login):
    """Return one open pull request as a mapping, with GitHub's words for its
    checks, its merge state and its review, each "none" where GitHub gives
    none, and the logins that request changes."""
    head = dig(pr, "commits", "nodes", 0, "commit") or {}
    pushed = last_push(pr)
    full_sha = (pr.get("headRefOid") or "").lower()
    # GitHub keeps the latest review of each reviewer that approves or
    # requests changes, so a reviewer whose approval replaced the reviewer's
    # own change request requests no changes. A change request stands on
    # whatever commit it was given, until its reviewer approves or the
    # request is dismissed.
    opinions = nodes(pr.get("latestOpinionatedReviews"))
    change_requesters = [printable(dig(r, "author", "login") or "") for r in opinions
                         if r.get("state") == "CHANGES_REQUESTED"]
    return {
        "number": pr.get("number"),
        "head": printable(pr.get("headRefName") or ""),
        "base": printable(pr.get("baseRefName") or ""),
        "sha": full_sha[:12],
        "full_sha": full_sha,
        "checks": dig(head, "statusCheckRollup", "state") or "none",
        "merge": pr.get("mergeStateStatus") or "none",
        "review": pr.get("reviewDecision") or "none",
        "threads": open_threads(pr, login),
        "comments": comments_after(pr, pushed, login),
        "change_requesters": change_requesters,
    }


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


def latest_folders(names):
    """Return the newest folder of each unit slug among names, the entries of
    the units folder, as a mapping from the slug to the folder's name. The
    folder with the highest number is the newest, so `0001-a` and `0003-a`
    give `a` the folder `0003-a`. A name that is not four digits, a hyphen
    and a slug, such as `notes`, belongs to no unit. Only the newest folder
    of a slug can hold a unit in flight, because the seed refuses a slug
    while a unit, seed report or plan of that slug is in flight."""
    latest = {}
    for name in names:
        m = UNIT_FOLDER_NAME.fullmatch(name)
        if not m:
            continue
        number, slug = int(m.group(1)), m.group(2)
        if slug not in latest or number > latest[slug][0]:
            latest[slug] = (number, name)
    return {slug: name for slug, (_, name) in latest.items()}


def record_folder(paths):
    """Return (folder, record paths) of the tracked decision records, or (None, []).

    A record folder has one of the usual names and holds files whose names
    start with their number. With several, the shallowest one wins.
    """
    folders = {}
    for p in paths:
        folder = p.rpartition("/")[0]
        if folder.rpartition("/")[2] in RECORD_FOLDER_NAMES and p.rpartition("/")[2][:1].isdigit():
            folders.setdefault(folder, []).append(p)
    if not folders:
        return None, []
    folder = min(folders, key=lambda f: (f.count("/"), -len(folders[f]), f))
    return folder, folders[folder]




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
    return Checkout(top, trees[0].path, trees), None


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


def read_sync(call, base, fetched):
    """Return the local base against origin's, marked with the reason when the fetch failed.

    After a failed fetch the counts are those of the last fetch that worked.
    """
    if base is None:
        return unknown("base vs origin", "base unknown")
    out, reason = git_out(call, "rev-list", "--left-right", "--count",
                          "refs/heads/%s...refs/remotes/origin/%s" % (base, base))
    if out is None:
        return unknown("base vs origin", reason)
    ahead, _, behind = out.strip().partition("\t")
    _, fetch_reason = stdout_or_reason(fetched, "git")
    stale = " (fetch failed: %s)" % fetch_reason if fetch_reason else ""
    return "base vs origin: %s %s%s" % (ahead, behind.strip(), stale)


def read_tree(call):
    out, reason = git_out(call, "status", "--porcelain")
    if out is None:
        return [unknown("tracked changes", reason), unknown("untracked", reason)]
    tracked, untracked = status_counts(out)
    return ["tracked changes: %d" % tracked, "untracked: %d" % untracked]


MERGED_QUERY = """
query($owner: String!, $name: String!, $base: String!) {
  repository(owner: $owner, name: $name) {
    pullRequests(states: MERGED, baseRefName: $base, first: %d,
                 orderBy: {field: CREATED_AT, direction: DESC}) {
      nodes { number title headRefName headRefOid mergeCommit { oid parents { totalCount } }
              commits(last: 1) { nodes { commit { statusCheckRollup { state } } } } }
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


def read_my_pull_requests(call, repo):
    """Return (the signed-in user's last pull requests here, None), or (None, reason).

    Each pull request holds its number, its head branch and its state.
    """
    prs, reason = gh_json(call, "pr", "list", "-R", repo, "--state", "all", "--author", "@me",
                          "--limit", str(PR_LIST_LIMIT), "--json", "number,headRefName,state")
    return (prs, None) if isinstance(prs, list) else (None, reason or "gh returned no list")


def read_heads(call):
    """Return ({local branch: the commit of its head}, None), or (None, reason)."""
    out, reason = git_out(call, "for-each-ref", "--format=%(refname:short) %(objectname)",
                          "refs/heads")
    if out is None:
        return None, reason
    return dict(line.split(" ", 1) for line in out.splitlines() if " " in line), None


def read_milestones(call, repo):
    """Return the line of the repository's open milestones."""
    out, reason = gh_out(call, "api", "repos/%s/milestones" % repo, "-q", "length")
    if out is None or not out.strip().isdigit():
        return unknown("milestones", reason or "gh returned no count")
    return "milestones: %s open" % out.strip()


def note_line(call, main):
    """Return the local note's line: where it is and whether git ignores it."""
    excluded = call("git", "-C", main, "check-ignore", "-q", NOTE_PATH)[0]
    word = {0: "yes", 1: "no"}.get(excluded, "unknown")
    return "local note: %s (excluded %s)" % (os.path.join(main, NOTE_PATH), word)


def read_local_branches(call, base):
    out, reason = git_out(call, "for-each-ref", "--format=%(refname)", "refs/heads")
    if out is None:
        return None, reason
    prefix = "refs/heads/"
    names = [line[len(prefix):] for line in out.splitlines() if line.startswith(prefix)]
    return [n for n in names if n != base], None


def read_ci(top, merged):
    """Return the CI line, from the files of the checkout and (merged pull requests, reason)."""
    folder = os.path.join(top, ".github", "workflows")
    try:
        workflows = [n for n in os.listdir(folder) if n.endswith((".yml", ".yaml"))]
    except OSError:
        workflows = []
    return format_ci(workflows, os.path.isdir(os.path.join(top, ".buildkite")), merged)


def read_record_folder(call):
    """Return ((folder, record paths), None) of the tracked records, or (None, reason)."""
    # `:/` names the whole tree, so that a call from a folder below the top
    # lists every tracked file, by its path from the top.
    paths, reason = git_out(call, "ls-files", "-z", "--full-name", "--", ":/")
    if paths is None:
        return None, reason
    return record_folder([p for p in paths.split("\0") if p]), None



# Each list of the query reads at most 100 entries, the most that GitHub
# gives for one page, and a pull request with more threads, comments or
# reviewers loses the rest.
PULLS_QUERY = """
query($open: String!) {
  viewer { login }
  open: search(query: $open, type: ISSUE, first: %d) { nodes { ... on PullRequest {
    number headRefName baseRefName headRefOid mergeStateStatus reviewDecision
    commits(last: 1) { nodes { commit { committedDate statusCheckRollup { state } } } }
    timelineItems(last: 1, itemTypes: [HEAD_REF_FORCE_PUSHED_EVENT]) {
      nodes { ... on HeadRefForcePushedEvent { createdAt } } }
    reviewThreads(first: 100) { nodes { isResolved
      comments(first: 1) { nodes { author { __typename login } } } } }
    comments(last: 100) { nodes { createdAt author { __typename login } } }
    reviews(last: 100) { nodes { submittedAt body author { __typename login }
      comments { totalCount } } }
    latestOpinionatedReviews(first: 100) { nodes { state commit { oid } author { login } } }
  } } }
}""" % OPEN_PR_LIMIT


def read_pulls(call, repo):
    """Return (the owner's open pull requests as GitHub shows them now, None),
    or (None, reason)."""
    # The newest come first, because the pull requests of a build are the
    # owner's newest.
    query = "repo:%s is:pr author:@me is:open sort:created-desc" % repo
    data, reason = graphql(call, PULLS_QUERY, open=query)
    # GitHub computes a pull request's merge state when it is first asked for
    # it and answers UNKNOWN until then, so a query that meets UNKNOWN runs
    # once more.
    if data and any(pr.get("mergeStateStatus") == "UNKNOWN" for pr in nodes(data.get("open"))):
        again, _ = graphql(call, PULLS_QUERY, open=query)
        data = again or data
    if data is None:
        return None, reason
    login = dig(data, "viewer", "login") or ""
    return [pull_request(pr, login) for pr in nodes(data.get("open"))], None


def read_file_names(folder):
    """Return the sorted names of the files in folder, or an empty list where
    the folder does not exist. Raises OSError where it cannot be listed."""
    try:
        return sorted(n for n in os.listdir(folder) if os.path.isfile(os.path.join(folder, n)))
    except FileNotFoundError:
        return []


def unit_folders(units):
    """Return (the folder of each slug in units, as a mapping from the slug
    to the folder's absolute path, None), or (None, reason) where the folder
    cannot be listed. A units folder that does not exist yet holds no
    unit."""
    try:
        names = [n for n in os.listdir(units) if os.path.isdir(os.path.join(units, n))]
    except FileNotFoundError:
        names = []
    except OSError as e:
        return None, "%s: %s" % (units, e.strerror or e)
    return {slug: os.path.join(units, name) for slug, name in latest_folders(names).items()}, None


def read_unit_names(folders):
    """Return (the names of the files at the top of each unit's folder, as a
    mapping from the unit, None), or (None, reason) where a unit folder
    cannot be listed."""
    names = {}
    for unit, folder in sorted(folders.items()):
        try:
            names[unit] = read_file_names(folder)
        except OSError as e:
            return None, "%s: %s" % (folder, e.strerror or e)
    return names, None


def read_units(units):
    """Return (the folder of each unit, the names of each unit's files,
    None) of the units folder, or ({}, {}, reason) where the units folder or
    a unit folder cannot be listed."""
    folders, reason = unit_folders(units)
    if folders is None:
        return {}, {}, reason
    names, reason = read_unit_names(folders)
    return ({}, {}, reason) if names is None else (folders, names, None)


def in_flight_plans(plans):
    """Return the plans among plans that do not read `Status: merged`."""
    # A merged plan stays on disk for the history of its unit, and the merge
    # reads it as gone, as every other stage does.
    return [p for p in plans if p.get("Status") != MERGED_STATUS]


def read_plans(folders, names):
    """Return the plans in flight of every unit, from the folder of each unit
    and the names of its files that `read_unit_names` listed."""
    return in_flight_plans(
        [plan_of(unit, folders[unit], n, read_file(os.path.join(folders[unit], n)) or "")
         for unit in sorted(names) for n in names[unit] if n.endswith(PLAN_SUFFIX)])


# ---------------------------------------------------------------------------
# The step check of each pull request
# ---------------------------------------------------------------------------

def check_arguments(base, head, folder, shared):
    """Return the options of check_steps.py for one pull request, from its two commits."""
    span = "%s...%s" % (base, head)
    deny = ([re.escape(folder) + "/"] if folder else []) + [OWNER_MARK]
    return ([a for d in deny for a in ("--deny", d)] + ["--git-range", span, "--markdown-too"]
            + (["--lines", span] if shared else []))


def last_line(result):
    """Return the last line of a check: its count of findings, or the reason it did not run.

    check_steps.py exits 0 or 1 after it ran and 2 when it could not run, and
    then the reason is on stderr.
    """
    status, out, err = result
    if status is None:
        return err
    lines = [line for line in (out if status in (0, 1) else err).splitlines() if line.strip()]
    return lines[-1] if lines else "check_steps: no output, exit status %d" % status


def parse_tips(listing, bases):
    """Return {base: commit} of the bases that `git ls-remote` lists, by their exact name."""
    tips = {}
    for line in listing.splitlines():
        commit, _, ref = line.partition("\t")
        ref = ref.strip()
        if ref.startswith(HEADS) and ref[len(HEADS):] in bases and COMMIT_NAME.fullmatch(commit):
            tips[ref[len(HEADS):]] = commit
    return tips


def pull_request_commits(pr, tips):
    """Return (base commit, head commit) of a pull request, each None where it is not known."""
    base = tips.get(pr.get("base") or "")
    head = pr.get("full_sha") or ""
    return base, (head if COMMIT_NAME.fullmatch(head) else None)


def unchecked_reason(pr, base, head, absent):
    """Return why the check cannot run over a pull request's two commits, or None when it can.

    absent maps each commit that this clone could not get to the reason.
    """
    if base is None:
        return "no branch %s on origin" % (pr.get("base") or "")
    if head is None:
        return "GitHub names no head commit"
    return absent.get(base) or absent.get(head)


def check_pull_request(call, pr, tips, absent, folder, shared):
    """Return the step check's last line for one pull request, or why it did not run."""
    base, head = pull_request_commits(pr, tips)
    reason = unchecked_reason(pr, base, head, absent)
    if reason:
        return unknown("step check", reason)
    return printable(last_line(call(sys.executable, "-B", CHECK_STEPS,
                                    *check_arguments(base, head, folder, shared))))


def read_tips(call, bases):
    """Return ({base: the commit of its tip on origin now}, None), or (None, reason).

    `git ls-remote` with no name lists every ref, so an empty set asks nothing.
    """
    names = sorted(b for b in bases if b)
    if not names:
        return {}, None
    out, reason = git_out(call, "ls-remote", "origin", *[HEADS + b for b in names])
    return (None, reason) if out is None else (parse_tips(out, set(names)), None)


def missing(call, commits):
    """Return the commits among these that this clone does not hold."""
    return [c for c in sorted(commits)
            if git_out(call, "cat-file", "-e", c + "^{commit}")[0] is None]


def fetch_commits(call, commits):
    """Fetch the commits that this clone does not hold, and return {commit: reason} of the rest.

    The fetch asks for each commit by its name, so it moves no branch of
    origin, takes no tag and writes no FETCH_HEAD.
    """
    lacking = missing(call, commits)
    if not lacking:
        return {}
    _, reason = git_out(call, "fetch", "--quiet", "--no-tags", "--no-write-fetch-head",
                        "origin", *lacking)
    return {} if reason is None else {c: reason for c in missing(call, lacking)}


def run_step_checks(call, pool, pulls, folder, shared):
    """Run the step check over the range of each open pull request and return
    its last line by the pull request's number, as text.

    A pull request whose commits cannot be fetched is not checked, and its
    line says why.
    """
    # Each pull request is checked over the range from the tip of its base on
    # origin to the head commit that GitHub names, held to the change's lines
    # where the repository is shared.
    #
    # 1. The tips of every base are read in one call. Where they cannot be
    #    read, no pull request is checked, and each gets that reason.
    # 2. The commits that this clone lacks are fetched once for all pull
    #    requests, because a check of a range fails on a commit that is not
    #    here.
    # 3. The checks run side by side, one per pull request.

    # 1. read the tips
    tips, reason = read_tips(call, {p["base"] for p in pulls})
    if tips is None:
        return {str(p["number"]): unknown("step check", reason) for p in pulls}

    # 2. fetch what is missing
    absent = fetch_commits(call, {c for p in pulls for c in pull_request_commits(p, tips) if c})

    # 3. check each pull request
    lines = pool.map(lambda p: check_pull_request(call, p, tips, absent, folder, shared), pulls)
    return {str(p["number"]): line for p, line in zip(pulls, lines)}


# ---------------------------------------------------------------------------
# The repository state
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
        # hold a colon, as the title of a pull request does.
        label, _, value = line.partition(": ")
        values.setdefault(label, []).append(value)
    return values


def held_and_gone(plans, local_branches, worktrees):
    """Return the worktree that holds each branch, and the plans' branches
    that are gone from this clone, as happens after their pull request
    merged."""
    held = {t.branch: t.path for t in worktrees if t.branch}
    gone = [p["Branch"] for p in plans if p.get("Branch") and p["Branch"] not in local_branches]
    return held, gone


def read_repo_state(call, pool, checkout, github, home):
    """Read the repository state of the merge stage and return it as a
    RepoState.

    github is (host, "owner/repo") of origin. The network calls run side by
    side in the pool, and the local reads run while they wait.
    """
    host, repo = github
    # The fetch starts first and is waited for before the branches are read,
    # so that the count of the base against origin is that of now.
    fetch = pool.submit(call, "git", "fetch", "--quiet", "origin")
    login = pool.submit(read_login, call)
    # `read_pulls` fills `pulls`, here and for the fresh read, so that one
    # function says what a pull request holds.
    pulls = pool.submit(read_pulls, call, repo)
    my_prs = pool.submit(read_my_pull_requests, call, repo)
    # The base is read before the call that needs it: from origin's HEAD at
    # once, or from GitHub, which costs one call in turn.
    base, base_reason = read_base(call, repo)
    merged = pool.submit(read_merged, call, repo, base)
    tree = read_tree(call)
    folders, names, plans_reason = read_units(units_dir(home, host, repo))
    plans = read_plans(folders, names)
    milestones = pool.submit(read_milestones, call, repo)
    ci = read_ci(checkout.top, merged.result())
    fetched = fetch.result()
    local_branches, branches_reason = read_local_branches(call, base)
    open_pulls, pulls_reason = pulls.result()
    branches = None
    if local_branches is not None:
        prs, prs_reason = my_prs.result()
        # Where the owner's pull requests or the heads could not be read, each
        # branch's state or head is unknown, and each reason shows under the
        # label `branch`.
        heads, heads_reason = read_heads(call)
        failed = [("the states of the branches", prs is None, prs_reason),
                  ("the heads of the branches", heads is None, heads_reason)]
        branches_reason = "; ".join("%s: %s" % (what, why)
                                    for what, unread, why in failed if unread) or branches_reason
        held, gone = held_and_gone(plans, local_branches, checkout.worktrees)
        # A plan's branch that is no local branch gets the state of its pull
        # request in every state, so that a plan merged outside the stages is
        # told from one never pushed.
        branches = (branch_entries(local_branches, held, prs)
                    + [{**b, "local": False} for b in branch_entries(gone, {}, prs)])
        branches = [{**b, "head": (heads or {}).get(b["name"])} for b in branches]
    # An owner that could not be read counts as shared, so the step check
    # never judges other people's lines.
    owner = owner_line(login.result(), repo)
    # Where the read of the record folder fails, the step check would run
    # without its deny pattern of the folder's paths, so its line could count
    # no finding where one is, and no pull request is checked. `found` is None
    # only then: a repository without a record folder gives `(None, [])`, and
    # has no path to deny.
    found, folder_reason = read_record_folder(call)
    step_checks = (run_step_checks(call, pool, open_pulls or [], found[0], owner != "owner: own")
                   if found else {str(p["number"]): unknown("step check", folder_reason)
                                  for p in open_pulls or []})
    lines = ([format_checkout(checkout.top, checkout.main), "github: " + repo, "host: " + host]
             + state_lines(home, host, repo)
             + [owner, "base: " + base if base else unknown("base", base_reason),
                read_sync(call, base, fetched)]
             + tree + [ci, milestones.result(), note_line(call, checkout.main)]
             + [unknown(label, reason) for label, reason in
                (("branch", branches_reason), ("plan", plans_reason),
                 ("pull request", pulls_reason)) if reason])
    return RepoState(label_values(lines), plans, branches, open_pulls, step_checks,
                     [t.path for t in checkout.worktrees], folders)


def repo_state_or_stop(cwd, home, execute=run):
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
        # The calls of the read and the step checks run side by side.
        with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
            return read_repo_state(call, pool, checkout, github, home)
    # The stage prints the reason as its one step, where a traceback would
    # reach the model as text to act on.
    except Exception as e:
        return Stop(failure("%s: %s" % (type(e).__name__, e)))


def read_fresh(cwd, home, execute=run):
    """Return ((the owner's open pull requests, {local branch: head commit}),
    None) of the repository that cwd is in, as they are now, or (None,
    reason).

    A squash rebases each child and pushes it, so the head that `open` read
    is no longer the child's, and the step that lands it reads both again.
    """
    try:
        github = read_github(runner(cwd, execute=execute))
        if github is None:
            return None, NO_GITHUB
        call = runner(cwd, host=github[0], execute=execute)
        pulls, reason = read_pulls(call, github[1])
        if pulls is None:
            return None, reason
        heads, reason = read_heads(call)
        return (None, reason) if heads is None else ((pulls, heads), None)
    except Exception as e:
        return None, printable("%s: %s" % (type(e).__name__, e))[:REASON_CHARS]


def to_json(repo_state):
    """Return the RepoState as a mapping that `json` can write."""
    return repo_state._asdict()


def from_json(data):
    """Return the RepoState that `to_json` wrote."""
    return RepoState(**data)
