#!/usr/bin/env python3
"""Read what the seed of a katai unit acts on, for the step script of `kt-start`.

The values come from git, from GitHub through `gh`, from the repository's
plans folder, from the local note, and from katai's manifest and the user's
file of models. `state_or_stop` returns them as a
State, or a Stop where the stage cannot run here: a folder that is no
repository of its own, a bare main checkout, an origin on no GitHub host, or
a failure of the read itself. The read changes no file of the checkout and
writes nothing into katai's folders. Its one write is the `git fetch` of
origin, which brings origin's commits and moves the remote-tracking
branches. It keeps the text that GitHub returns, such as titles and branch
names, as data that it never runs.

Once it knows the repository's GitHub host, the read runs `git fetch` and
each `gh` call for the repository's data side by side, and gives each of
them CALL_SECONDS. A value that it cannot read is `unknown (<reason>)` under
its label.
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

# The skill beside this one, by the same relative path in the clone and in an
# install (AGENTS.md, Layout). `role_models` and `handover_tools` of
# kt-standards are imported from its scripts folder.
STANDARDS = os.path.join(os.path.dirname(os.path.dirname(os.path.dirname(
    os.path.abspath(__file__)))), "kt-standards")
sys.path.insert(0, os.path.join(STANDARDS, "scripts"))
import handover_tools  # noqa: E402
import role_models  # noqa: E402

# The lines a stage stops on. The home directory counts as no repository of
# its own, because a home directory kept in git holds every project below it.
NO_REPOSITORY = "no repository of its own"
BARE_MAIN = "no main checkout (bare)"
NO_GITHUB = "no GitHub origin"
# The label of the reason a stage stops on when the read itself fails.
FAILURE = "state"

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

# The windows of history the values are read from.
HISTORY_DAYS = 90
MERGED_SAMPLE = 30
RECENT_COUNT = 5
APPROVAL_SAMPLE = 20
PR_LIST_LIMIT = 200
OPEN_PR_LIMIT = 50
# GitHub's search returns at most 1000 results.
SEARCH_LIMIT = 1000

# An item key of a tracker, such as "ABC-123", in a branch name or a title.
ITEM_KEY = re.compile(r"(?<![A-Za-z0-9])([A-Za-z]{2,})-[0-9]+")

PLAN_KEYS = ("Status", "Item", "Unit", "Branch", "Base")
# A plan's header lines come first in the file, so a key further down is text.
PLAN_HEADER_LINES = 20
CHECK_FILE_SUFFIXES = ("-read-1.md", "-read-2.md", "-audit.md", "-audit-code.md",
                       "-audit-tests.md", "-plan-attack.md", "-build-attack.md")

NOTE_PATH = os.path.join(".katai", "AGENTS.md")
# Where an earlier version of katai kept the note. The seed moves a note it
# finds there to NOTE_PATH.
EARLIER_NOTE_PATH = os.path.join(".claude", "AGENTS.md")
RECORD_FOLDER_NAMES = ("adr", "adrs", "decisions")
# The endings of a plan's file and of a seed report's file in the plans
# folder.
PLAN_SUFFIX = "-plan.md"
SEED_SUFFIX = "-seed.md"
# The ending and the first line of the file in the lessons folder that marks
# a unit as waiting for its postmortem, copies of those of the build's step
# script, which writes the file. A test pins the copies to the build's.
HANDED_SUFFIX = "-handed.md"
UNIT_LINE = "Unit: %s"

Checkout = namedtuple("Checkout", "top main worktrees")
# The local note of the main checkout. Its text is None where the file does not
# exist, and so is earlier_text where no note is left at EARLIER_NOTE_PATH.
# excluded is "yes" or "no" for whether git ignores the note, or
# `unknown (<reason>)` where git could not tell.
Note = namedtuple("Note", "path text excluded earlier_path earlier_text")
# One entry of `git worktree list`. Its branch is None for a detached head.
Worktree = namedtuple("Worktree", "path branch bare")
# Why the stage cannot run here: the stop line of the read, or the reason the
# read itself failed. It holds no other value, because none was read.
Stop = namedtuple("Stop", "reason")
# What the seed decides on, apart from the values it shows.
# - by_label maps a label, such as "base" or "recent", to its values in the
#   order they were read.
# - plans holds one mapping per plan with its file and its header keys, and
#   seed_reports the file names of the seed reports.
# - branches holds one mapping per local branch other than the base, and one
#   per plan's branch that is gone from this clone: its name, the state and
#   the number of its pull request, the worktree that holds it, whether it is
#   local, and for a plan's local branch the count of its commits over the
#   plan's base. It is None where the local branches could not be read.
# - pulls holds the owner's open pull requests, as mappings, and it is None
#   where they could not be read.
# - note is the Note of the main checkout.
# - model_lines maps the roles of the scouts, explore and trace, to the model
#   line that `role_models` gives each.
# - roles_without_model maps each installed agent that has roles without a
#   model to those roles.
# - handover_tools maps each installed agent whose install recorded a
#   handover tool to that tool.
# - waiting holds the units with a handed file in the lessons folder, in the
#   order of their files. It is None where the folder could not be read.
State = namedtuple("State", "by_label plans seed_reports branches pulls note model_lines"
                   " roles_without_model handover_tools waiting")
# The roles in which the seed's scouts run.
SCOUT_ROLES = ("explore", "trace")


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


def plans_dir(home, host, repo):
    """Return the plans folder of a repository, inside the repository's katai folder."""
    return os.path.join(state_dir(home, host, repo), "plans")


def lessons_dir(home, host, repo):
    """Return the lessons folder of a repository, inside the repository's katai folder."""
    return os.path.join(state_dir(home, host, repo), "lessons")


def state_lines(home, host, repo):
    """Return the lines of the three folders of the repository's katai folder."""
    return ["%s: %s" % (name, os.path.join(state_dir(home, host, repo), name))
            for name in ("plans", "lessons", "worktrees")]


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


def merge_style(pr):
    """Return how a merged pull request landed on its base, or None when GitHub names no commit.

    A merge commit has two parents. A base that holds the head commit itself
    took a fast-forward. Any other new commit is a squash, and a rebase merge
    looks the same.
    """
    oid = dig(pr, "mergeCommit", "oid")
    if not oid:
        return None
    if (dig(pr, "mergeCommit", "parents", "totalCount") or 0) > 1:
        return "merge commit"
    if oid == pr.get("headRefOid"):
        return "fast-forward"
    return "squash"


def styles_of(prs):
    """Return the merge style of each pull request that GitHub names a merge commit for."""
    return [s for s in map(merge_style, prs) if s]


def format_merge(prs):
    styles = styles_of(prs)
    c = Counter(styles)
    return "merge: squash %d, fast-forward %d, merge commit %d (of %d)" % (
        c["squash"], c["fast-forward"], c["merge commit"], len(styles))


def format_merge_style(prs):
    """Return the merge style line: the style of more than half of the counted pull requests."""
    styles = styles_of(prs)
    if not styles:
        return unknown("merge style", "no merged pull request counted")
    style, n = Counter(styles).most_common(1)[0]
    if 2 * n > len(styles):
        return "merge style: " + style
    return unknown("merge style", "no style in more than half of %d" % len(styles))


def recent_lines(prs):
    """Return one line per recent merged pull request, so a stage sees the naming conventions."""
    return ['recent: #%s %s "%s"' % (pr.get("number"), printable(pr.get("headRefName") or ""),
                                     printable(pr.get("title") or ""))
            for pr in prs[:RECENT_COUNT]] or ["recent: none"]


def key_forms(text):
    """Return the item key forms in a text, such as {"ABC-<n>"} for "ABC-12 fix the parser"."""
    return {m.group(1) + "-<n>" for m in ITEM_KEY.finditer(text)}


def common_key_form(texts):
    """Return the key form most texts carry, with the count of texts that carry it, or "none"."""
    counts = Counter(f for t in texts for f in key_forms(t))
    if not counts:
        return "none"
    form, n = counts.most_common(1)[0]
    return "%s %d/%d" % (form, n, len(texts))


def format_item_keys(prs):
    return "item keys: branches %s, titles %s" % (
        common_key_form([printable(p.get("headRefName") or "") for p in prs]),
        common_key_form([printable(p.get("title") or "") for p in prs]))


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


def issue_count(opened, closed, both):
    """Return the issues opened or closed in a window, from the three search counts."""
    return opened + closed - both


def release_candidates(logs, base_subjects):
    """Return (branch, picks, last date) for each branch with two or more picks from the base.

    logs maps a branch to the (date, subject) of each of its commits in the
    window that is not on the base. A pick is such a commit whose subject is
    the subject of a commit on the base, as a cherry-pick keeps it. The branch
    with the most picks comes first.
    """
    found = []
    for name, commits in logs.items():
        dates = [d for d, s in commits if s in base_subjects]
        if len(dates) >= 2:
            found.append((name, len(dates), max(dates)))
    return sorted(found, key=lambda c: (-c[1], c[0]))


def format_release_candidates(found):
    if not found:
        return "release candidates: none"
    return "release candidates: " + ", ".join(
        "%s (%d in %d days, last %s)" % (name, n, HISTORY_DAYS, last) for name, n, last in found)


def branch_state(name, prs):
    """Return (state, number) of a local branch from the pull requests whose head it is.

    An open pull request wins over older ones on the same branch, otherwise the
    newest one decides. The state is "no pull request" with no number when none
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
                        "worktree": held.get(b), "commits": None, "local": True})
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
    none."""
    head = dig(pr, "commits", "nodes", 0, "commit") or {}
    pushed = last_push(pr)
    return {
        "number": pr.get("number"),
        "head": printable(pr.get("headRefName") or ""),
        "base": printable(pr.get("baseRefName") or ""),
        "sha": (pr.get("headRefOid") or "")[:12],
        "checks": dig(head, "statusCheckRollup", "state") or "none",
        "merge": pr.get("mergeStateStatus") or "none",
        "review": pr.get("reviewDecision") or "none",
        "threads": open_threads(pr, login),
        "comments": comments_after(pr, pushed, login),
    }


def format_approvals(prs):
    """Return each approving login with its count, most first, then the pull requests with none."""
    approvers = [{dig(r, "author", "login") for r in nodes(pr.get("reviews"))} - {None}
                 for pr in prs]
    counts = Counter(login for a in approvers for login in a)
    parts = ["%s %d" % (printable(login), n)
             for login, n in sorted(counts.items(), key=lambda c: (-c[1], c[0]))]
    return "approvals: " + ", ".join(parts + ["none %d" % sum(1 for a in approvers if not a)])


def matches_branch(pattern, name):
    """Return whether a classic protection rule's pattern, such as
    `release/*`, names the branch name."""
    # GitHub matches with fnmatch and FNM_PATHNAME, so `*` and `?` never
    # match a `/`: `release/*` names `release/1.x` and not `release/1/x`. A
    # class such as `[0-9]` matches one character, and `[!...]` negates it.
    parts = re.split(r"(\*|\?|\[[^\]]*\])", pattern)
    wild = {"*": "[^/]*", "?": "[^/]"}

    def piece(p):
        if p.startswith("[") and p.endswith("]") and len(p) > 2:
            return "[" + ("^" + p[2:-1] if p[1] == "!" else p[1:-1]) + "]"
        return wild.get(p) or re.escape(p)
    return re.fullmatch("".join(piece(p) for p in parts), name) is not None


def is_wildcard(pattern):
    """Return whether a pattern holds one of the special characters that
    GitHub names for branch rules: `*`, `?` or `]`."""
    return any(c in pattern for c in "*?]")


def rule_rank(rule):
    """Return the key by which the classic rule that GitHub applies sorts
    first: a rule that names the branch exactly before a rule of a special
    character, and among them the rule created first."""
    # The GraphQL API gives no creation time for a protection rule, so the
    # order of creation is read from `databaseId`. This rests on the
    # assumption that GitHub gives the ids in the order it creates the
    # rules, which no GitHub document states. The query asks every rule for
    # its `databaseId`, and `or 0` only keeps a rule without one comparable
    # with the others.
    return is_wildcard(rule.get("pattern") or ""), rule.get("databaseId") or 0


# The phrases of the `host rule:` line for the requirements that both a
# classic rule and a ruleset can hold, so that `format_host_rule` shows a
# requirement of both sources once.
CODE_OWNER_REVIEW = "code owner review"
THREADS_RESOLVED = "threads resolved"
SIGNED_COMMITS = "signed commits"
LINEAR_HISTORY = "linear history"


def checks_phrase(contexts):
    """Return the phrase of the checks that the base requires, by their
    names where the rule names them."""
    names = ", ".join(printable(c) for c in contexts)
    return "checks passed (%s)" % names if names else "checks passed"


def approvals_phrase(count):
    """Return the phrase of the count of approvals that the base requires."""
    return "approved (%d)" % count


def classic_requirements(protection_rules, base):
    """Return what the classic protection rule of the base requires before a
    merge, one phrase per requirement, or [] where no rule covers the base."""
    # Where several patterns name the base, GitHub applies a rule that names
    # the base exactly, such as `main` over `*`, and among rules of the same
    # kind the one created first.
    covering = [r for r in protection_rules if matches_branch(r.get("pattern") or "", base)]
    rule = min(covering, key=rule_rank, default=None)
    if rule is None:
        return []
    return [phrase for wanted, phrase in (
        (rule.get("requiresStatusChecks"),
         checks_phrase(rule.get("requiredStatusCheckContexts") or [])),
        # A rule may require a pull request and no approval, a count of 0,
        # as a ruleset may.
        (rule.get("requiresApprovingReviews") and rule.get("requiredApprovingReviewCount"),
         approvals_phrase(rule.get("requiredApprovingReviewCount") or 0)),
        (rule.get("requiresCodeOwnerReviews"), CODE_OWNER_REVIEW),
        (rule.get("requiresConversationResolution"), THREADS_RESOLVED),
        (rule.get("requiresCommitSignatures"), SIGNED_COMMITS),
        (rule.get("requiresLinearHistory"), LINEAR_HISTORY)) if wanted]


def ruleset_requirements(rules):
    """Return what the rules of the rulesets on the base require before a
    merge, one phrase per requirement, with a rule that katai does not know
    named by its type."""
    phrases = []
    for r in (r for r in rules if isinstance(r, dict)):
        kind, values = r.get("type"), r.get("parameters") or {}
        if kind == "pull_request":
            count = values.get("required_approving_review_count") or 0
            phrases += [approvals_phrase(count)] if count else []
            phrases += [CODE_OWNER_REVIEW] if values.get("require_code_owner_review") else []
            phrases += ([THREADS_RESOLVED] if values.get("required_review_thread_resolution")
                        else [])
        elif kind == "required_status_checks":
            phrases.append(checks_phrase([dig(c, "context") or ""
                                          for c in values.get("required_status_checks") or []]))
        elif kind == "required_signatures":
            phrases.append(SIGNED_COMMITS)
        elif kind == "required_linear_history":
            phrases.append(LINEAR_HISTORY)
        # These rules guard the branch itself, its creation, its deletion and
        # a push that rewrites it, and no pull request's merge.
        elif kind not in ("creation", "deletion", "non_fast_forward"):
            phrases.append("rule " + printable(str(kind)))
    return phrases


def format_host_rule(protection_rules, rulesets, base):
    """Return the `host rule:` line from the classic protection rules and
    the rulesets of the base: what the host requires before a merge, or
    that it requires nothing. Each argument is (data, reason), with data
    None where its call failed."""
    rules, rules_reason = protection_rules
    sets, sets_reason = rulesets
    required = ((classic_requirements(rules, base) if rules is not None else [])
                + (ruleset_requirements(sets) if sets is not None else []))
    # A requirement that both sources name in the same words, such as an
    # approval that a rule and a ruleset both ask for, shows once. Two counts
    # of approvals both show, such as `approved (1), approved (2)`, because
    # GitHub applies each source, so the larger count decides.
    required = list(dict.fromkeys(required))
    # A source whose call failed is unknown in the line, and the other
    # source still counts. GitHub answers no rule and an empty list where the
    # base requires nothing.
    unread = ["%s %s" % (name, unknown_value(reason)) for name, reason in
              (("classic rules", rules_reason), ("rulesets", sets_reason)) if reason]
    if not required and not unread:
        return "host rule: nothing required"
    return "host rule: " + ", ".join(required + unread)


def plan_header(text):
    """Return the header values of a plan by key, from the first line that names each key."""
    values = {}
    for line in text.splitlines()[:PLAN_HEADER_LINES]:
        key, sep, value = line.partition(":")
        if sep and key in PLAN_KEYS and key not in values:
            values[key] = value.strip()
    return values


def plan_of(name, text):
    """Return a plan as a mapping: its file name and its header values by key."""
    return {"file": name, **plan_header(text)}


def section_headings(text):
    """Return the second-level headings of a Markdown text outside its code fences."""
    headings, fenced = [], False
    for line in text.splitlines():
        if line.startswith(("```", "~~~")):
            fenced = not fenced
        elif not fenced and line.startswith("## "):
            headings.append(line[3:].strip())
    return headings


def format_root_agents(text):
    if text is None:
        return "root AGENTS.md: none"
    return "root AGENTS.md: " + (", ".join(section_headings(text)) or "no sections")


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


def adders(log):
    """Return the email of whoever added each path, from `git log --format=%x00%ae --name-only`.

    git lists the newest commit first, so a path added twice keeps its last addition.
    """
    added, email = {}, None
    for line in log.splitlines():
        if line.startswith("\0"):
            email = line[1:].strip().lower()
        elif line.strip():
            added.setdefault(line.strip(), email)
    return added


def format_records(folder, records, added, email):
    if folder is None:
        return "records: none"
    if not email:
        return "records: %s/ %d (unknown by you: no user.email)" % (folder, len(records))
    mine = sum(1 for r in records if added.get(r) == email.lower())
    return "records: %s/ %d (%d by you)" % (folder, len(records), mine)


def submodule_count(text):
    return sum(1 for line in text.splitlines() if line.strip().startswith("[submodule "))


def note_case(note):
    """Return which note exists: "current", "earlier" or "none"."""
    if note.text is not None:
        return "current"
    if note.earlier_text is not None:
        return "earlier"
    return "none"


def note_line(note):
    """Return the local note's line: where it is and whether git ignores it, without its text."""
    case = note_case(note)
    if case == "current":
        return "local note: %s (excluded %s)" % (note.path, note.excluded)
    if case == "earlier":
        return "local note: none (earlier note at %s)" % note.earlier_path
    return "local note: none"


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


# The query reads at most 100 classic rules, the most that GitHub gives for
# one page, and a repository with more loses the rest.
PROTECTION_QUERY = """
query($owner: String!, $name: String!) {
  repository(owner: $owner, name: $name) {
    branchProtectionRules(first: 100) { nodes {
      pattern databaseId requiresStatusChecks requiredStatusCheckContexts
      requiresApprovingReviews requiredApprovingReviewCount requiresCodeOwnerReviews requiresConversationResolution
      requiresCommitSignatures requiresLinearHistory } }
  }
}"""


def read_host_rule(call, repo, base):
    """Return the `host rule:` line of the base, read from GitHub's classic
    protection rules and from the rulesets of the base."""
    if base is None:
        return unknown("host rule", "base unknown")
    owner, name = repo.split("/")
    data, rules_reason = graphql(call, PROTECTION_QUERY, owner=owner, name=name)
    connection = dig(data, "repository", "branchProtectionRules")
    rules = nodes(connection) if isinstance(connection, dict) else None
    # An answer without the list of rules, such as one without the
    # repository, says nothing about the base, so it counts as a call that
    # failed and not as a base without rules.
    if rules is None and rules_reason is None:
        rules_reason = "gh returned no protection rules"
    # GitHub reads a base with a `/` in this path as one branch name: for
    # `release/1.95` it answers the rulesets of that branch.
    sets, sets_reason = gh_json(call, "api", "repos/%s/rules/branches/%s" % (repo, base))
    # GitHub answers a list of rules, and any other answer counts as a call
    # that failed.
    if sets is not None and not isinstance(sets, list):
        sets, sets_reason = None, "gh returned no list"
    return format_host_rule((rules, rules_reason), (sets, sets_reason), base)


MINE_QUERY = """
query($open: String!, $merged: String!) {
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
  } } }
  merged: search(query: $merged, type: ISSUE, first: %d) { nodes { ... on PullRequest {
    reviews(states: APPROVED, first: 20) { nodes { author { login } } }
  } } }
}""" % (OPEN_PR_LIMIT, APPROVAL_SAMPLE)


def read_open_and_merged(call, open_query, merged_query):
    """Return (data, None) of the open and merged pull requests, or (None, reason).

    GitHub computes a pull request's merge state when it is first asked for it
    and answers UNKNOWN until then, so a query that meets UNKNOWN runs once more.
    """
    data, reason = graphql(call, MINE_QUERY, open=open_query, merged=merged_query)
    if data and any(pr.get("mergeStateStatus") == "UNKNOWN" for pr in nodes(data.get("open"))):
        again, _ = graphql(call, MINE_QUERY, open=open_query, merged=merged_query)
        data = again or data
    return data, reason


def read_mine(call, repo):
    """Return ((the open pull requests, the approvals line), None), or (None, reason)."""
    scope = "repo:%s is:pr author:@me " % repo
    data, reason = read_open_and_merged(call, scope + "is:open sort:created-asc",
                                        scope + "is:merged sort:created-desc")
    if data is None:
        return None, reason
    login = dig(data, "viewer", "login") or ""
    pulls = [pull_request(pr, login) for pr in nodes(data.get("open"))]
    return (pulls, format_approvals(nodes(data.get("merged")))), None


def read_my_pull_requests(call, repo):
    """Return (the signed-in user's last pull requests here, None), or (None, reason).

    Each pull request holds its number, its head branch and its state.
    """
    prs, reason = gh_json(call, "pr", "list", "-R", repo, "--state", "all", "--author", "@me",
                          "--limit", str(PR_LIST_LIMIT), "--json", "number,headRefName,state")
    return (prs, None) if isinstance(prs, list) else (None, reason or "gh returned no list")


def read_pr_heads(call, repo, since):
    """Return (the heads of anyone's pull requests updated in the window, None), or (None, reason).

    The window is the one the picks are counted in, because a branch with
    commits in it updated its pull request in it too. A fixed number of pull
    requests reaches back less than 90 days in a busy repository, and the
    branches of older rebase merges then carry the base's subjects.
    """
    prs, reason = gh_json(call, "pr", "list", "-R", repo, "--state", "all",
                          "--search", "updated:>=" + since, "--limit", str(SEARCH_LIMIT),
                          "--json", "headRefName")
    if not isinstance(prs, list):
        return None, reason or "gh returned no list"
    return {p.get("headRefName") for p in prs if isinstance(p, dict)}, None


def read_local_branches(call, base):
    out, reason = git_out(call, "for-each-ref", "--format=%(refname)", "refs/heads")
    if out is None:
        return None, reason
    prefix = "refs/heads/"
    names = [line[len(prefix):] for line in out.splitlines() if line.startswith(prefix)]
    return [n for n in names if n != base], None


def read_branch_log(call, base, name, since):
    """Return (date, subject) of each commit of origin's branch in the window, not on the base."""
    out, _ = git_out(call, "log", "--no-merges", "--since=" + since, "--format=%cs%x00%s",
                     "refs/remotes/origin/%s..refs/remotes/origin/%s" % (base, name))
    return [tuple(line.split("\0", 1)) for line in (out or "").splitlines() if "\0" in line]


def candidate_branches(refs, pr_heads, base, since):
    """Return the branches of origin whose picks are counted: each one with a
    commit in the window that is no head of a pull request, other than the
    base.

    refs is the output of `git for-each-ref` with a branch and its date per
    line, separated by a zero byte.
    """
    prefix = "refs/remotes/origin/"
    tips = [line.split("\0") for line in refs.splitlines()
            if line.startswith(prefix) and "\0" in line]
    return [ref[len(prefix):] for ref, date in tips
            if date >= since and ref[len(prefix):] not in pr_heads | {base, "HEAD"}]


def read_release_candidates(call, pool, base, heads, since):
    """Return the release candidates line, from the base and (pull request heads, reason).

    A candidate is a branch of origin other than the base that is the head of
    no pull request updated in the window and holds picks from the base in it.
    A branch whose tip is older than the window holds no commit in it, so its
    log is not read.
    """
    pr_heads, heads_reason = heads
    if base is None or pr_heads is None:
        return unknown("release candidates", heads_reason or "base unknown")
    refs, reason = git_out(call, "for-each-ref", "--format=%(refname)%00%(committerdate:short)",
                           "refs/remotes/origin")
    subjects, subjects_reason = git_out(call, "log", "--no-merges", "--format=%s",
                                        "refs/remotes/origin/" + base)
    if refs is None or subjects is None:
        return unknown("release candidates", reason or subjects_reason)
    names = candidate_branches(refs, pr_heads, base, since)
    logs = dict(zip(names, pool.map(lambda n: read_branch_log(call, base, n, since), names)))
    return format_release_candidates(release_candidates(logs, set(subjects.splitlines())))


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
    paths, reason = git_out(call, "ls-files", "-z")
    if paths is None:
        return None, reason
    return record_folder([p for p in paths.split("\0") if p]), None


def read_records(call):
    """Return the records line: the record folder, its records, and how many of them you added."""
    found, reason = read_record_folder(call)
    if found is None:
        return unknown("records", reason)
    folder, records = found
    if folder is None:
        return format_records(None, [], {}, None)
    # Without --no-renames, a record that was renamed shows as a rename and not as an addition.
    log, _ = git_out(call, "log", "--no-renames", "--diff-filter=A", "--format=%x00%ae",
                     "--name-only", "--", folder)
    email, _ = git_out(call, "config", "user.email")
    return format_records(folder, records, adders(log or ""), (email or "").strip())


def read_docs(call, top):
    """Return the records, root AGENTS.md and submodules lines of the checkout."""
    return [read_records(call),
            format_root_agents(read_file(os.path.join(top, "AGENTS.md"))),
            "submodules: %d" % submodule_count(read_file(os.path.join(top, ".gitmodules")) or "")]


def read_plans(folder):
    """Return (the plans, the seed reports, None) of the plans folder, or
    ([], [], reason) where it cannot be read. A folder that does not exist yet
    holds no plan."""
    try:
        names = sorted(n for n in os.listdir(folder) if os.path.isfile(os.path.join(folder, n)))
    except FileNotFoundError:
        names = []
    except OSError as e:
        return [], [], "%s: %s" % (folder, e.strerror or e)
    plans = [plan_of(n, read_file(os.path.join(folder, n)) or "")
             for n in names if n.endswith(PLAN_SUFFIX)]
    return plans, [n for n in names if n.endswith(SEED_SUFFIX)], None


def names_unit(text, unit):
    """Return whether the first line of text is `Unit: <unit>`. text is None
    for a file that could not be read, which names no unit."""
    return (text or "").splitlines()[:1] == [UNIT_LINE % unit]


def waiting_units(names, read):
    """Return the units with a handed file, in the order of names, the names
    of the lessons folder's files. read is a function that returns the text
    of one file by its name, or None."""
    units = [n[: -len(HANDED_SUFFIX)] for n in names if n.endswith(HANDED_SUFFIX)]
    # The record of a unit `x-handed` is `x-handed.md`, so only a first line
    # `Unit: x` makes the file the handed file of `x`.
    return [u for u in units if names_unit(read(u + HANDED_SUFFIX), u)]


def read_waiting(folder):
    """Return (the units with a handed file in the lessons folder, in the
    order of their files, None), or (None, reason) where the folder cannot be
    read. A folder that does not exist yet holds no handed file."""
    try:
        names = sorted(os.listdir(folder))
    except FileNotFoundError:
        return [], None
    except OSError as e:
        return None, "%s: %s" % (folder, e.strerror or e)
    return waiting_units(names, lambda n: read_file(os.path.join(folder, n))), None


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


def is_excluded(call, main):
    """Return whether git ignores the local note in the main checkout, as exclude_state gives it.

    The exclude file, a `.gitignore` line and the global excludes all count.
    """
    # The main checkout's `.gitignore` decides, also when the stage runs in a
    # linked worktree whose branch has another one.
    return exclude_state(call("git", "-C", main, "check-ignore", "-q", NOTE_PATH))


def read_note(call, checkout):
    """Return the local note of the main checkout, which every worktree shares."""
    path = os.path.join(checkout.main, NOTE_PATH)
    earlier = os.path.join(checkout.main, EARLIER_NOTE_PATH)
    return Note(path, read_file(path), is_excluded(call, checkout.main), earlier,
                read_file(earlier))


# ---------------------------------------------------------------------------
# The State
# ---------------------------------------------------------------------------

def owner_line(login, repo):
    """Return the ownership line from (login, reason)."""
    who, reason = login
    if who is None:
        return unknown("owner", reason)
    return "owner: " + ("own" if is_own(who, repo) else "shared")


def history_lines(merged):
    """Return the merge lines and the recent lines from (merged pull requests, reason)."""
    prs, reason = merged
    if prs is None:
        return [unknown("merge", reason), unknown("merge style", reason),
                unknown("recent", reason)]
    return [format_merge(prs), format_merge_style(prs)] + recent_lines(prs)


def item_keys_line(merged):
    prs, reason = merged
    return unknown("item keys", reason) if prs is None else format_item_keys(prs)


def label_values(lines):
    """Group `label: value` lines by their label, in the order of the lines."""
    values = {}
    for line in lines:
        # A line is cut at its first colon and space, so that a value may
        # hold a colon, as the title of a pull request does.
        label, _, value = line.partition(": ")
        values.setdefault(label, []).append(value)
    return values


def counted_against(plan_base, base):
    """Return the ref that the commits of a plan's branch are counted
    against: origin's base, or the local branch of the issue it stacks on,
    which may not be pushed."""
    if plan_base == base:
        return "refs/remotes/origin/" + base
    return "refs/heads/" + plan_base


def count_ranges(branches, plans, base):
    """Return the range of commits to count for each local branch of a plan,
    by the branch's name."""
    bases = {p.get("Branch"): p.get("Base") for p in plans if p.get("Branch") and p.get("Base")}
    return {b["name"]: "%s..refs/heads/%s" % (counted_against(bases[b["name"]], base), b["name"])
            for b in branches if b["local"] and b["name"] in bases and base}


def with_counts(call, branches, plans, base):
    """Return branches with the count of commits of each plan's branch over the plan's base."""
    ranges = count_ranges(branches, plans, base)
    counted = []
    for b in branches:
        if b["name"] in ranges:
            out, _ = git_out(call, "rev-list", "--count", ranges[b["name"]])
            b = {**b, "commits": int(out) if out and out.strip().isdigit() else None}
        counted.append(b)
    return counted


def scout_models(installs, user_models):
    """Return the model line of each role of the scouts, and the roles
    without a model per installed agent, from the installed agents' defaults
    and the user's models."""
    lines = {r: role_models.model_line(r, installs, user_models) for r in SCOUT_ROLES}
    return lines, role_models.roles_without_model(installs, user_models)


def held_and_gone(plans, local_branches, worktrees):
    """Return the worktree that holds each branch, and the plans' branches
    that are gone from this clone, as after their merge."""
    held = {t.branch: t.path for t in worktrees if t.branch}
    gone = [p["Branch"] for p in plans if p.get("Branch") and p["Branch"] not in local_branches]
    return held, gone


def read_state(call, pool, checkout, github, home, since):
    """Read everything the seed acts on and return it as a State.

    github is (host, "owner/repo") of origin. The network calls start first
    and run side by side, and the local reads run while they wait.
    """
    host, repo = github
    fetch = pool.submit(call, "git", "fetch", "--quiet", "origin")
    login = pool.submit(read_login, call)
    tracker = pool.submit(read_tracker, call, repo, since)
    mine = pool.submit(read_mine, call, repo)
    my_prs = pool.submit(read_my_pull_requests, call, repo)
    heads = pool.submit(read_pr_heads, call, repo, since)
    # The base is read before the call that needs it: from origin's HEAD at
    # once, or from GitHub, which costs one call in turn.
    base, base_reason = read_base(call, repo)
    merged = pool.submit(read_merged, call, repo, base)
    # What the host requires on the base is read once the base is known,
    # beside the merged pull requests.
    host_rule = pool.submit(read_host_rule, call, repo, base)
    tree = read_tree(call)
    local_branches, branches_reason = read_local_branches(call, base)
    plans, seed_reports, plans_reason = read_plans(plans_dir(home, host, repo))
    waiting, waiting_reason = read_waiting(lessons_dir(home, host, repo))
    docs = read_docs(call, checkout.top)
    note = read_note(call, checkout)
    # A file of models that cannot be read raises RoleError, which
    # `state_or_stop` turns into a Stop with the file's path, because the
    # scouts and the step `models` both need the file.
    installs, user_models = role_models.read_models(home)
    model_lines, unset = scout_models(installs, user_models)
    # The same manifest records the handover tools, and a manifest that
    # cannot be read stops the stage as above.
    tools = handover_tools.read_handover_tools(home)
    fetched = fetch.result()
    # A list that could not be read stays None, so that it shows as unknown
    # and not as empty.
    pulls_and_approvals, mine_reason = mine.result()
    pulls, approvals = pulls_and_approvals or (None, unknown("approvals", mine_reason))
    branches = None
    if local_branches is not None:
        prs = my_prs.result()[0]
        held, gone = held_and_gone(plans, local_branches, checkout.worktrees)
        # A plan's branch that is gone from this clone still has its pull
        # request, so that its stage shows. It is no local branch, and so no
        # leftover.
        branches = (branch_entries(local_branches, held, prs)
                    + [{**b, "local": False} for b in branch_entries(gone, {}, prs)])
        # The counts run after the plans and the branches are read, each
        # against the ref that `counted_against` gives for the plan's base.
        branches = with_counts(call, branches, plans, base)
    lines = ([format_checkout(checkout.top, checkout.main), "github: " + repo, "host: " + host]
             + state_lines(home, host, repo)
             + [owner_line(login.result(), repo),
                "base: " + base if base else unknown("base", base_reason),
                read_sync(call, base, fetched)]
             + tree + history_lines(merged.result()) + [read_ci(checkout.top, merged.result())]
             + [host_rule.result()]
             + tracker.result()
             + [item_keys_line(merged.result()),
                read_release_candidates(call, pool, base, heads.result(), since), approvals]
             + docs + [note_line(note)]
             + [unknown(label, reason) for label, reason in
                (("branch", branches_reason), ("plan", plans_reason),
                 ("pull request", mine_reason), ("handed files", waiting_reason))
                if reason])
    return State(label_values(lines), plans, seed_reports, branches, pulls, note, model_lines,
                 unset, tools, waiting)


def state_or_stop(cwd, home, today, execute=run):
    """Return the State of the repository that cwd is in, or a Stop where the stage cannot run.

    A failure of the read itself is a Stop too, with its reason. The calls
    after the origin is known run with its host, as runner says.
    """
    try:
        checkout, stop = read_checkout(runner(cwd, execute=execute), home)
        if stop:
            return Stop(stop)
        github = read_github(runner(cwd, execute=execute))
        if github is None:
            return Stop(NO_GITHUB)
        call = runner(cwd, host=github[0], execute=execute)
        with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
            return read_state(call, pool, checkout, github, home, since_date(today))
    # The stage prints the reason as its one step, where a traceback would
    # reach the model as text to act on.
    except Exception as e:
        return Stop(failure("%s: %s" % (type(e).__name__, e)))


def to_json(state):
    """Return the State as a mapping that `json` can write."""
    return {**state._asdict(), "note": state.note._asdict()}


def from_json(data):
    """Return the State that `to_json` wrote."""
    return State(**{**data, "note": Note(**data["note"])})
