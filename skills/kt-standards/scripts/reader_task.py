#!/usr/bin/env python3
"""Write the task of one reader of the katai standards into a file.

    reader_task.py read SCOPE K [--whole] --out FILE
    reader_task.py read-explanation SCOPE --out FILE
    reader_task.py audit SCOPE [--lines] [--plan P] [--focus code|tests] [--also PATH]... --out FILE
    reader_task.py attack-build RANGE --out FILE

SCOPE is a range `<base>...<rev>` or a path. For a read it may also be
several paths joined by commas, and K is the number of one part of it, as the
part list `change_parts.py` beside this script cuts it. `--whole` puts the
whole scope into part 1, and K must then be 1, because the part list refuses
any other part. For `read-explanation`, SCOPE is the path of one text that
explains how a change works, such as a review that the build writes outside
the checkout. The reader reads that text and opens the code it shows in the
checkout of the working directory. The part list does not cut such a text,
because it refuses a path that names no file of the checkout. An audit
without `--focus` covers comments and documents, and `--focus code` or
`--focus tests` covers code or tests.

A reader is a subagent that starts with a fresh context: the cold reader, the
auditor or the attacker. The script puts the reader's task together from the
fragments in `tasks/` beside this folder, fills in what the reader is to see,
such as the spans of a part or the output of the step check
`check_steps.py`, and writes the task into the file that `--out` names.
Where the reader reads a file that the session changes again, such as a
plan, the script also writes a copy of that file beside the task, named by
`input_path`. It then prints four lines: the task's file, the subagent's
name, the line that `role_models.py` beside this script gives for the judge
role, which names each installed agent's model for it, and the one line that
the caller passes to the reader.

A call that cannot work, such as a range that git does not know or a file of
models that cannot be read, exits 2 with one line `reader_task: <reason>` on
stderr, writes no file and prints no line that starts a reader.
"""

import os
import re
import subprocess
import sys
from collections import namedtuple

from check_steps import classify_words
from one_line_usage import OneLineParser
from role_models import RoleError, read_model_line

SCRIPTS = os.path.dirname(os.path.abspath(__file__))
STANDARDS = os.path.dirname(SCRIPTS)
TASKS = os.path.join(STANDARDS, "tasks")
# The one line a caller passes to a reader, here and in the task scripts of
# the plan and merge stages. It names the file and adds no word of the
# caller's, because a reader is useful only while it does not know what the
# author knows.
PROMPT = "Read {path} and do what it says. Your last message is your answer."
# Each reader judges a change or a plan, so each runs on the model of the
# judge role (ADR-0018).
READER_ROLE = "judge"
# The pattern of `fill` in `install.py`, the installer at the root of katai's
# clone. Any text between two pairs of braces counts as a placeholder, so
# that `fill` refuses a misspelled name. The skills hold no module that they
# share with the installer, so this file keeps its own copy, and FillTest of
# test_reader_task.py holds the two against each other.
PLACEHOLDER = re.compile(r"\{\{([^{}]*)\}\}")


class TaskError(Exception):
    """Says why a task cannot be written, in the one line the caller reads."""


def fill(text, placeholders):
    """Replace each `{{name}}` in text by the text that placeholders holds for that name.

    Raises TaskError that names the placeholder when placeholders has no such
    name.
    """
    def value(m):
        if m.group(1) not in placeholders:
            raise TaskError("unknown placeholder {{%s}}" % m.group(1))
        return placeholders[m.group(1)]

    return PLACEHOLDER.sub(value, text)


def diff_outline(diff, with_removed):
    """Return the lines of a `git diff -U0` that name a changed file or a
    changed span.

    with_removed also keeps each removed line, which the attacker reads.
    """
    kept = []
    in_header = False
    for line in diff.splitlines():
        if line.startswith("diff --git "):
            in_header = True
        # A `+++ ` line names the file as it is on disk only before the first
        # hunk of that file, because an added line `++ x` prints as `+++ x`.
        elif line.startswith("+++ ") and in_header:
            kept.append(line)
        # A `@@ ` line names a span of the file, and it ends the file's header.
        elif line.startswith("@@ "):
            in_header = False
            kept.append(line)
        # with_removed keeps each line that opens with `-`. The old name of a
        # file, `--- a/<path>`, is one of them, and it tells the attacker
        # which file a removed line came from where a file was renamed.
        elif line.startswith("-") and with_removed:
            kept.append(line)
    return "\n".join(kept)


# One call of the script: what `parse_args` read, and whether its scope is a
# range. `main` asks that once, and `fragments_of_audit`,
# `placeholders_of_audit` and `placeholders_of_attack` read the answer.
Request = namedtuple("Request", "args scope_is_range")


def scope_is_range(scope):
    """Return whether the scope is a range and no path, by the rule of the step check."""
    # `classify_words` of the step check answers, so that both scripts read
    # one scope alike. It looks at the disk, because an existing file is a
    # path also when its name looks like a range. A scope that is neither,
    # such as a misspelled path, counts as no range, and the next step of its
    # kind of task refuses it: the part list for a read, the step check for
    # an audit, and `placeholders_of_attack` for an attack.
    ranges, _, _ = classify_words([scope])
    return bool(ranges)


def words_of_audit(scope, changed_only, plan, focus, also):
    """Return the caller's words as the auditor reads them: the scope, then
    each option in the form `key: value`, with `lines` for changed_only."""
    words = [scope]
    if changed_only:
        words.append("lines")
    if plan:
        words.append("plan: " + plan)
    if focus:
        words.append("focus: " + focus)
    if also:
        words.append("also: " + " ".join(also))
    return " ".join(words)


def fragments_of_read(request):
    """Return the fragments of a cold read's task, which are the same for a
    range and for paths."""
    return ["read", "read-rows"]


def fragments_of_read_explanation(request):
    """Return the fragments of the task of a cold read of a text that explains a change."""
    return ["read-explanation", "read-rows"]


def fragments_of_audit(request):
    """Return the fragments of an audit's task, by its scope, its focus and its plan."""
    args = request.args
    # The head of the task, "audit", comes first, and "audit-range", the
    # changed lines, follows it only for a range, because a path has none.
    head = ["audit"] + (["audit-range"] if request.scope_is_range else [])
    # An audit of code or tests takes the fragment "audit-code" alone, also
    # with a plan, because that fragment says what of the plan it reads and
    # how it answers.
    if args.focus:
        return head + ["audit-code"]
    # Comments and documents take "What you read", "The checks" and, with a
    # plan, the reconciliation, and then the form of their answer.
    reconcile = ["audit-reconcile"] if args.plan else []
    return head + ["audit-comments", "audit-checks"] + reconcile + ["audit-answer"]


def fragments_of_attack(request):
    """Return the fragments of the task of an attack on a built change."""
    return ["attack-build"]


def task_text(fragments, placeholders, texts):
    """Return the task: the texts of its fragments in order, each filled from placeholders."""
    return "\n\n".join(fill(texts[f].strip("\n"), placeholders) for f in fragments) + "\n"


def dispatch_lines(subagent, model_line, out):
    """Return what the caller needs to start a subagent: the task's file, the
    subagent's name, the model line and the one line to pass."""
    return "task: %s\nsubagent: %s\n%s\nprompt: %s\n" % (
        out, subagent, model_line, PROMPT.format(path=out))


# Matches a task's file name. The copy of its input puts `-input` in place of
# the last `-task`, before `.md` or before a part's `-<n>.md`. The greedy
# first group leaves that last `-task` to the mark.
TASK_NAME = re.compile(r"(.*)-task(-[0-9]+)?\.md")


def input_path(task):
    """Return the path of the copy of a reader's input beside the task at path
    task: the path with its last `-task` before `.md` or before `-<n>.md`
    replaced by `-input`, or `-input` before `.md` where the name holds no
    such `-task`."""
    folder, name = os.path.split(task)
    # Only the file name is matched, because a folder of the path may hold
    # `-task` too.
    m = TASK_NAME.fullmatch(name)
    if m:
        return os.path.join(folder, "%s-input%s.md" % (m.group(1), m.group(2) or ""))
    stem, ext = os.path.splitext(name)
    return os.path.join(folder, stem + "-input" + ext)


def write_task(out, text, source):
    """Write the task's text at out, and where source names a file, a copy of
    it at `input_path(out)`. Where a read or a write fails, it leaves no new
    file and keeps the files of an earlier round, and raises the OSError. A
    move of the copy that fails after the task moved is the one exception: it
    leaves the new task beside the copy of the earlier round."""
    # The input is read before anything is written, so that a source that
    # cannot be read leaves no file.
    data = None
    if source:
        with open(source, "rb") as f:
            data = f.read()
    # The unit's `checks/` folder does not exist before the unit's first
    # reader runs.
    os.makedirs(os.path.dirname(os.path.abspath(out)), exist_ok=True)
    files = [(out, text.encode("utf-8"))]
    # The session changes the plan or How it works again within the same
    # step, after the reader read it, so the copy keeps the text the answer
    # speaks of.
    if data is not None:
        files.append((input_path(out), data))
    # Each file is written beside its place first and moved there only once
    # every file is written, so a failed write leaves no partial file. The
    # task moves first. Where a folder stands at the task's path, that move
    # fails, and the copy of the earlier round stays where it was.
    temps = []
    try:
        for path, content in files:
            temps.append(path + ".part")
            with open(temps[-1], "wb") as f:
                f.write(content)
        for path, _ in files:
            os.replace(path + ".part", path)
    except OSError:
        for t in temps:
            if os.path.exists(t):
                os.remove(t)
        raise


def run_for_output(argv, passing, with_stderr):
    """Run a command and return what it printed.

    Raises TaskError with the command's last line on stderr when its exit
    status is not in passing.
    """
    done = subprocess.run(argv, capture_output=True, text=True)
    if done.returncode not in passing:
        lines = done.stderr.strip().splitlines()
        raise TaskError(lines[-1] if lines else "%s exited %d" % (argv[0], done.returncode))
    # The step check prints all its `skipped` lines on stderr before its first
    # finding on stdout, and the task explains them, so they come first here
    # too.
    return done.stderr + done.stdout if with_stderr else done.stdout


def git_diff(scope):
    """Return `git diff -U0` of a range, or raise TaskError where git does not know it."""
    return run_for_output(["git", "diff", "-U0", "--no-color", scope],
                          passing=(0,), with_stderr=False)


def checkout_top():
    """Return the top folder of the checkout of the working directory, which
    each task names as the root of its paths.

    Raises TaskError where the working directory is in no checkout.
    """
    # A reader starts in the session's project folder, which may be another
    # checkout than the one that holds the change. The build runs this script
    # in the unit's worktree, so the working directory holds the change.
    return run_for_output(["git", "rev-parse", "--show-toplevel"], passing=(0,),
                          with_stderr=False).strip()


def placeholders_of_read(request):
    """Return the texts that a cold read's task holds: the scope, the part, its spans
    and the top folder of the checkout."""
    args = request.args
    script = os.path.join(SCRIPTS, "change_parts.py")
    # The part list exits 2 with one line on stderr for a scope or a part it
    # refuses, so a spans text never holds an error.
    spans = run_for_output(["python3", script, args.scope, str(args.part)]
                           # The whole scope goes into part 1, for the one
                           # reader of the second round of `checks.md`, step 4.
                           + (["--whole"] if args.whole else []),
                           passing=(0,), with_stderr=False)
    return {"scope": args.scope, "part": str(args.part), "spans": spans.strip("\n"),
            "checkout": checkout_top()}


def placeholders_of_read_explanation(request):
    """Return the texts that the task of a cold read of an explanation holds:
    the absolute path of the explanation and the top folder of the checkout.

    Raises TaskError where the explanation is no file, before the task is
    written.
    """
    # The reader starts in the session's project folder, which may be another
    # folder than the one the script ran in, so a relative path would name
    # another file there.
    path = os.path.abspath(request.args.scope)
    # A reader given a path that does not exist finds nothing to stop at and
    # answers as if it had read the text, so the call is refused here.
    if not os.path.isfile(path):
        raise TaskError("the explanation %s is no file" % request.args.scope)
    return {"explanation": path, "checkout": checkout_top()}


def placeholders_of_audit(request):
    """Return the texts that an audit's task holds: the caller's words, the
    outline of a range's diff, the step check's output, the folder of the
    standards and the top folder of the checkout."""
    args = request.args
    script = os.path.join(SCRIPTS, "check_steps.py")
    # `--warn` adds the warnings W1 to W3, which the auditor judges, and
    # `--words` reads the scope from
    # the caller's words. The step check passes 0 and 1, because a finding
    # is part of the answer and no failure.
    step_check = run_for_output(["python3", script, "--warn", "--words", args.scope],
                                passing=(0, 1), with_stderr=True)
    texts = {
        "words": words_of_audit(args.scope, args.changed_only, args.plan, args.focus, args.also),
        "step_check": step_check.strip("\n"),
        "standards": STANDARDS,
        "checkout": checkout_top(),
    }
    # A path has no changed lines, and its task holds no fragment that names
    # them, so git is asked only for a range.
    if request.scope_is_range:
        texts["diff_outline"] = diff_outline(git_diff(args.scope), with_removed=False)
    return texts


def attack_texts(scope, diff):
    """Return the texts that an attack's task holds: the range and the
    outline of its diff with the removed lines.

    Raises TaskError for a range that changes nothing, because the attack
    reads a built change.
    """
    outline = diff_outline(diff, with_removed=True)
    if not outline:
        raise TaskError("no changed lines in %s" % scope)
    return {"scope": scope, "diff_outline": outline}


def placeholders_of_attack(request):
    """Return the texts that an attack's task holds, as `attack_texts` gives
    them for the diff of the range, with the top folder of the checkout.

    Raises TaskError for a scope that is no range, before git is asked.
    """
    scope = request.args.scope
    if not request.scope_is_range:
        raise TaskError("the attack reads a range, and %s is none" % scope)
    return {**attack_texts(scope, git_diff(scope)), "checkout": checkout_top()}


def no_input(request):
    """Return None, because the reader of a range reads git, which keeps the
    commits."""
    return None


def input_of_audit(request):
    """Return the file that an audit's reader reads and that the session may
    change after the audit: its scope where the scope is one file, else its
    plan, else None."""
    args = request.args
    if os.path.isfile(args.scope):
        return args.scope
    return args.plan


def input_of_read_explanation(request):
    """Return the text of How it works that the cold reader reads."""
    return request.args.scope


# The arguments of each kind of task, each as the names and the options that
# `add_argument` takes. `parse_args` adds `--out` to every one.
READ_ARGUMENTS = (
    (("scope",), {}),
    (("part",), {"type": int}),
    (("--whole",), {"action": "store_true"}),
)
AUDIT_ARGUMENTS = (
    (("scope",), {}),
    (("--lines",), {"dest": "changed_only", "action": "store_true"}),
    (("--plan",), {}),
    (("--focus",), {"choices": ("code", "tests")}),
    (("--also",), {"action": "append", "default": []}),
)
# The arguments of a kind of task that takes its scope alone: the range of an
# attack and the path of an explanation.
SCOPE_ARGUMENTS = ((("scope",), {}),)

# The kinds of task. The keys are the sub-commands, and `parse_args` and
# `main` read this table and hold no other list of them.
# `input_of` gives the file the reader reads, which `write_task` copies beside
# the task.
TaskKind = namedtuple("TaskKind", "subagent arguments fragments placeholders input_of")
TASK_KINDS = {
    "read": TaskKind("kt-cold-reader", READ_ARGUMENTS, fragments_of_read, placeholders_of_read,
                     no_input),
    # The cold reader reads an explanation as it reads a change, and only its
    # task differs.
    "read-explanation": TaskKind(
        "kt-cold-reader", SCOPE_ARGUMENTS, fragments_of_read_explanation,
        placeholders_of_read_explanation, input_of_read_explanation
    ),
    "audit": TaskKind("kt-auditor", AUDIT_ARGUMENTS, fragments_of_audit, placeholders_of_audit,
                      input_of_audit),
    "attack-build": TaskKind(
        "kt-attacker", SCOPE_ARGUMENTS, fragments_of_attack, placeholders_of_attack, no_input
    ),
}


def parse_args(argv):
    """Parse the kind of task, its scope and options, and `--out`."""
    p = OneLineParser(prog="reader_task.py", description="Write the task of a reader.")
    sub = p.add_subparsers(dest="kind", required=True)
    for kind, row in TASK_KINDS.items():
        k = sub.add_parser(kind)
        for names, options in row.arguments:
            k.add_argument(*names, **options)
        k.add_argument("--out", required=True, help="the file that the task is written into")
    return p.parse_args(argv)


def read_fragments(names):
    """Return the text of each named fragment of `tasks/`."""
    texts = {}
    for name in names:
        with open(os.path.join(TASKS, name + ".md")) as f:
            texts[name] = f.read()
    return texts


def main(argv=None, home=None):
    """Write the task's file, print the lines that start its reader, and
    return the exit status.

    home is the folder below which the models of the roles are read, the
    user's home where it is None. Returns 2 with one line
    `reader_task: <reason>` on stderr when the task cannot be written. A
    usage error exits 2 the same way, from the parser.
    """
    args = parse_args(sys.argv[1:] if argv is None else argv)
    home = os.path.expanduser("~") if home is None else home
    kind = TASK_KINDS[args.kind]
    request = Request(args, scope_is_range(args.scope))
    try:
        fragments = kind.fragments(request)
        text = task_text(fragments, kind.placeholders(request), read_fragments(fragments))
        lines = dispatch_lines(kind.subagent, read_model_line(READER_ROLE, home), args.out)
        # The file is written only after the task and the model line are
        # computed, so that a wrong call or a file of models that cannot be
        # read leaves no task and prints no line that starts a reader.
        write_task(args.out, text, kind.input_of(request))
    except (TaskError, RoleError, OSError) as e:
        print("reader_task: %s" % e, file=sys.stderr)
        return 2
    sys.stdout.write(lines)
    return 0


if __name__ == "__main__":
    sys.exit(main())
