# 0004. A session talks to the program by the command `katai`

Date: 2026-12-08

## Context

In the first katai a session ran a shell command that printed one step, and
the command of each way the step can end stood at the end of the step. The
step scripts lay in the folders of the skills, so every command carried a
long path, and the installer wrote one permission rule per path.

The program is now one binary with a long-lived server
([0001](0001-katai-is-one-program-with-a-web-view.md),
[0007](0007-one-server-per-owner-is-started-by-the-owner.md)). A session has to
reach it, and the program has to know which session calls, so that an answer
finds that session
([0006](0006-katai-identifies-each-session-and-reaches-it.md)).

The owner's direction was MCP: "i don't think we should reinvent this
poorly, so if mcp works for [the outside tool], it'll likely work for us as
well" (owner, 2026-12-08). They also decided that a session does not wait for
an answer inside a tool call of MCP: "claude code's mcp tool calls also end
after X seconds, so MCP tool calls aren't suitable for 'blocking'" (owner,
2026-12-08). What was read since: Codex ends such a call after a time that
a setting gives, which its source puts at 300 seconds and its
documentation at 60 where nothing is set. Claude Code's documentation gives
a limit of about a day, and says that a call moves to the background after
two minutes, both where nothing is set. The decision stands with either
reading, because a wait has to work in both agents. The research also found
how the outside tool uses MCP, and what each way knows about the calling
session:

| Way                                                | Claude Code                                                                                             | Codex                                                                                                                             |
| -------------------------------------------------- | ------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------- |
| A shell command                                    | `CLAUDE_CODE_SESSION_ID` in its environment, new after `/clear` (run)                                   | `CODEX_SESSION_ID` in its environment, the main session's id also in a subagent (run, Codex 0.173.0, 2026-12-15)                  |
| An MCP server that the agent starts                | the session id of the moment the server started, which stays after `/clear` (read in the documentation) | no id in its environment where nothing is set, and the id in a field of each call that no document describes (read in its source) |
| A tool that a plugin's code registers in the agent | the current session id (run)                                                                            | not possible: a plugin of Codex holds skills and hooks, and no code that registers a tool (read)                                  |

The outside tool uses the third way in Claude Code and the second in Codex.
So "MCP" there is two mechanisms, and the one for Claude Code needs code of
its own inside the agent.

Shown a first set of commands, in which each stage had its own and one
pair asked the owner, they asked for general ones: "we need slightly more
general purpose tools [...] these are _not_ the step commands, by the way,
but rather 'present a page to the user', for example. any page can have
different types of rich content -- code snippets, questions, an 'accepted'
/ 'looks good', etc. they should be general purpose" (owner, 2026-12-08).

Shown a pair of commands, one to show and one to read the answer, the
owner corrected the workflow. The answer is pushed into the session, so no
command reads it, and there are two ways: "realtime/dynamic", in which the
post "yields immediately" and "can return some unique message identifier",
and "manual", "a set of commands that are available to the agent that it
can explore anything. existing threads, list threads, list responses,
read, etc." They found the name `show` ambiguous beside such commands
(owner, 2026-12-08).

Shown a `start` of a later stage that found the unit that waits for it
and listed several, and two ways to name a unit, `--unit` and a bare
number, the owner chose one way: "the LLM agent should always provide a unit in
its parameters. the unit is 'managed' in the agent's state ... even when
you list all units, the implication still is that the LLM somehow 'knows'
which one is his. you overcomplicated this and did not choose the simple
solution" (owner, 2026-12-22). On how the owner names a unit: "The user
shouldn't have to track this manually, it's on the LLM to know this"
(owner, 2026-12-22). On a session that crashed: "The user will provide
enough context about what to restart, and/or resumes the agent session
with the exact same context. Katai should maybe have some commands to list
active units etc which the LLM can use to gather more information" (owner,
2026-12-22).

## Decision

A session talks to the program by one shell command, `katai`, which is on
the `PATH` (owner, 2026-12-08: "A shell command is fine"). The command
reads which session calls from the environment that the agent gives it. It
reads the session's worktree with git, and the pull requests of the unit as
record [0031](0031-katai-reads-what-it-decides-on-and-the-agent-reads-the-rest.md)
says. It finds the server at the address that the settings name, which is the
loopback address where they name none, or at the address that the server
recorded ([0007](0007-one-server-per-owner-is-started-by-the-owner.md)). It
sends the server its request, writes what the answer says as text and ends.
Every command that a session runs returns at once, unless it waits for the
network. Three do: a read of a pull request
([0002](0002-the-program-is-written-in-rust.md)), a command that fetches,
pushes, or opens or changes a pull request, which says so first
([0042](0042-katai-runs-the-routine-git-actions.md)), and a command that makes
a worktree, where git downloads files for it. Nothing waits in a call
for the owner (owner, 2026-12-08). The one request to the server that waits is
the adapter's own, with which it asks for a session's next message, and no
session runs it
([0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md)).

A command names a thing first and what is done to it second, as `gh`
does (owner, 2026-12-08, who picked "Thing first"). The commands on katai
itself, such as `katai status` and `katai serve`, name no thing. The commands
of a session form three groups. `katai settings set`
([0019](0019-a-setting-has-a-scope.md)) and `katai lint` belong to none of them. The groups are the commands on messages
and units, the steps with the status, and the five commands on a work item and
its checks.

Messages and units, which are general purpose (owner, 2026-12-08, who
picked the words "Thread, message, reply", and 2026-12-22, who renamed
the thread to unit):

```
katai message post <file.md> [--work-unit <work-unit>] [--revises <message>]
                                                  realtime: post, print the message's id, return
katai message post <file.md> --stage <stage> --work-unit <work-unit>
                                                  the same inside a stage, as a step prints it
katai message post <file.md> --for-review <id>
                                                  a review that a step asked for, as the step prints it
katai message view <message>                      manual: one message and each reply to it
katai work-unit list [--all] [--ended]            manual: the units in flight of this repository, or of all,
                                                  with title, stage, step and work items; --ended adds the
                                                  finished and the archived units
katai work-unit view --work-unit <work-unit> [--repo <path>]
                                                  manual: a unit's messages and replies, in order;
                                                  --repo reads the unit of another repository
```

The owner picked the four commands by their names (owner, 2026-12-08). Every
command and option writes the words `work-unit` and `work-item` in full
(owner, 2026-12-24). The options keep a call from reaching a unit by mistake
([0008](0008-a-document-is-markdown-with-marked-parts.md)). One option
names a unit in every command that names one, `--work-unit <work-unit>`, with
the unit's number, whether or not the unit holds work items (owner,
2026-12-22). A command that names a message or a review's request,
`katai message view <message>` and `--for-review <id>`, names it by its
id, and the server finds its unit. Nothing else names a unit: it has a
title for the owner, which no command takes. The session always names the
unit that a call works on, by `--work-unit` or by such an id, and katai never
picks one for it. No call finds, derives or guesses a unit that the
session did not name, and no `start` offers a list to pick from (owner,
2026-12-22). `katai work-unit list` is a reader that the session runs when it
wants to look, and the session chooses. Only the calls that make a unit
name none: the seed's `start`, the `start` of `setup` typed alone, which
means that the owner typed the skill of `setup` and no other stage led to
it, and a post without `--work-unit`. `katai step codebase-analysis <step>` has no unit. No
command exists only to take a unit or to hand one on. Record
[0022](0022-a-unit-is-held-by-one-session.md) says which session holds a
unit.

Each repository counts its units from 1, so a number names a unit of one
repository. That is the repository of the folder that the command runs in,
or for `katai work-unit view` the one that `--repo <path>` names (owner,
2026-12-24):

- The path is that of a folder, because a repository is known by the folder
  of its main worktree alone
  ([0023](0023-a-repository-is-known-by-the-folder-of-its-main-worktree.md)).
  katai finds the repository from it as from the folder that a command runs
  in, so the path of a linked worktree names the repository of its main
  worktree.
- Where the folder is gone, katai compares the path with the paths of the
  repositories that it has recorded, so the units of a worktree that was
  moved or deleted can still be read.
- `katai work-unit list --all` prints the path of each repository above its
  units.
- No other command takes `--repo`. A session posts into, and runs the steps
  of, the units of its own repository only
  ([0022](0022-a-unit-is-held-by-one-session.md)).

The steps, which the stages and the codebase analysis use, and the status,
which anyone can print:

```
katai step <stage> start [--work-unit <work-unit>] [--<option> <value>]...
                                                 start or resume a run, and print the step that it is at
katai step <stage> <step> [--work-unit <work-unit>] [--<option> <value>]...
                                                 print that step; the step before it prints this command
katai status                                     the server that it reached, with its address,
                                                 katai version, API version and data folder,
                                                 the calling session as the server received it,
                                                 each unit of this repository in flight, with its
                                                 stage, its step and its work items, and how many
                                                 of its units are archived and how many finished
```

`katai status` prints the calling session too (owner, 2026-12-23, "Add a line
with the session"). It prints the units in flight in full, and one closing
line with the counts of the archived and the finished units (owner,
2026-12-27, "In flight, and a count of the others"). A unit is in flight from
its start until it is archived, which gives it up, or finished
([0026](0026-a-run-is-found-by-its-unit-and-its-status-is-in-the-events.md)).
The rest of what the command prints follows these rules:

- Where the server could not read the log of a unit, or not open it for
  writes, the closing line counts the unit as damaged. In both cases the
  server keeps only the error and nothing of what the log says, so it cannot
  print the unit's stage, step and work items. A unit that is left out without
  a word would pass for one that does not exist.
- A unit in flight prints `no run` where no stage has started in it, and where
  every run in it ended.
- Below a work item stands the last thing that happened to it outside a step,
  such as a push, where the log has one. In the build all work items are in
  progress at one step, so the step does not say where each one stands.
- Where the command finds the main worktree of a repository, the closing line
  is always there, also with counts of zero. Outside a repository the command
  prints the server and the session alone.
- The command finds the main worktree and sends its path in the query of a GET,
  because the status changes nothing. The server takes the path as it arrives,
  because it writes nothing there.
- Where the command cannot tell which worktree its folder lies in, as without
  git or in a bare clone, it prints the server and the session, and then fails
  with the reason. What it printed is still true, and a success would say
  that the folder lies in no repository.

A wrong status is corrected by one of two commands, which the owner runs in a
terminal, or a session on the owner's word
([0026](0026-a-run-is-found-by-its-unit-and-its-status-is-in-the-events.md)):

```
katai work-unit set-status --work-unit <work-unit> (--brief <status> | --lessons <status>) [--reopen]
katai work-item set-status --work-unit <work-unit> <work-item> <status> [--reopen]
```

A unit has two things with a status, so an option names which of them the
status is for, and the command takes exactly one. A work item has one status, so
its slug and the status stand alone. A word that is no status is refused by the
parser of the command line, which lists the words that are.

Five commands serve whoever plans or builds the work items of a unit, at any step.
Record [0041](0041-each-work-item-has-a-worktree-of-its-own.md) has their design:

```
katai work-item list --work-unit <work-unit>     where each work item of the unit stands, with its
                                                 branch, in merge order; it changes nothing
katai work-item start --work-unit <work-unit> <work-item> [--from-branch <branch>]
                                                 make its worktree and its branch where they are
                                                 missing, and print the task of building it;
                                                 --from-branch names the branch from which the new
                                                 one is made: the unit's base, or the branch of
                                                 another work item of the unit
katai work-item push --work-unit <work-unit> <work-item> [--body-file <path>] [--confirm]
                                                 push its branch and open its draft pull request, or
                                                 give an open one its new base; --body-file names the
                                                 file with the text of the pull request; --confirm
                                                 says that the commits which a refused call named as
                                                 maybe of another work item are of this one
katai check prepare --work-unit <work-unit> <work-item> [--plan] [--check <check>]...
                                                 write the task of each reader whose check has to run
                                                 and the text that it reads, and print how to start each;
                                                 --plan takes the checks of the plan and not those of
                                                 the code; --check names a check to prepare, also one
                                                 that does not have to run
katai check submit-answer --work-unit <work-unit> <task>
                                                 check the form of a reader's findings, which it reads
                                                 from standard input, and save them beside the task;
                                                 the task has this command in full
```

The linter checks files against the rules that a program can check. Anyone can
run it, also outside a stage and in CI, because it needs no unit and no server:

```
katai lint <path>...                             the files at the paths, and for a folder those below it
katai lint --diff <base>                         what changed since the branch left <base>
```

A call names paths, and the command sees by itself whether each file is a plan,
a document, an index or source code (owner, 2027-01-01, who picked "By path, and
it sees the kind itself"). It prints one line `file:line: what is wrong` for each
place that breaks a rule. Of a changed document, plan or index it checks the whole
file, and of changed source code only what the change touched (owner,
2027-01-01). A file that it could not check is named on standard error, so that
standard output holds the places alone.

`katai work-unit list` prints a unit in flight in the same lines as
`katai status`. It follows these rules:

- It shows every unit in flight, also one without an unfinished run (owner,
  2026-12-29, who picked "Every unit in flight"). A crash between two writes can
  leave a unit without a run, and the list is how a session finds it.
- With `--ended` it also shows the finished and the archived units, and the
  first line of each says which of the two it is.
- It names each damaged unit with its number and the error, with and without
  `--ended`. The session looks for a number there, and a count, as the status
  has it, would not say which unit is meant.
- A repository with nothing to list gets the line `no unit in flight`, or
  `no unit` with `--ended`. So does `--all` where katai has recorded no
  repository. An empty output looks like a failed command.

The commands and the server work together as follows:

- **The server answers with data, and the command writes the text.** The
  owner said: "I consider the server to be more like an API and the other
  commands like status to be clients, and we should have a proper versioned
  API for this" (2026-12-23). An answer is JSON on a route of the API's
  version, and the text of a step is a value in it. A command first greets the
  server, to learn whether both speak the same version, and then sends its
  request. Where a route refuses that request, or fails on it, the answer has
  an HTTP error status. A request that the server cannot parse gets plain text.
  Every other error answer has a JSON body with one key, which says what the
  value is and so how the command prints it:
  - `reason` has one line, which the command prints after `katai: `.
  - `refusal` has the refusal of a step or an error of its call. Both are
    finished texts (owner, 2026-12-28), because the step engine, which writes
    them, runs in the server. The command prints them as they are.
  - `defect` has the sentence of a defect of katai's own code
    ([0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)),
    which the command prints as it is.

  The check of the `Host` and the `Origin`, which stands before every
  route, refuses in plain text, because it also answers the browser
  ([0015](0015-whoever-reaches-the-server-is-trusted.md)).

- **A command names in its output each state of a unit that it changed**, such
  as a status, the end of a run or the finish of the unit. A command that was
  asked for a change and changed nothing says so. The owner's words are "all
  these state changes should be notified, so that the agent is aware of what's
  going on", and they picked "Every command, `katai step` now" (owner,
  2026-12-29). Without it a session learns only from the next refusal that a
  command also finished its unit.
- **The server finds what a command changed by comparing the unit before the
  command's writes with the unit after them.** It does so inside the turn of the
  command, in which no other command writes
  ([0017](0017-the-servers-concurrency-is-tasks-with-mailboxes.md)). The answer
  carries the changes as data. One function covers every write that way, also one
  that a later change adds.
- **`katai step` prints the changes above the text of the step**, as a list,
  because a session takes its next command from the end of the output. A call that
  changed nothing but the step of its run prints the step alone.
  - The list names what the call did to the unit's lifecycle, its holder, its runs,
    its statuses and its list of work items. A `start` can also change the unit
    that its session held before, so each line names its unit.
  - The step that a run is at has no line, because the title of the printed step
    names it. What the session itself wrote has none either: the ticket of a work
    item and the merge order, which it put into the call, and the artifacts,
    which it wrote into the folder of the unit. The
    merge order can change after the call, and the lines `Base:` of the plans hold
    the present one ([0040](0040-the-work-items-of-a-unit-form-one-stack.md)).
- **The calling session travels in two headers**, `Katai-Agent` and
  `Katai-Session`, of a request that a command sends after its greeting,
  so no request needs a field of its own for it. The request for the work items
  of a unit and the one for the list of units name no session, because their
  answers are the same for every session.
  A request without both has no session, and
  a request with only one of them is refused. The server and
  the answer to `katai status` name it `agent`, with the agent's name and the
  id of its session, in the form that an event of the log has for it, because
  it is the same thing (owner, 2026-12-23). The name `session` alone could be
  taken for a unit, which is also a session of a kind (owner, 2026-12-24).
  The commands of the adapter, such
  as `katai session next`, send no such headers, because the path of their
  route names the session
  ([0006](0006-katai-identifies-each-session-and-reaches-it.md)).
- **Realtime.** `katai message post` puts a message on the web and returns
  at once with the message's id. When the owner replies, the program
  pushes a short text into the session, which names the reply and the
  command that prints it, `katai message view` with the message's id
  ([0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md)),
  as the owner picked it (2026-12-09).
- **Manual.** The other commands let a session explore what is there: the
  units, the messages of a unit, and one message with its replies. A
  session uses them where nothing was pushed to it: a new session that the
  owner told in words what to restart, and a session that the program
  cannot reach. The
  commands that view change no unit and no message. A view is how the
  text of a reply reaches a session, pushed to or not: for the session
  that holds the unit it prints each reply that waits as new, and
  after the print it tells the server that those replies are read
  ([0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md)).
- A message is one Markdown file. What it holds decides what the owner can
  do on it: read, answer a question, accept or overrule a proposal,
  comment, and give a decision such as "Looks good"
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)). There are no
  kinds of message, and a stage has no command of its own for a question
  or a review. A step of a stage posts with the same command as any other
  session.
- Any session may post a message: inside a stage or outside one, in any
  repository, and in a folder that is no repository. "It can be called
  ad-hoc, no restrictions. [...] one of the principles of katai is to
  dynamically adapt to the environment it's run in, and don't be too rigid
  or create friction" (owner, 2026-12-08).
- A message goes into a unit. A step of a stage prints the command that
  posts, with the stage and the unit, as
  `katai message post <file> --stage plan --work-unit 41`, and the
  message goes into the unit. A review that a step asks for is
  posted with the id of that request,
  `katai message post <file> --for-review 01a2553e-29b8-7c3a-9d41-5e0b6f2a8c17`,
  from which the server
  knows the stage and the unit. A post is inside a stage exactly where
  its command names a stage or such a request. Outside a stage the session
  names the unit with `--work-unit`. A post without it starts a new unit, and
  so does a later post of the same session (owner, 2026-12-22). A post
  outside a stage into a unit that holds a run of a stage is refused as a
  fault, because the post would take the unit and its replies away from
  the stage's session
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)).
- A step ends with the command of each way it can end, as in the first
  katai. The command is `katai step plan review --work-unit <work-unit>`,
  where the first katai has
  `python3 "<path>/step.py" review --unit <unit>`. The
  word `step` stands in front, because `katai plan review` read as a
  command that reviews something, where it prints the plan stage's step
  named `review`.
- A call that the program refuses exits 2 with its reason on standard
  error, and changes nothing. The reason is the template of a refusal or
  of an error of the call
  ([0027](0027-a-stage-text-is-a-template-without-conditions.md)),
  or a line `katai: <reason>` that the code writes. A mistake on the command line,
  such as an unknown command, gets the parser's own lines with the usage
  text, and exits 2 too (owner, 2026-12-15). A mistake in the form of a step's
  options gets one line `katai: <reason>`, because katai parses those itself. A
  command also exits 2
  with one line where no whole answer comes in time, and where it cannot read
  the answer. A command whose write to standard output fails, as where the
  reader closed the pipe, has no line of its own: the print panics, and the
  command exits 101 (owner, 2026-12-26). A defect in the server ends the call
  alone. The command prints its sentence on standard error and exits 101 too
  (owner, 2026-12-28), because a program in Rust ends with that code after a
  panic. A call whose answer is lost on
  the way back may have done its work
  ([0026](0026-a-run-is-found-by-its-unit-and-its-status-is-in-the-events.md)).
- `katai lint` exits 1 where it found something, and no other command has that
  code (owner, 2027-01-01). A script can then tell a place that breaks a rule
  from a call that failed, which exits 2.
- A later stage's `start` without `--work-unit` is an error of the call, which
  exits 2 and changes nothing
  ([0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)).
  The owner types the skill, the session passes the number, and the owner
  tracks none (owner, 2026-12-22). A fresh session has the number from what
  it was given: a handover note, the last line of a pushed text, or a
  command that a step printed. A resumed session has it from its own
  context. After a crash, the owner tells a new session in words what to
  restart, and the session looks the unit up with `katai work-unit list`,
  which by default lists the units in flight with their title, stage and step,
  and `katai work-unit view` (owner, 2026-12-22). The session chooses, and katai
  chooses nothing. No `start` lists the units that wait or asks the owner
  which unit, as the first katai's `start` did (Rejected alternatives).
- The owner types a skill by its name, as `/katai-start` in Claude Code
  and as `$katai-start` in Codex, because a skill that a model must not
  open by itself is opened in each agent's own way (read).
- The session never passes its own id. The command reads it, so no step text
  holds an id and no model is asked to send one. In a run, the model of
  Codex refused to send its session id to a server that a script named, and
  it ran the same script once the script read the id itself.
- A call from outside a session, such as the owner's own `katai status` in
  a terminal, has no session and is allowed for the commands that need none.
- The server offers no MCP endpoint, and the installer registers no MCP
  server.

## Rejected alternatives

- An MCP server over standard input and output that each agent starts, as
  the owner's direction named it. Rejected for three reasons. In Claude Code
  such a server keeps the session id of its start, so after `/clear` every
  call would name a session that no longer exists. In Codex the id comes in
  a field that no document describes. And the command exists anyway, for
  the server, the install and the owner's own use, so MCP would be a second
  way to say the same things. What the owner gives up: a call is a line of
  shell and not a tool with a schema, and in Codex's sandbox the command
  needs the network access that katai's installer already asks for, where an
  MCP server runs outside the sandbox (read).
- A tool that a plugin's code registers in Claude Code, as the outside tool
  does. Rejected: it serves one agent, so Codex would need the second
  mechanism beside it. katai does install a plugin into Claude Code, which
  hands a message to a session and decides nothing, and this alternative
  would move the stages' whole interface into it.
- Both the command and MCP. Rejected: two ways to reach one program have to
  be kept equal, and a step would print two forms of each command.
- A call that waits for the owner's answer. Rejected by the owner for a
  tool call. Where nothing is set, a shell command in the foreground ends
  after ten minutes at most in Claude Code, and Codex returns from one
  after 10 to 30 seconds while it still runs (both read), and the owner's
  reply takes hours at times.
- The session passing its id as an option. Rejected: a step text would hold
  an id for the model to copy, and the run above shows a model that will not
  send it.
- A command per stage for asking and for showing a review, such as one for
  questions and one for reviews. Rejected by the owner, who asked for
  general-purpose commands.
- The names `katai show` and `katai read`, which the owner first accepted.
  Rejected by the owner: `show` is ambiguous beside commands that list and view,
  and a command that reads the answer has no place where the answer is
  pushed. They named "render" and "post-message" as directions. "Render"
  reads as output in the terminal, and "post" is the usual word for
  putting a message into a unit.
- Short verbs, `katai post`, `katai units`. Rejected by the owner for
  one pattern in every command.
- One line `katai: <reason>` and the exit code 2 where a write to standard
  output fails, as where `head` closes the pipe early. Rejected by the
  owner (2026-12-26): the case is rare, and the line needed a write
  function of katai's own in place of the standard print. What they give up:
  such a command prints the four lines of a panic of Rust, also where the
  write fails for another reason, such as a full disk behind a redirect.
- A post only inside a stage, and refused elsewhere. Rejected by the
  owner. What they give up: the narrow scope of the first brief, in which
  katai's web view served katai's units and nothing else
  ([0001](0001-katai-is-one-program-with-a-web-view.md)).
- `katai server status`, a command of its own for the server. Rejected by
  the owner, who picked "Early katai status" (2026-12-14): `katai status`
  prints the server that it reached now, and no command outside the
  architecture's table is added.
- The line `error: <reason>` with exit code 1 for every failure, as the code
  had it before, or the one line `katai: <reason>` only for the commands that
  talk to the server. Rejected by the owner, who picked "Every command as the
  docs say" (2026-12-14).
- A mistake on the command line printed as one line `katai: <reason>`,
  the first line of the parser's message. Rejected by the owner, who
  picked "Keep the parser's block" (2026-12-15): its usage text helps
  them when they mistype.
- Two ways to name a unit. An option named a unit with work items, a bare
  `<thread>` named any other, and each was a fault where the other was
  meant. "Thread" was then the word for the container, and "unit" the word
  for a thread with work items. Rejected by the owner, who picked one option and then "Docs and
  code" for the one word "unit" (2026-12-22). What they give up: no command
  refuses a number where the session meant another unit, except a post
  outside a stage into a unit of a stage.
- `--unit`, `katai unit list` and `katai unit view`. Rejected by the owner
  (2026-12-24), because "unit" and "item" alone are ambiguous and conflict
  with other words. `katai state set`, one command for the status of a unit
  and of a work item, went with them, because "state" does not say whose
  status is set. `katai work-unit set-status` and `katai work-item set-status`
  take its place. What the owner gives up: shorter commands.
- A later stage's `start` that finds the unit that waits for that stage,
  derives it where one waits, and lists several with the command of each.
  The first katai's `start` asked the owner "which unit" where several
  units waited, and ran each in turn on the answer "all of them". Rejected
  by the owner (2026-12-22). What they give up: that question and that
  answer, and a session without a number and
  without the owner's words cannot start a later stage.
- A resume line on each unit's web page, which the owner pastes into a new
  session after a crash. Rejected by the owner (2026-12-22), who tells the
  session in words instead. What they give up: a crash recovery that needs
  no words.
- An answer that is finished text, which the command prints as it is. The
  agent that planned this recommended it, because the server makes the text
  of a step. Rejected by the owner, who picked "Data" (2026-12-23). What this gives up:
  a newer server cannot show an older command anything new. The rejection holds
  for every route but that of a step. There the text is a value in the data,
  because the step engine, which writes it, runs in the server.
- A list of changes that each function that writes returns, in place of the
  comparison of the unit before and after. Rejected by the session that planned
  this: each such function would have to pass its changes up, and a forgotten one
  would leave a change out of the output.
- A template of the step engine for the changes that a call of a step made.
  Rejected by the same session: the words for a change would stand in two places.
  The commands that correct a status print the same changes, and they take the
  words from a function and not from a template.
- A list of changes that leaves out a started run and a new unit, because the
  introduction, the text above the first step of a run, names them. Rejected by
  the same session: a `start` that leads to `setup` can start two runs and its
  introduction names one, and no introduction says that the session holds the unit
  from then on.
- A refusal of a step as data, which the command turns into a text. Rejected by
  the session that planned `katai step`: the command would need the templates
  and the step engine.
- A word per kind of input for the linter, such as one command for a plan and
  another for a document. Rejected by the owner, who picked paths (2027-01-01):
  a change that touches several kinds would need a call for each.
- The exit code 2 also where the linter found something. Rejected by the owner
  (2027-01-01): a script could not tell a diagnostic from a failure.
- A `katai status` of four lines, where only the tests show that the session
  arrives. Rejected by the owner (2026-12-23), who picked the line with the
  session.
- A `katai status` with every unit of the repository in full, or with the units
  in flight alone. Rejected by the owner, who picked "In flight, and a count of
  the others" (2026-12-27) and gave no reason. The session that planned this
  had a reason against the first: the list grows with every unit that the
  repository ever had.
- `--status brief=planned` for the correction of a unit's status, in place of an
  option per status. Rejected by the session that planned this: it puts a second
  syntax into one value.
- `--restore` for the option that reopens a finished unit. Rejected by the same
  session: katai uses that word for an archived unit that is taken back.
- A `katai work-unit list` of only the units with an unfinished run, and
  `--ended` for the units whose runs ended. Rejected by the owner, who picked
  "Every unit in flight" (2026-12-29): a unit that a crash left without a run
  would be hidden.
- The status asked by a POST with the main worktree in its body, as the
  settings are set. Rejected by the session that planned this, because the
  status changes nothing.
- A server that resolves the path of the main worktree before it answers the
  status, as it does before it sets a setting. Rejected by the same session:
  the status writes nothing, and a path that names no recorded repository only
  gives counts of zero.
- The calling session as a field of each request's body. Rejected by the agent
  that planned this: every request would need the field, and a request that
  only reads would need a body for it.
- One header with both the agent and the id. Rejected by the same agent:
  katai would invent a form that the server has to split.
- A small type of the API for the calling session, with the agent's name and
  the id alone. The same agent recommended it, because a change of the log
  would then leave the API as it is. Rejected by the owner, who picked
  "Shared" (2026-12-23).
- The standard form of RFC 9457 for the body of a refusal. Rejected by the
  same agent: it has five fields, and the command reads one.
- `--repo` with the name of the repository's folder in the data folder, as
  `feed-518cce`. The session that wrote this rule proposed it first and
  dropped it when the owner pointed out that a repository is identified by
  its path (2026-12-24).
- No option, so that a session changes into the other worktree to read its
  units. Rejected by the session that wrote this rule: it fails where the
  folder is gone, and katai would take the session to work in that folder,
  because each command sends the folder that it runs in.

## Consequences

- A session that holds no number of its unit, and that the owner told
  nothing, cannot start a later stage of it, and its `start` fails with an
  error of the call.

- One permission rule approves every command of katai in Claude Code, where
  the first katai wrote a rule per script path
  ([0012](0012-katai-installs-itself-into-each-agent-from-its-binary.md)).
- A skill's file holds one command, and no skill reaches another skill's
  folder by a path.
- A session outside a stage has to learn the form of a message from
  somewhere. The installer writes one skill that holds the form and the
  commands of messages and units, which a model loads when it wants to show or ask the
  owner something
  ([0012](0012-katai-installs-itself-into-each-agent-from-its-binary.md)).
  Whether a session outside a stage asks the owner through katai at all is
  their own instruction to the agent.
- The commands of the adapter and of the owner follow the same pattern, as
  `katai session next` and `katai work-item set-status`. So does
  `katai settings set`, which a session runs too.
- The command has two halves. The half that runs in the session reads the
  worktree and runs the git actions
  ([0042](0042-katai-runs-the-routine-git-actions.md)) with the owner's
  credentials, and the server keeps the state. The
  server therefore needs neither `git` nor `gh` in its environment.
- The API and the log share the type of a session. A field that the log's
  session gains can therefore reach an answer, and a command of another
  version refuses an answer with a field that it does not know.
- The answers to `katai status` and to `katai work-unit list` carry the summary
  of each unit in flight from the read model, which the server keeps in memory.
  With `--ended` the second also carries those of the finished and the archived
  units. The summary contains the
  work items in the type that the log has for them. A field that the
  summary gains therefore changes the body of version 1 of the API, and an
  older command passes over it. The type of a work item refuses a field that it
  does not know, so a field that a work item gains makes an older command
  refuse the whole answer.
- A unit in flight that nobody goes on with stays in the list until it is
  archived.
- A command that changes a unit reads the unit once more after its writes. A
  state that it changed and changed back is not named. A command that fails after
  its first write prints its error alone, and the same command run again names
  only what that second run changed.
- `katai status` exits 2 on a machine without git, also for an owner who only
  wants to know whether the server runs. The lines on the server are printed
  before that.
- The step engine, the part of the server that answers `katai step`, makes the
  text of a step
  ([0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)),
  so that text is a value in the data of the answer. The text of a refusal is
  one too, so the command cannot tell why a call was refused.
- katai parses the options of a step itself, because each step has other
  options and only its stage knows them. So `--home` and `--config` stand
  before the first option of the step, and katai refuses them after it.
- A script that reads the exit code 101 cannot tell a defect in the server from
  a panic of the command.
- In Codex the command runs inside the sandbox, so it needs the sandbox's
  network access to reach the server and the code host. An owner who turns that
  off gets no katai in Codex, as in the first katai. Network access alone does
  not promise the rest: a profile that sends the network through a proxy
  can keep local addresses out (read). In the sandbox `read-only` the setting
  for the network has no effect, and no command reaches a host (run on
  2026-12-31 with Codex 0.178.0). A sandbox that keeps git's own folder from
  being written refuses the fetch that a stage's first read does (read). It
  refused a commit in the same way (run on the same day), and an install in the
  repository opens that folder
  ([0012](0012-katai-installs-itself-into-each-agent-from-its-binary.md)).
  Where the network or the fetch fails, the command says which of the two
  failed, and the repository state keeps the read as failed
  ([0024](0024-a-units-folder-holds-its-artifacts-and-every-version-of-them.md)).
  Where the sandbox refuses the network to `gh` alone, katai asks the session
  for the state of the pull request
  ([0031](0031-katai-reads-what-it-decides-on-and-the-agent-reads-the-rest.md)).
  In the sandbox `workspace-write` with network access, a command reached a
  server on the loopback address (run on the same day). A server that is bound to another address was not run from
  the sandbox.
- A long answer of a command can reach the model cut short. Claude Code
  shows the model the start of a long output with the path of a file that
  holds all of it, and Codex bounds what a tool returns (both read). A
  view therefore prints the path of each reply's file beside it.
- pi could come back with the same command. An agent without a shell could
  not, and MCP would come back for it, with the evidence of such an agent.
