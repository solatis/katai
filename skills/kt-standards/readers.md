# Starting a reader

`SKILL.md` beside this file shows the commands of `reader_task.py` under "The
checks that run in a subagent". This file says what the session does with
them. A reader reads none of it.

Each subagent has one of three roles. explore finds and reads, trace follows
code across files, and judge judges a plan or a change. Every reader runs in the judge
role. `scripts/role_models.py` gives the model line of a role, which lists
the model of that role for each installed agent.

The script prints four lines. `task:` names the file it wrote, which the
session keeps with the answer, and `subagent:` names the reader. `model:` is
the model line of the judge role, and `prompt:` holds the line for the
reader. Then the session starts the subagent that the `subagent:` line
names, on the model that the `model:` line gives for the coding agent the
session runs in. Where the line gives that agent the session's model, or says
that its role is still unset, the session passes no model. It passes the text
of the `prompt:` line as the subagent's whole task, with no other word. The
subagent sees none of the conversation, and its last message comes back to
the session. katai calls the three checks the cold read, the audit
and the attack.

- `read` takes the range of a change, or one or more paths joined by commas,
  and the number of one part. For paths, the parts hold the tracked files
  under them whole. The part list, `change_parts.py`, leaves out lock files,
  binary files and the files of skipped folders, for paths as for a range.
  It splits a range into parts of about 300 changed lines, and paths into
  parts of about 300 lines. One reader reads each part. A reader who has not
  seen the change reads the files of its part as they are on disk, every
  text file of the part included. It reports a stop only where it found no
  answer in the same function, its comments or, in a test, the setup of the
  test. It returns
  every row that says a text is wrong, and at most about 8 rows per part
  that say a text is missing or weak. Each row names the kind of the stop.
  `--whole` puts the whole range, or every file under the paths, into one
  part, for the one reader of the second round that step 4 of `checks.md`
  runs.
- `read-explanation` takes the path of one file that explains how a change
  works by following one input through its code, such as the review "How it
  works" that the build writes. The file may lie outside the checkout. The
  reader reads it once and opens the code of each snippet in the checkout of
  the working directory. It returns every row that says a text is wrong, and
  at most about 8 rows that say a text is missing or weak, such as a name
  from the code that the explanation uses before it says what the name is.
- `audit` takes a range or one path. `--lines` holds it to the lines the
  change adds or rewrites. It may also take a plan to reconcile against with
  `--plan`, and with `--also` the paths of documents that belong to the
  task, which the subagent reads itself. It returns the report of the
  "Report" section of `SKILL.md`, with each change it proposes as a row. Without
  `--focus` it audits comments and documents. With `--focus code` it holds
  the scope against `code.md` and `names.md`, and its report lists under
  `New names` each new name that crosses the system. With `--focus tests` it
  holds the scope against `tests.md`. Each runs on its own, so that no run
  reads every rule file. The scope of those two is a range held to `--lines`, or the
  path of a plan, whose Design and Tests part are then audited before any
  code exists.
- `attack-build` takes the range of a change that is committed. It returns
  one row per finding, then under "Held" each claim it could not break with
  what it tried, and under "Not read" what it could not open.

The attack on a plan and the postmortem are checks of their stages, and the
stage that runs each says how it is called.

`--out` names the file of the task. In a stage, the task lies beside the
answer that the stage saves, and its name is the answer's name with `-task`
before `.md`. A read adds the number of its part after `-task`, because the
cold reads of the parts of one change run side by side. An example is
`fix-read-1-task-2.md` beside `fix-read-1.md`. Outside a stage, it is any path
that the session can write and the reader can read, such as a file in the
folder of the change's answers.

Some readers read a file that the session changes again in the same step,
such as a plan or How it works. These are the attacker of a plan, the reader
of `read-explanation`, and the reader of `audit`. The task script of each
keeps a copy of that file beside the task, as the reader read it, so that
the answer can be read against the text it speaks of. For an audit, the
script keeps the file it audits where its scope is one file, and else the
plan that its `--plan` names. The copy's name
is the task's name with `-input` in place of its last `-task`, such as
`fix-plan-audit-code-input.md` beside `fix-plan-audit-code-task.md`, and a
task name without `-task` gets `-input` before `.md`. A read of a range and
the attack on a build read git, which keeps the commits, and keep no copy.

A call that cannot work, such as one with a range that git does not know,
fails at the command. The script exits 2 with one line
`reader_task: <reason>` on stderr, writes no file, also no copy of an input,
and prints no line that starts a reader. The session corrects the call and
runs the command again.

The caller of every check passes the `prompt:` line and adds no word,
because the reader is useful only while it does not know what the author
knows. The caller of the audit adds facts about the task only through the
options of `reader_task.py audit`, such as `--plan` and `--also`, and never
its view of the result.
