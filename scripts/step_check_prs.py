#!/usr/bin/env python3
"""Run the step check over each open pull request of the signed-in user, for the merge stage.

The merge stage runs this script when it loads, with no argument. For each
open pull request of the signed-in user in this repository, oldest first, it
runs `check_steps.py` of the standards skill over the range
`<base>...<head>`, where `<base>` is the tip of the pull request's base branch
on origin and `<head>` the head commit that GitHub names, and prints one line,
`#<n> <head branch>: ` and the last line the check printed. That line counts
the findings when the check ran, and says why when it did not. The merge reads
it here, because CI does not run the check and a message that says the check
passed is a claim.

The script reads both commits from origin itself: the tip of the base with
`git ls-remote`, and each commit this clone does not hold with a `git fetch`
of that commit, which moves no branch and writes no ref. So its lines do not
depend on the `git fetch` of `repo_state.py`, which a stage may run before
this script, after it or beside it.

Where the repository is shared, the check judges only the lines that the range
adds or changes. It denies comments that cite the record folder by its path,
because a comment cites a record by its number, and the `(owner, <date>)`
mark, because a comment does not say who decided something.

The script reads the repository as `repo_state.py` does, prints that script's
line when a stage stops, always exits 0 and ends within 60 seconds.
"""

import concurrent.futures
import os
import re
import sys
import time

# Importing repo_state would otherwise write its compiled form into the plugin's folder.
sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import repo_state as rs  # noqa: E402

PLUGIN_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CHECK_STEPS = os.path.join(PLUGIN_ROOT, "skills", "kt-standards", "scripts", "check_steps.py")
OWNER_MARK = r"\(owner,"
# A commit's full SHA-1 or SHA-256 name. A value from GitHub or from origin is
# passed to git only in this form, so it can never read as an option.
COMMIT_NAME = re.compile(r"[0-9a-f]{40}|[0-9a-f]{64}")
# The prefix of git's names for the branches of a repository.
HEADS = "refs/heads/"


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
    base = tips.get(pr.get("baseRefName") or "")
    head = (pr.get("headRefOid") or "").lower()
    return base, (head if COMMIT_NAME.fullmatch(head) else None)


def unchecked_reason(pr, base, head, absent):
    """Return why the check cannot run over a pull request's two commits, or None when it can.

    absent maps each commit that this clone could not get to the reason.
    """
    if base is None:
        return "no branch %s on origin" % (pr.get("baseRefName") or "")
    if head is None:
        return "GitHub names no head commit"
    return absent.get(base) or absent.get(head)


def check_pull_request(call, pr, tips, absent, folder, shared):
    """Return the line of one pull request: the check's last line, or why it did not run."""
    base, head = pull_request_commits(pr, tips)
    reason = unchecked_reason(pr, base, head, absent)
    if reason:
        text = rs.unknown("step check", reason)
    else:
        text = last_line(call(sys.executable, "-B", CHECK_STEPS,
                              *check_arguments(base, head, folder, shared)))
    return "#%s %s: %s" % (pr.get("number"), rs.printable(pr.get("headRefName") or ""),
                           rs.printable(text))


def read_open_pull_requests(call, repo):
    """Return (the signed-in user's open pull requests here, None), or (None, reason).

    The oldest comes first, which puts the bottom of a stack before the pull
    requests on it.
    """
    prs, reason = rs.gh_json(call, "pr", "list", "-R", repo, "--state", "open", "--author", "@me",
                             "--limit", str(rs.PR_LIST_LIMIT),
                             "--json", "number,headRefName,baseRefName,headRefOid")
    if not isinstance(prs, list):
        return None, reason or "gh returned no list"
    return sorted((p for p in prs if isinstance(p, dict)),
                  key=lambda p: p.get("number") or 0), None


def read_tips(call, bases):
    """Return ({base: the commit of its tip on origin now}, None), or (None, reason).

    `git ls-remote` with no name lists every ref, so an empty set asks nothing.
    """
    names = sorted(b for b in bases if b)
    if not names:
        return {}, None
    out, reason = rs.git_out(call, "ls-remote", "origin", *[HEADS + b for b in names])
    return (None, reason) if out is None else (parse_tips(out, set(names)), None)


def missing(call, commits):
    """Return the commits among these that this clone does not hold."""
    return [c for c in sorted(commits)
            if rs.git_out(call, "cat-file", "-e", c + "^{commit}")[0] is None]


def fetch_commits(call, commits):
    """Fetch the commits that this clone does not hold, and return {commit: reason} of the rest.

    The fetch asks for each commit by its name, so it moves no branch of
    origin, takes no tag and writes no FETCH_HEAD.
    """
    lacking = missing(call, commits)
    if not lacking:
        return {}
    _, reason = rs.git_out(call, "fetch", "--quiet", "--no-tags", "--no-write-fetch-head",
                           "origin", *lacking)
    return {} if reason is None else {c: reason for c in missing(call, lacking)}


def check_lines(call, pool, prs, login, repo):
    """Return one line per pull request, from the commits on origin now."""
    tips, reason = read_tips(call, {p.get("baseRefName") or "" for p in prs})
    if tips is None:
        return [rs.unknown("step check", reason)]
    commits = {c for p in prs for c in pull_request_commits(p, tips) if c}
    absent = fetch_commits(call, commits)
    found, _ = rs.read_record_folder(call)
    folder = found[0] if found else None
    who, _ = login.result()
    # An unknown owner reads as shared, so the check never judges other people's lines.
    shared = who is None or not rs.is_own(who, repo)
    return list(pool.map(lambda pr: check_pull_request(call, pr, tips, absent, folder, shared),
                         prs))


def report(cwd, home, deadline, execute=rs.run):
    """Return one line per open pull request, or the one line the stage stops on."""
    checkout, stop = rs.read_checkout(rs.runner(cwd, deadline, execute=execute), home)
    if stop:
        return [stop]
    github = rs.read_github(rs.runner(cwd, deadline, execute=execute))
    if github is None:
        return [rs.NO_GITHUB]
    host, repo = github
    call = rs.runner(cwd, deadline, host=host, execute=execute)
    with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
        login = pool.submit(rs.read_login, call)
        prs, reason = read_open_pull_requests(call, repo)
        if prs is None:
            return [rs.unknown("step check", reason)]
        if not prs:
            return ["step check: no open pull request of yours"]
        at_top = rs.runner(checkout.top, deadline, host=host, execute=execute)
        return check_lines(at_top, pool, prs, login, repo)


def report_or_failure(cwd, home, deadline, execute=rs.run):
    """Return the lines of report, or one failure line, whatever went wrong on the way."""
    try:
        return report(cwd, home, deadline, execute)
    except Exception as e:  # the stage reads this line instead of a traceback
        return [rs.unknown("step check", rs.printable("%s: %s" % (type(e).__name__, e))
                           [:rs.REASON_CHARS])]


def main():
    """Print the lines and exit 0."""
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    deadline = time.monotonic() + rs.SCRIPT_SECONDS
    sys.stdout.write(rs.render(report_or_failure(os.getcwd(), os.path.expanduser("~"),
                                                 deadline)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
