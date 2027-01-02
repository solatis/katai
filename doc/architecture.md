# The architecture of katai

This document says which parts the program has and how they talk. A record
in `adr/` says why each part is as it is and what was rejected. `overview.md`
says what the owner does and sees.

## The end state

**What the owner types.** In a session of a coding agent, in a repository:
`katai-start add paging to the feed`. Later stages start by themselves, and
the owner types the skill of a later stage only to pick a unit up again,
in a resumed session or with words that say which, or `katai-setup` to run
`setup` by hand. The session passes the unit's number, which it has from
what it was given or finds from the owner's words, and the owner tracks no
number.

**What the owner sees and does on the web.** One address, on any device. It
opens on a list of what waits for the owner, by repository and unit, the
oldest first, and of the units in flight. A unit shows its messages and the
owner's replies in order: each message that still asks something in full, and
the others as one line each.
A message is a document that a session wrote, with a form: the owner picks a
choice per question, adds a note, accepts or overrules a proposal, comments
on any passage, writes words of their own, and gives a "Looks good" or "Needs
changes" where the message asks for it. They send all of it as one reply. They
can also write into a unit unasked. The view of a unit shows its messages
with its work items, the step its session is at, its artifacts and a trail of
what happened. Everything on the web changes by itself when the state
changes.

**What a session runs and receives.** It runs `katai step seed start`, and
receives the text of one step, which ends with the command of each way the
step can end. To ask or to show something, the session writes a Markdown
document and runs `katai message post <file>`. The command prints the
message's id and returns at once. In most stages the session then has nothing
else to do and ends its turn, and the reply wakes it. In the build it first goes
on with the other work items. When the owner replied, the session receives a
short text as its next prompt, at the end of its turn. The text names the reply
and the command that prints it, `katai message view` with the id of the message.
The session runs that command and goes on. In the build, a session that is still
at work can see the reply before its turn ends, because `katai work-item list`
names it. A session outside a stage posts with the same command. A session that
nothing was pushed to reads with the same commands, and explores with
`katai work-unit list` and `katai work-unit view`.

**What lies on disk.** `<data>` is katai's data folder, and
`<settings file>` is the owner's settings file. The table after the tree lists
both for each system. `<main worktree>` is the folder of a repository's main
worktree.

```
<data>/
  events.jsonl                           the root log, what belongs to no unit: repositories and sessions
  server.json                            the server that started last: its process, address and version
  server.json.lock                       the lock that keeps a second server from the data folder, which is never removed
  install.json                           what `katai install` wrote: each file with its hash, and each setting
  spool/                                 what an adapter told while no server took it
  repos/feed-518cce/                     a repository: the name of its main worktree's folder and six hex characters of the SHA-256 of that worktree's resolved path
    note.md                              the local note of the repository: the facts of its workflow, which the agent edits freely
    work_units/0044/                     a unit outside a stage: its number, for life
      events.jsonl                       what happened in it, one event per line
      messages/m-<id>-notes.md           a message as the owner saw it
      messages/r-<id>.md                 a reply to it, or the owner's own words in the unit, as text
      drafts/                            the owner's replies that they have not sent
    work_units/0041/                     a unit with work items
      events.jsonl                       what happened in the unit, one event per line
      artifacts/                         what the stages wrote: brief.md, <work-item>-plan.md, ...
      artifacts/checks/                  the files of each task of a check, which share the start of their names:
        page-cursor-attack-task.md       what the reader is told to do, with the unit, the work item, the check and the commit at the top
        page-cursor-attack-input.diff    the text that the reader reads, saved as it was: a diff, or a plan as a file that ends in .md
        page-cursor-attack.md            the answer, with its closing lines, which is there once a reader handed it in
        page-cursor-attack-2-task.md     the next task of the same check
      drafts/                            the owner's replies that they have not sent
      messages/m-<id>-plan-review.md     a message as the owner saw it
      messages/m-<id>-figure-1.png       a figure of it, as it was posted
      messages/r-<id>.md                 each reply to it, as text
      versions/brief.md/<id>.md          every version of one artifact, in the order of their ids
    worktrees/unit-0041/                 the worktrees of the unit's work items
      page-cursor/                       the worktree of one work item, where it is built
      page-cursor@9e01d4a/               a reader worktree: what its readers read, at one commit and on no branch
  repos/scratch-9a41d2/                  a folder that is no repository, kept in the same way
<settings file>                          the settings of the owner: the address the server binds, the public address that links are printed with, the host names that the server accepts, and what the stages read at the owner's scope
<main worktree>/.katai/config.yaml       the settings of the repository, which a person may edit and check in
```

| Where                             | `<data>`                                                  | `<settings file>`                                                              |
| --------------------------------- | --------------------------------------------------------- | ------------------------------------------------------------------------------ |
| Linux                             | `$XDG_DATA_HOME/katai`, by default `~/.local/share/katai` | `$XDG_CONFIG_HOME/katai/config.yaml`, by default `~/.config/katai/config.yaml` |
| macOS                             | `~/Library/Application Support/katai`                     | `~/Library/Preferences/katai/config.yaml`                                      |
| Windows                           | `%LOCALAPPDATA%\katai`                                    | `%APPDATA%\katai\config.yaml`                                                  |
| `--home <folder>` or `KATAI_HOME` | `<folder>/data`                                           | `<folder>/config.yaml`                                                         |

`--config <file>` or `KATAI_CONFIG` names the settings file wherever the
data lies, also where a home is given. An option beats its own variable,
and `--home` also beats `KATAI_CONFIG`. When a command finds its folders,
katai refuses a settings file whose path, as given, lies inside `<data>`,
which sessions may write
([0012](adr/0012-katai-installs-itself-into-each-agent-from-its-binary.md)).
The files below `<data>` are laid out the same on each system.

## The parts

```
 a session of an agent                        the owner's browser
   |  runs                                        |  HTTP: units, forms,
   v                                              v        one event stream
 katai message post, katai step ...             +------------------------+
   |  runs git in the worktrees, and reads and  |  katai serve           |
   |  opens pull requests with gh, if there     |   web view, layouts    |
   +--------------------- /api/v1/agent/ ------>|   steps of the stages  |
                                                |   document model       |
 what katai installed in the agent              |   adapters             |
   runs katai session next -- /api/v1/agent/ -->|   read model, in memory|
   <--- the owner's reply ------ adapter -------|   logs of events       |
                                                +------------------------+
```

- **The command** is the binary run in a session or a terminal. It reads
  which session calls from its environment, greets the server, and reads the
  worktree and the pull requests where the command needs them. Then it sends its request, which names
  the calling session, and turns the data of the answer into the text that it
  prints
  ([0004](adr/0004-a-session-talks-to-the-program-by-the-command-katai.md)).
  Some commands also run git actions there, such as `katai work-item start`, which
  makes a branch, and `katai work-item push`, which also opens the pull request
  ([0042](adr/0042-katai-runs-the-routine-git-actions.md)).
- **The server** is the same binary run as `katai serve`, one per owner. The
  owner starts it, a command that finds none says so, and it listens where the
  settings say, which is a port of the loopback address where they say
  nothing
  ([0007](adr/0007-one-server-per-owner-is-started-by-the-owner.md)).
  It alone writes the logs.
- **The read model** says where each repository and each unit stands. The
  server builds it in its memory from the events of the logs, and each log
  has a read model of its own. What builds it is the projection of the log:
  it reads the events from the log's file, from the first line at the start
  and from where it stopped after each append, and applies each event to the
  read model. While the server runs, a projection task owns each log's read
  model, and a writer task writes the log. Three more tasks belong to no log.
  The unit starter makes the log of each new unit and starts the log's two
  tasks. The index keeps a summary of every unit and answers the lists of
  units. The turn queue lets one call of a stage, one report on a work item or
  one correction of a status run at a time.
  The logs and all these tasks together are the event store of the server
  ([0017](adr/0017-the-servers-concurrency-is-tasks-with-mailboxes.md)).
  There is one log per unit, which lies in the folder of the unit beside its
  artifacts. There is no database
  ([0005](adr/0005-the-state-is-one-event-log-per-unit.md)).
- **The step engine** answers each call of a step from the definition that
  the stage declares, with the texts of the stage
  ([0010](adr/0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)).
- **The document model** parses a document, places a comment and checks a
  reply ([0008](adr/0008-a-document-is-markdown-with-marked-parts.md)).
- **The web view** is HTML that the server renders: the units with the
  messages that sessions post, each message in a layout, and the lists
  ([0009](adr/0009-pages-are-rendered-on-the-server.md)).
- **An adapter** per agent knows how a session of that agent is told apart
  and reached, and what the installer writes for it
  ([0003](adr/0003-katai-serves-two-agents-and-adapts-to-each.md),
  [0006](adr/0006-katai-identifies-each-session-and-reaches-it.md),
  [0029](adr/0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md)).

## The commands

A command names a thing first and what is done to it second (owner,
2026-12-08, "Thing first"). The commands on katai itself, such as
`katai status` and `katai serve`, name no thing.

| Command                                                                                                  | Who runs it                                          | What it does                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| -------------------------------------------------------------------------------------------------------- | ---------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `katai message post <file> [--work-unit <work-unit>] [--revises <message>]`                              | any session                                          | Checks the document, reads its embeds from git, posts it into the unit that `--work-unit` names, or into a new unit where it names none, prints its id, returns                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| `katai message post <file> --stage <stage> --work-unit <work-unit>`                                      | a session in a stage                                 | The same, into the unit that `--work-unit` names, for the run of that stage. A step prints this command                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| `katai message post <file> --for-review <id>`                                                            | a session in a stage                                 | The same, for a review that a step asked for, which the approval is then read from                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| `katai message view <message>`                                                                           | any session                                          | Prints one message and each reply to it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| `katai work-unit list [--all] [--ended]`                                                                 | any session                                          | Prints the units in flight of this repository, or of all, with their title, stage and step, their work items and what is open in each, and each unit whose log is damaged. `--ended` adds the finished and the archived units. `--all` also prints the path of each repository                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| `katai work-unit view --work-unit <work-unit> [--repo <path>]`                                           | any session                                          | Prints the messages and replies of the unit that `--work-unit` names, in order, whether it holds work items or not. `--repo` names another repository by the path of a worktree                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| `katai step <stage> start [--work-unit <work-unit>] [--<option> <value>]...`                             | a session in a stage                                 | Reads the repository, and starts the run or picks it up. It prints each state of a unit that it changed, and below them the step, which it computes from the unit's status, its files and its events. Where a setting that is settled at `setup` is missing, it prints the first step of `setup`. Only the seed's `start` and the `start` of `setup` typed alone work without `--work-unit`, and each makes a unit. A later stage's `start` without `--work-unit` is an error of the call. Where the stage cannot run, the call is refused. Where the command lacks the state of a pull request, it prints a request to the session and records nothing                                                                     |
| `katai step <stage> <step> [--work-unit <work-unit>] [--<option> <value>]...`                            | a session in a stage                                 | Records how the last step ended and what the session reported, and prints each state of the unit that it changed and below that the step. A call of a stage's step names its unit with `--work-unit`. Only a call of `katai step codebase-analysis <step>` names none: it records nothing and prints the step. Where the command lacks the state of a pull request, it prints a request to the session and records nothing                                                                                                                                                                                                                                                                                                  |
| `katai status`                                                                                           | anyone                                               | Prints the server that it reached, with its address, katai version, API version and data folder, the calling session as the server received it, and, inside a repository, each of its units in flight with the stage and the step of its run and its work items with their statuses and the last thing that happened to each outside a step, and how many of its units are archived and how many are finished                                                                                                                                                                                                                                                                                                               |
| `katai settings set <key>=<value>...`                                                                    | a session, or the owner                              | Writes the models of the subagents into the owner's settings file, and every other setting into that of the repository. It checks the call and each file that the call has a value for before it writes one. Where it finds a mistake, it writes nothing. It prints each setting with the value that it replaced                                                                                                                                                                                                                                                                                                                                                                                                            |
| `katai session next`, `now`, `ack`, `nack`, `changed`                                                    | an adapter                                           | Asks for what is due for a session, and tells the server what became of it and of the session                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| `katai work-unit set-status --work-unit <work-unit> (--brief <status> \| --lessons <status>) [--reopen]` | the owner, or a session on the owner's word          | Corrects a wrong status of the brief or of the lessons, and prints each state of the unit that it changed. A correction that completes the work of a unit in flight finishes the unit. A finished unit needs `--reopen`, which puts the unit back in flight where the status changes                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `katai work-item set-status --work-unit <work-unit> <work-item> <status> [--reopen]`                     | the owner, or a session on the owner's word          | The same for a wrong status of a work item                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| `katai work-item list --work-unit <work-unit>`                                                           | any session, or a subagent of it                     | Prints where each work item of the unit stands, with its branch, in merge order. It is computed at each call, writes no event and changes nothing                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `katai work-item start --work-unit <work-unit> <work-item> [--from-branch <branch>]`                     | the session that holds the unit, or a subagent of it | Makes the worktree and the branch of the work item where they are missing, and prints the task of building it. `--from-branch` names the branch from which the new one is made: the unit's base, or the branch of another work item of the unit. It does not change what the pull request targets                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `katai work-item push --work-unit <work-unit> <work-item> [--body-file <path>] [--confirm]`              | the same                                             | Pushes the branch and opens its draft pull request, or gives an open one its new base, which is that of the line `Base:` in the plan, or the unit's base where that line names a merged work item. The file holds the text of the pull request. Where commits may be of another work item, it names them and pushes nothing, and the same call with `--confirm` pushes them                                                                                                                                                                                                                                                                                                                                                 |
| `katai check prepare --work-unit <work-unit> <work-item> [--plan] [--check <check>]...`                  | the same                                             | Writes the task of each reader whose check has to run and the text that it reads, and prints how to start each. [0018](adr/0018-the-stages-run-the-checks-that-a-measurement-kept.md) says when a check has to run. Without `--plan` it prepares the checks of the code and makes a reader worktree at the head of the branch. With `--plan` it prepares the checks of the plan, which need no such worktree. `--check` names a check to prepare, also one that does not have to run. A follow-up read that would have nothing to read is refused. The command also prints the open findings of the work item, and each closing line that closes nothing, because katai does not know its form or the number of its finding |
| `katai check submit-answer --work-unit <work-unit> <task>`                                               | a reader, whose session holds the unit               | Reads the reader's findings, a Markdown text, from standard input, checks their form and saves them as a Markdown file in `checks/`, beside the task. An answer of another form is refused with the form that it should have. A second answer to one task goes below the first, and its numbers go on from there. `katai check prepare` writes this command in full into the task                                                                                                                                                                                                                                                                                                                                           |
| `katai lint <path>...`, `katai lint --diff <base>`                                                       | anyone                                               | Reports each place in the files at the paths that breaks a rule which a program can check, as `file:line: what is wrong`. It sees the kind of each file by itself. A folder stands for the files below it that git tracks or would add. With `--diff` it checks what changed since the branch left `<base>`, also what is not committed yet, and in source code only the comments that the change touched. It names each file that it could not check, such as one in a language that it does not know, on standard error. It needs no unit and no server. It exits 0 where it found nothing, 1 where it found something and 2 where it could not do its work                                                               |
| `katai install <agent>... [--force]`, `katai uninstall <agent>... [--force]`                             | the owner                                            | Writes or removes what katai needs in an agent. It lists the settings that need the owner's yes, asks once about all of them, and prints each file and each setting that it changed. Where a file is not katai's or was changed since, it leaves that agent as it is, goes on with the others and fails with the names of the files. `--force` changes such a file too, but no folder and no link at the path of a file                                                                                                                                                                                                                                                                                                     |
| `katai serve`                                                                                            | the owner                                            | Runs the server in the foreground, until the owner stops it or one of its background tasks panics                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |

The commands of messages and units are general purpose. Any session runs
them, inside a stage or outside one, in any repository or folder, and a
stage has no other command for a question or a review (owner, 2026-12-08).
They work in two ways, as the owner described them:

- **Realtime.** `katai message post` puts the message on the web and
  returns at once with its id. When the owner replies, a short text
  is pushed into the session, which names the reply and the command that
  prints it.
- **Manual.** `katai work-unit list`, `katai work-unit view` and
  `katai message view` let a session explore what is there. A session
  uses them also where nothing was pushed to it: a new session that the
  owner told in words what to restart, and a session that katai cannot
  reach. A view is
  how the text of a reply reaches every session.

The five commands on a work item and its checks, from `katai work-item list` to
`katai check submit-answer`, are no steps and move no unit. Each of them except
`katai work-item list` adds one event to the log of the unit where it did
something. The command runs git, and the server does not. One that fetches, pushes, or
opens or changes a pull request says so first and waits
([0041](adr/0041-each-work-item-has-a-worktree-of-its-own.md),
[0042](adr/0042-katai-runs-the-routine-git-actions.md)).

A unit has a number for life, which `--work-unit <work-unit>` names in every
command that names a unit, and a title for the owner. The session always names
the unit that a call works on, by `--work-unit` or by the id of a message or of
a review's request, and katai never picks one for it. No call finds,
derives or guesses a unit that the session did not name.
`katai work-unit list` only shows what the session then chooses from. Three
calls make a unit and name none: the seed's `start`, the `start` of `setup`
typed alone, and a post without `--work-unit`. A command
that names a message or a review's request names it by its id, and the
server finds its unit. The session gives the title when it knows enough, and the
owner can change it on the web. A post is inside a stage exactly where its command names a stage or the
request of a review. `--revises` names the message that a post outside a
stage revises. A review that a step asks for is posted with
`--for-review <id>`, the id of that request, and a second post
for the same request revises the first.

A command that a session or a person runs and that cannot do its work exits
2 with its reason on standard error. The reason is one line
`katai: <reason>`, or for a refused call of a step the text of the refusal or
the error. A call of a step that meets a defect of katai exits 101 with the
sentence of the defect. A mistake on the command line, such as an unknown
command, gets the parser's own lines with the usage text, and exits 2 too. A
mistake in the form of a step's options gets one line `katai: <reason>`, because
katai parses those itself. A command whose write to standard output fails ends with a panic and exits 101
([0004](adr/0004-a-session-talks-to-the-program-by-the-command-katai.md)).
What an adapter runs stays silent where it fails, so that no error becomes a
prompt of a session.

The stages are `setup`, `seed`, `plan`, `build`, `retrospective` and
`merge`, and [stages.md](stages.md) says what each does. The owner types a
skill: `katai-setup` for `setup`, `katai-start` and `katai-start-next` for
the seed, and `katai-plan`, `katai-build`, `katai-retrospective` and
`katai-merge`. Each
skill holds one command, such as `katai step seed start`. The skill of a
later stage holds `katai step <stage> start --work-unit <work-unit>`, where
the session puts the unit's number. Beside the
stages, the skill `katai-codebase-analysis` runs the steps of an analysis
of a codebase, `katai step codebase-analysis <step>`. It names no unit,
makes no unit and keeps no state, and the program answers each of its
calls from the step alone.

A run is found by its unit and its stage. Each call of a stage's step
names the unit with `--work-unit 41`, and a step prints the commands of the
next steps with that option. The seed's `start` without `--work-unit` is what `katai-start` runs.
It starts its run, makes its unit at once and binds that unit to
the calling session
([0026](adr/0026-a-run-is-found-by-its-unit-and-its-status-is-in-the-events.md)).
A later stage's `start` without `--work-unit` is an error of the call, and
katai looks for no unit that waits
([0004](adr/0004-a-session-talks-to-the-program-by-the-command-katai.md)).
Where the `start` of a
stage led to `setup`, `setup` runs in that stage's unit, and its last
step leads back to that `start`. `katai-setup` typed alone makes a unit
of its own, and its run stays in that unit.

A run ends when another stage starts for its unit. The start of `setup` ends
no run, because the stage that led to it goes on after it. A session holds one
unit at a time, so a `start` also lets go of the unit that the session held
before. Where that unit has a run and no brief, as after a seed without a
brief or `setup` typed alone, no next stage can take it up. The program then
ends its runs and archives it. The work of a unit is done once its brief is
planned, each of its work items is merged and its lessons are recorded. The last
step then also finishes the unit and ends its runs. A correction of a status that
completes the work of a unit in flight does the same.

## One step, from the call to the print

1. The command finds the worktree from its folder and reads the properties of
   the repository that the stage names, from git and the code host. It reads them
   at `start` and at the steps that the stage lists for it, such as `queue` and
   `merge-pull-request` of the merge, which judge a pull request. At a `start` it also reads
   the properties that `setup` names, because only the server finds out whether
   the `start` leads there. The call of any other step has no repository state.
   Before the command reads pull requests, it asks the server for the work items of the unit and for
   the time at which the unit started, because a pull request that was opened
   earlier does not count. The plans on the disk give it the branch of each work item. Where it cannot read the state of a pull request, it
   prints a request to the session and does not send the call. The session's next
   call brings what the session found, in one option `--pull-request` per work
   item, which the command takes out before it sends the call
   ([0031](adr/0031-katai-reads-what-it-decides-on-and-the-agent-reads-the-rest.md)).
2. It sends the call to `POST /api/v1/agent/step`: the stage, the step, the
   number of the unit where the call names one, and the options. With them go
   the repository state where the call has one, the settings, the calling
   session, its capabilities and how it waits for its subagents, the name of the
   repository, and three folders. These are
   the main worktree, the worktree and the folder that the session works in.
3. For a stage, the server checks that the call names `start`, the step
   that the run is at, or a step that one of that step's transitions
   leads to. It refuses a call of the step that the run is at where the options
   differ from those of the call that led there, unless the step printed that
   call
   ([0010](adr/0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)).
   A call of the codebase analysis skips these checks. For both, it
   checks that each option has the type the step takes, and refuses a call
   that leads to a step that is not built. Where the step earns a status, such as
   `approved`, and the stages ask on the web, it checks what the status
   rests on, which is the owner's decision on the latest message that the
   step's definition names, posted for the unit's run of that stage. Three
   kinds of status rest on no such decision: the `approved` that the step
   `withdraw-approval` of the merge or of the build writes, the `reviewed` that
   the build's `report` writes for a pull request that was merged outside the
   stages, and the status of a review that the owner left out, which the session
   reports. The server
   also compares what that message showed with what stands now, and the step
   names each difference. Until the stages ask on the web, which is the
   second phase of the build of the new katai
   ([0014](adr/0014-the-new-katai-is-built-beside-the-old-one.md)), a
   stage posts no message. The server then neither checks a decision nor
   compares, and the session reports the approval by the transition that
   it takes
   ([0026](adr/0026-a-run-is-found-by-its-unit-and-its-status-is-in-the-events.md)).
4. It makes the texts of the step: the templates that the repository state,
   the run state, the session's capabilities and its way to wait for a subagent
   call for, with the values filled in, the shared rules that the step needs,
   and the command of each transition. The repository state is that of the call, or the latest one that
   the run recorded where the call has none. A repeat is printed from the
   recorded one, also where the call brings a newer one. The server makes the
   texts before it writes the event of the step, so that a
   step whose texts cannot be made is not recorded. For a stage, it then
   collects a version of every artifact of the unit, which is a new copy where
   the artifact changed. It compares with the last event that named the unit's
   artifacts, which a step or a post of a stage wrote. At a `start`, the server
   first writes an event for each of these that is not so already: the session
   let go of the other unit that it held, which is an event in the log of that
   unit; this unit was made, or taken back from the archived units; the
   unfinished runs of its other stages ended; the session took the unit; and a
   run of the stage started. A `start` that leads to `setup` then always starts a
   new run of `setup`, and its step is the first one of that run. Then the
   server appends one event of the step to the log of the run's unit. The event
   names the versions of the artifacts. It also holds the call as the command sent it, which has no option
   `--pull-request`. It holds the values that the run keeps after the step,
   the values that held for that call only, the repository state where the
   call has one, each status that the step earned and, where the step
   changed anything about them, all work items of the unit. The server applies
   the event to its read model. Where the step
   offers no command and the work of the unit is done, the server then
   finishes the unit and ends its runs, by an event each
   ([0026](adr/0026-a-run-is-found-by-its-unit-and-its-status-is-in-the-events.md)).
   A call of a step that repeats the last one writes no event of a step. Where
   a crash cut the finish off, such a repeat writes what is missing of it. A
   `start` that is run again writes the event of its step each time, and a
   finished unit refuses it. A call of
   the codebase analysis keeps no version and writes no event.
5. It joins the frame, where the step has one, and the texts. The frame stands
   above the first step of a run. It also stands above the step at which a
   `start` picks a run up, where the program cannot tell that the session still holds the frame
   ([0029](adr/0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md)).
   Where a `start` takes a unit that another session held last, the notice on
   that session stands below the frame
   ([0022](adr/0022-a-unit-is-held-by-one-session.md)).
6. The server compares each unit that the call can change with what it was before
   the call, and answers with the text of the step and with what changed. Where
   the step has the command act, as `remove-worktree` of the merge does, the
   command acts after this answer and before it prints the text of the step. Where
   the action uses the network, the command says so first and waits
   ([0042](adr/0042-katai-runs-the-routine-git-actions.md)). Where the
   action fails, the step stays recorded, and the merge's `report` names what is
   left. The command prints a list of the changes, where there is one, and below it the
   text, on standard output
   ([0004](adr/0004-a-session-talks-to-the-program-by-the-command-katai.md)). It prints a
   refusal on standard error and exits 2, and the sentence of a defect on
   standard error and exits 101.

## A message, from the post to the session's next turn

1. A session writes a document and runs `katai message post <file>`.
   Inside a stage a step printed the command, with the stage and the unit.
   Outside a stage the session does so by itself.
2. The command reads the file, reads the text of each embed from git and
   the bytes of each figure, and sends them. The server parses the
   document. A fault comes back as a line with the file's line, and nothing
   is posted.
3. The server finds the unit that `--work-unit` or the review's request names,
   or makes a new one where the command names neither. It stores
   the document as posted, with what the command read for each embed, as
   files, and appends one event to the unit's log. That event binds the
   unit to the calling session and marks an earlier message that this
   one revises as replaced. The
   command prints the message's id and address. A session in a stage
   ends its turn when no other work is left and what it waits for wakes it.
   In the build it goes on with the other work items first.
4. Every page that is open in a browser gets the HTML of its changed
   region on its stream. A message that asks something stands in the
   list of what waits, and a report apart from it.
5. The owner opens the unit. Each change of their reply is saved as a
   draft, which is a file and no event. They send.
6. The server checks the reply against the document and appends one event
   to the unit's log, which holds the reply as it was sent and queues it
   for the unit. After that it
   writes the reply's text as a file of its own into the folder of the
   unit, and at its start it writes the file of each reply that has
   none.
7. The adapter delivers a short text to the session that holds the unit,
   as a prompt, which starts a turn. The text names the reply and the
   message that it answers, each by its id. It then gives the command that
   prints the reply, `katai message view <message>`. Where the unit has a run
   in flight, it also gives the command that resumes the run,
   `katai step <stage> start --work-unit <work-unit>`. The delivery is an event.
8. The session runs the command, which prints the reply as Markdown and
   then tells the server, and the server writes the event that the reply
   was read. The session goes on from the reply, and its next step or
   post shows that it acted.

The owner's own words in a unit, which answer no message, take steps 5 to
8 in the same way, except that the command that prints them is
`katai work-unit view --work-unit <work-unit>`.

## The sessions

A session is the pair of an agent and the agent's own id of the
conversation. The table says where each fact comes from.

| Fact                                | Claude Code                                                                                                                   | Codex                                                                          |
| ----------------------------------- | ----------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------ |
| The id, at a command                | `CLAUDE_CODE_SESSION_ID`                                                                                                      | `CODEX_SESSION_ID`                                                             |
| Where a command has both ids        | the command is refused, because it cannot tell which session calls                                                            | the same                                                                       |
| The start and the end               | the plugin's module tells the server                                                                                          | the first command, and the end is not known                                    |
| The successor after a clear         | the module names the id before and after                                                                                      | not known                                                                      |
| Idle and reachable                  | the module asks for what is due                                                                                               | idle is never known, and reachable is assumed while the thread of Codex exists |
| A reply into the session            | the module submits the text that names it as a prompt, and the hook gives a reply sent now to the running turn                | the server runs `codex queue`                                                  |
| The session file, for a later trail | its name is the session's id (read)                                                                                           | found by the thread's id where Codex keeps one (read)                          |
| Handover                            | by the handover plugin, and offered in every session for now ([0003](adr/0003-katai-serves-two-agents-and-adapts-to-each.md)) | none                                                                           |

In Claude Code katai installs a plugin with one module of plain JavaScript
and one hook. The module runs `katai session next` in a loop, with a pause
that grows from 1 to 16 seconds while the command prints nothing, submits
what it prints as a prompt when the session is idle, and tells the command
what became of it. The hook runs `katai session now` after each tool call,
which gives the running turn a reply that the owner sent now. The plugin
knows the names of five commands and nothing of the server, decides nothing
and holds no state.

A unit is bound to one session at a time, and the owner's replies in it
go to that session. The session that posted into a unit last holds it, and
a session that starts a stage of a unit takes the unit
([0022](adr/0022-a-unit-is-held-by-one-session.md)).
A session holds one unit at a time: it lets go of the one that it held
when it takes another, and a unit without a holder keeps its replies
until a session takes it.
The owner can assign it to another session of its repository on the web,
no session touches a unit of another repository, and the binding
follows a session over a clear. No command that views and no other step
of a stage moves it. A reply on its way belongs to the unit and goes to the
session that holds the unit when the server leases the reply to an adapter,
also where the unit moves after that. What is pushed is a
short text that names the reply and the command that prints it, and the
reply itself is at most 128,000 bytes. A reply is queued, then leased to
one request of the adapter, then delivered, and then read when a command of
the session that holds the unit printed it. The replies of one unit
are delivered in the order in which they were sent. The server leases a
reply again where no report of its delivery reached it within a minute, so a
pushed text can arrive twice and names the reply's id in its first
line. A `start` binds the run's unit to the calling session, and
prints the replies that wait, which counts as their read. A `start` that is
refused, or that is an error of the call, changes nothing, so it binds
no unit. The list of what waits
names a reply as not delivered until the agent takes it and as not read until
it is read, and every reply that was delivered or read can be queued again
by the owner.

## The server and the web view

The server has two groups of routes. The routes below `/api/v<n>/` serve
the command, and the other routes, the pages, serve the owner's browser.
The `<n>` of a route is the version of the API, and a server keeps serving
each version that it ever served. A newer server therefore answers an
older command, and an older server answers the greeting of a newer
command, its first request, with 404
([0007](adr/0007-one-server-per-owner-is-started-by-the-owner.md)).

A route below `/api/v<n>/` answers with JSON. Where it refuses a request that
a command sends after its greeting, it gives the reason in JSON too. For a call
of a step, that JSON can hold the finished text of a refusal, or the sentence of
a defect, in place of the reason. A request that the server cannot parse, such
as one without a field that it needs, gets plain text, and the command
says that the server gave no reason. A request after the greeting names the
calling session in two headers, where a session runs the command. The requests
for the list of units and for the work items of a unit name none, because their
answer is the same for every session. The routes of the
adapter need no headers either, because their path names the session
([0004](adr/0004-a-session-talks-to-the-program-by-the-command-katai.md)).
Record
[0029](adr/0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md)
says what an adapter uses those routes for.

The server has no login yet. It answers a request of either group only where
the request's `Host` is one that katai allows. These are the loopback names,
the address that the server binds and each name of the setting `hosts`, all
on the bound port, and the address of the setting `public_url`. It refuses a
browser's request that changes something and comes from a page at any other
host or port
([0015](adr/0015-whoever-reaches-the-server-is-trusted.md)).

| Route                                                                                                                                                                                                                                                                                                                                                                                                                    | What it serves                                                                                              |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------- |
| `/`                                                                                                                                                                                                                                                                                                                                                                                                                      | The list of what waits for the owner, and of the units in flight                                            |
| `/units/<id>`                                                                                                                                                                                                                                                                                                                                                                                                            | A unit: its messages and replies, its work items and its artifacts                                          |
| `/messages/<id>`                                                                                                                                                                                                                                                                                                                                                                                                         | One message in its layout, with the form of its reply                                                       |
| `POST /messages/<id>/draft`, `/reply`, `POST /units/<id>/draft`, `/reply`                                                                                                                                                                                                                                                                                                                                                | The draft of a reply and the reply, to a message and of the owner's own words in a unit                     |
| `POST /units/<id>/archive`, `/restore`                                                                                                                                                                                                                                                                                                                                                                                   | The owner's archiving of a unit that they gave up, and taking back a unit that they or the program archived |
| `POST /units/<id>/assign`, `POST /replies/<id>/queue`                                                                                                                                                                                                                                                                                                                                                                    | The owner's assignment of a unit to another session, and their queueing of a reply again                    |
| `/settings`, `POST /settings`                                                                                                                                                                                                                                                                                                                                                                                            | The settings of the server, and a change of them                                                            |
| `/events`                                                                                                                                                                                                                                                                                                                                                                                                                | The stream of a page, on which the server sends the HTML of each region that changed                        |
| `/api/v1/agent/hello`, `/api/v1/agent/status`, `/api/v1/agent/settings`, `/api/v1/agent/step`, `/api/v1/agent/work-unit/list`, `/api/v1/agent/work-unit/status-correction`, `/api/v1/agent/work-unit/holder-check`, `/api/v1/agent/work-item/list`, `/api/v1/agent/work-item/activity`, `/api/v1/agent/messages`, `/api/v1/agent/units`, `/api/v1/agent/sessions/<agent>/<id>/next`, `/now`, `/ack`, `/nack`, `/changed` | The command, for a session and for an adapter                                                               |

Everything on the web is HTML from a template. A part that shows state
names the address of its own HTML. Three scripts in plain JavaScript follow
the stream, save a draft and turn a selection into a comment. A message is
an HTML form, and it can be read and answered without a script. The stream
never replaces the form of an open message.

A layout is a template with its styles, in the program. The front matter of a
document names it. It decides the order and the look of the parts of a
document, and it cannot change what a part is or what the reply holds.

## The documents

A session writes Markdown. A typed part is a marked block. A heading opens
a section, and a section whose heading names a kind is an item that the
owner answers. A fenced block whose first word is `katai-code`,
`katai-diff` or `katai-figure` is an embed, which the program fills. A line
of the front matter names the decisions that the message asks for.
[0008](adr/0008-a-document-is-markdown-with-marked-parts.md) holds the form
with an example.

The document model turns a file into a tree of sections, items and embeds,
with the place of each in the source. The same tree gives the web its
parts, the form its fields, a comment its place and the reply its check.

## What differs per agent

Everything that differs per agent is in that agent's adapter: how the
command tells the agent and the session from its environment, how a reply
reaches a session, which capabilities a session has, how a session waits for
its subagents, and what `katai install` writes
([0012](adr/0012-katai-installs-itself-into-each-agent-from-its-binary.md)).

A stage text names no agent. A step's base text holds for every session. A
template of a step can ask for a capability, and it adds to the base text only
for a session that has it:

| Capability         | What its template adds to a step                                     |
| ------------------ | -------------------------------------------------------------------- |
| wake on reply      | That the owner's reply starts the session's next turn by itself      |
| handover           | The handing over of the session before the next stage                |
| background command | That a watch runs beside the work and that its end wakes the session |
| subagent model     | The model and the effort of a subagent's role                        |

One component writes the texts that tell a session how to start a subagent
and how to wait for it. A step prints these texts and has no words of its own
for either. How the session waits is no capability. Where the end of a
subagent wakes the session, the component tells it that it may end its turn.
Any other session gets the name of the tool to wait with
([0003](adr/0003-katai-serves-two-agents-and-adapts-to-each.md)).

## How it is built and released

The repository is a Cargo workspace with the document model as a crate of
its own. CI checks every pull request on Linux, macOS and Windows, and a
tag builds a release for the three
([0013](adr/0013-ci-builds-tests-and-releases-the-binary.md)).
The root `AGENTS.md` holds the layout of the repository.
