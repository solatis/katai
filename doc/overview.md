# What katai is

katai is a staged workflow for coding agents. A person, whom katai calls
the owner, describes a piece of work to a coding agent. katai takes that
work through its stages. The agent decides what it is confident of and tells the
owner. Where a person has to decide something, katai asks the owner on the web
and waits.

This document says what the owner does and sees from the start of a unit to
its merge. `architecture.md` says how the program does it, and
`requirements.md` lists what the owner requires of it.

## The words

- **The owner** is the person who installs katai, starts its server and types
  the skill of a stage in a session. The owner answers each question and
  approves each review, on the web. katai does not check who answers there
  ("Reading from another device"). No other word is used for this person. "User"
  means a user of the program that the owner builds, or an account of the
  operating system.
- **A session** is one conversation of a coding agent, in a terminal.
  katai serves Claude Code and Codex.
- **A work item** is a piece of a unit that can merge on its own: one
  branch, one pull request, one plan.
- **A ticket** is an entry in the repository's tracker, such as a GitHub
  issue. A work item has one ticket or none.
- **A unit** is the numbered container of one piece of work and its
  conversation. It holds the messages, the owner's replies, the event log and
  the files, and it holds the work items that the owner chose to do in one
  go. It may hold no work item: a report that a session posts outside a
  stage, `setup` typed alone and a seed without a brief are such units.
- **A stage** is one of setup, seed, plan, build, retrospective and merge.
  A stage
  runs as steps, and katai prints one step at a time into the session.
- **An artifact** is a file that a stage writes for its unit, such as the
  brief or a plan. It is a file of any kind, and most are Markdown.
- **A message** is one document that a session posts for the owner. It
  holds any mix of prose, code, diffs, figures, questions and proposals,
  and it may ask for a decision such as "Looks good". A stage posts its
  questions and its reviews as messages, and any session may post one
  outside a stage.
- **A reply** is what the owner sends back on a message: picks, notes,
  comments on passages, a decision, and words of their own.

## The parts

katai is one program, `katai`.

- Its **server** runs on the owner's machine. The owner starts it with
  `katai serve`. It keeps where every unit stands, and it serves the web view.
- Its **commands** run in a session. A session runs `katai` to get its next
  step and to post a message for the owner.
- Its **web view** is where the owner reads and replies. It works on a
  phone, a tablet and a desktop.

## From the start of a unit to its merge

1. **The owner starts a unit.** In a session of a coding agent, in a
   repository, the owner types the seed's skill with what the work is,
   such as `katai-start add paging to the feed`. A skill is typed as
   `/katai-start` in Claude Code and as `$katai-start` in Codex. Where a
   setting that a stage needs before it starts is missing, as in a
   repository that katai sees for the first time, the stage setup runs
   first. It takes the
   settings that the repository shows, tells the owner which ones it took, and
   asks the owner for the rest.
2. **The seed reads and asks.** The session reads the repository and shapes
   the work into work items. Then it settles each choice that the code
   would rest on. It decides those that it is confident of, and asks the owner
   the rest. It writes its questions and its own decisions as a document, posts it
   as a message, and ends its turn where it asked something.
3. **The owner replies on the web.** The list "What waits for you" names
   the message under its unit. The owner opens it, on any device, reads
   each question with its context, picks a choice or writes words of their
   own, and sends the reply.
4. **The session goes on by itself.** A short text arrives in the session
   as its next prompt and starts its next turn. It names the reply and
   the command that prints it, and the session reads the reply with that
   command. The seed writes the brief and hands the unit to the plan
   stage.
5. **The plan stage writes a plan per work item**, has each plan attacked and
   audited, chooses the new names of all plans together, and posts the plans
   for review. The review leads with the new names, each with a why, and
   with a line for each name that a subagent took for something else. That
   subagent saw only the names and the kind of thing that each names. The
   review then says what the owner settled and what the plans propose. It
   lists the small defects that katai found near the work and wants to
   repair with it, such as a false comment or a misleading name, and each
   larger one for which it would create a ticket. The tests follow,
   and each true finding on the code that katai leaves alone. The owner
   approves on the web, or remarks on single passages and proposals and asks
   for changes.
6. **The build writes the code** of several work items at the same time, each on
   its branch, and opens a pull request for each. The pull requests of a unit lie
   on each other in one stack, in the order in which they are merged. Each gets one
   review, which is one message. The owner sees it as soon as the pull request is
   ready and the one below it in the stack is reviewed, also while others are
   still built. One review waits at a time. The review first says how the change
   works by following one input through the new code. It then lists each small repair and each ticket that the plans did
   not show, and ends with the diff. The owner approves it once, with
   comments on any line, or says beforehand that it needs no review. The pull
   request is a draft until the end of the build. katai then marks it as ready
   and asks the reviewer that the settings name, where they name one.
7. **The retrospective records** the lessons of the unit, from the owner's
   remarks on its reviews.
8. **The merge stage merges** each pull request of the unit that is ready, also while
   another one is not. It waits for the reviewer. Where they request changes, it
   makes those that it is confident of, and asks the owner about the others.
   Where a check fails meanwhile, it makes a small repair itself. For a repair
   that changes the design of the plan, it takes the owner's approval of that pull request
   back and hands the unit to the build, and the owner reviews the pull
   request again.

Between two replies the owner can look at the view of a unit. It shows the
unit's messages and replies in order, the work items of
the unit, the step that the session is at, and a trail of what happened. The
owner can also write into a unit without being asked, and those words
reach the session as a reply does.

Several sessions can work at once, in one repository or in several. Each
waits for its own replies, and the list of what waits names all of them.

## Outside a stage

A session that runs no stage can post a message as well: a report, a
question, a proposal to accept. It writes a Markdown document and runs
`katai message post <file>`, which starts a new unit, or adds
`--work-unit <work-unit>` to post into the unit of that number. Word of the
owner's reply arrives in that session by itself, with the command that prints
it. A session reads a unit with `katai work-unit view --work-unit <work-unit>`
and `katai message view`. `katai work-unit list` lists the units in flight of
the repository around the current folder, or with `--all` of every repository.
With `--ended` it also lists the finished and the archived ones. A session that
the owner told in words what to pick up finds the number of that unit there, by
the unit's title, stage and work items. Nothing restricts where a session does
this.

A unit belongs to one session at a time, and the owner's replies in it
go to that session. It is the session that posted into the unit last,
so a session that asks gets its answer. A session that starts a stage of a
unit takes the unit too. A session holds one unit at a time:
when it takes another one, it lets go of the first, whose replies then
wait. Where the first unit has a run and no brief, as after a seed that wrote
none yet or after `setup` typed alone, and the session starts or picks up
another run, the program ends the run of the first unit and archives that
unit, as the [stages document](stages.md) says. A post into another unit ends
no run. The owner can also give a unit
to another session of the same repository, on the web. A session reads
the units of every repository and posts only into those of its own.

The work of a unit is done once its last pull request is merged and its lessons
are recorded. The last step of the merge then finishes the unit, and so does a
correction of a status that completes the work. A finished unit leaves the units
in flight and keeps the session that holds it. It is not an archived unit, which
the owner or the program gave up before its work was done.

Where a status of a unit is wrong, the owner corrects it with
`katai work-unit set-status` or `katai work-item set-status`, or tells a session
to do so. A correction that completes the work of a unit in flight finishes the
unit. In an archived unit it changes the status, and the unit stays archived. In
a finished unit the command corrects a status only with `--reopen`, which puts
the unit back in flight.

## What lies on the owner's machine

- The program `katai`, installed by a package.
- The server, a process that the owner starts with `katai serve` and that
  runs until they stop it.
- A data folder, with one folder per repository and in it one folder per
  unit. The folder of a unit is named after the unit's number and never
  moves. The unit's title stands in its log. The folder holds the unit's
  artifacts, which are its brief, its plans and the other files that the
  stages write. It also holds every version of each artifact, the messages,
  the owner's replies as text, and the log of what happened in the unit, one
  event per line. There is no database:
  everything is a file that a person and a session can read.
- The owner's settings file, `config.yaml`. `architecture.md` lists where the
  data folder and this file lie on each system.
- In the main worktree of a repository, the settings file of the repository,
  `.katai/config.yaml`. It holds what the stages read for that repository,
  such as the base branch and the merge style.
- In each coding agent: the skills that the owner types, a skill that says
  how a message is written, katai's subagents, and for Claude Code a small
  plugin through which a reply starts a session's next turn.

## Installing it

1. Install the binary: by Homebrew, by the shell installer, by the
   package for Linux of a release, or on Windows by the installer for
   PowerShell.
2. Run `katai install claude-code codex`, with the agents in use. It lists
   the settings that each agent still needs and that you have to agree to, and
   asks once whether to write all of them. After a no it writes none of them. It
   does not ask about the one setting that lets Claude Code run the commands of
   katai without a question. For Codex, run it
   once in each repository, because Codex cannot commit in a repository until
   its settings name the git folder of that repository.
3. Run `katai serve` in a terminal, or under whatever runs your programs,
   once per login. It prints the address of its web view. No other command
   starts the server. A command that finds no server says so.
4. Type `katai-start` with a piece of work in a session.

## Reading from another device

Without settings the server listens on the loopback address of the owner's
machine, and the web view opens in a browser on that machine. Nothing more
is needed for that.

katai has no login in this version. Whoever reaches the server can read
everything, reply as the owner and call as a session. A reply becomes the
next prompt of a session that runs commands, so whoever reaches the server
can run commands as the owner's account. The server allows only the hosts that it
is set up with, a host and a port each. Without settings the allowed
hosts are the names of the loopback address on the port that the server
bound. The server refuses a request with an unsafe method from another
site, which stops cross-site request forgery (CSRF). A page of another
site that is open in the owner's browser then changes nothing there. To read and reply
from a phone, the owner makes the server reachable in a way of their own
and decides thereby who reaches it. Three common ways:

- The server binds an address of a private network, such as one of a
  VPN, by the setting `bind`.
- A proxy with a login of its own stands in front of the loopback port.
- A tunnel with a login of its own points at the loopback port.

In each, the setting `public_url` names the address that the phone uses,
so that the links that katai prints work there and katai answers at that
address. A further name, such as a name of the machine on the private
network, goes into the setting `hosts`, and katai answers under it on its
own port. A proxy or a tunnel on another port or under another name that
passes the browser's `Host` on works through `public_url`. One that
replaces the `Host` has to send a `Host` that names one of katai's
addresses, such as the loopback name with katai's port. A `Host` without a
port names its host on port 80 and on port 443. These settings of the server
lie in the owner's settings file, and a page of the web changes them too.
Whatever stands in front of the server has to pass a stream of events without
buffering it.

## What katai is not

katai does not show a session's conversation. It does not run a coding
agent: the owner starts each session. It has no board, and its web view shows
only katai's units, which sessions post into. It does not take the place of a
tracker or of a code host. It reads the state of a pull request, on GitHub by
itself where the command `gh` is installed and logged in, and otherwise through
the session.
