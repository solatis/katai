# 0029. A reply is delivered at least once, by the adapter of the session's agent

Date: 2026-12-08

## Context

The owner replies to a message on the web, minutes or hours after a session
posted it. His first reply to a review took 8 minutes at the median and 166
minutes at the 90th percentile. He decided that "after the owner answers on
the web, the session goes on by itself where the agent can" (owner,
2026-12-08). He expects the wake to work by "putting a message into the
session", as in Codex, and not by a command that the session leaves running.

A first design pushed one line that named a command, and the session ran
that command to read the reply. The owner corrected it: "we're already
pushing the responses into the session, right? so why would it then need
to invoke `read` manually". He described two ways (owner, 2026-12-08):

- "realtime/dynamic -- this is with the responses being pushed. [The post]
  triggers the UI in the background, and yields immediately. it can return
  some unique message identifier. when the user answers, the answer (with
  the 'this is in response to message <identifier>') is pushed directly
  into the session".
- "manual -- this is a set of commands that are available to the agent
  that it can explore anything. existing threads, list threads, list
  responses, read, etc."

In the first katai a reply reached a session through the outside tool, and
twice it woke no session. A cleared session found an earlier answer by
reading that tool for its latest message.

What each agent offers was read and then run. A cell marked "(read)" was
only read. A cell that names its own run was run with the version and on the
date that it names, and every other cell marked "(run)" was run with Claude
Code 2.1.334 and Codex 0.174.0 on 2026-12-08
([0003](0003-katai-serves-two-agents-and-adapts-to-each.md)). What a session
is and what it keeps is in
[0006](0006-katai-identifies-each-session-and-reaches-it.md):

| Question                              | Claude Code                                                                                                     | Codex                                                                                                         |
| ------------------------------------- | --------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| How a program outside starts a turn   | a plugin's code that submits a prompt (run); a hook that waits in the background and exits with code 2 (run)    | `codex queue --thread <id> --message <text>`, which started a turn in an idle session within 30 seconds (run) |
| What the model does with what arrives | it acts on a plugin's prompt, also in a fresh session (run). It declined a hook's text in a fresh session (run) | it acts on a queued text, which the terminal shows as a prompt (run)                                          |
| How the text is handed over           | as the prompt that the plugin's code submits (run)                                                              | as an argument of the command, and in no other way (read in the command's help)                               |

The two ways for Claude Code were run against each other. A hook that had
waited 13 minutes started a turn in a fresh session, and the model answered
that the instruction "came in a stop-hook notification, not from you", and
did not follow it. The same session file records the hook's text with the
origin of a task's notice. A prompt that a plugin's code submitted to
another fresh session, with the same instruction, was followed.

Codex itself then attacked the design, with its source and its
documentation at hand (2026-12-08). Three of its cases shaped the design,
and two of them shaped this record. A command of a turn that already ran
says nothing about a reply that Codex stored during that turn. And each run
of `codex queue` makes a new id for what it stores, so Codex cannot tell a
second delivery of one reply from a new reply. The third is in record 0006.

## Decision

### What is pushed

- **The program pushes a short text, which tells the session that a reply is
  there and names the command that prints it.** The session reads the reply
  with that command. The owner picked it: "Only the command
  `katai message view`, in both agents", which "also avoids issues with
  permission directories and should provide another event to track in the
  thread that the reply was actually read" (owner, 2026-12-09). What is
  pushed follows from an event of the unit's log
  ([0005](0005-the-state-is-one-event-log-per-unit.md)),
  and is due from the moment that event is written: a reply to a message,
  the owner's own words in a unit, or the notice of an assignment. Its
  first line names the reply, the message that it answers where it answers
  one, and the unit
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)):

  ```
  katai: reply 01a25549-5698-7c3a-9d41-5e0b6f2a8c17 to message 01a2553e-2010-7b22-8f03-2d9c41a7e650, "The cursor of the feed", in unit 41, "Paging for the feed"
  Read it: katai message view 01a2553e-2010-7b22-8f03-2d9c41a7e650
  Then run: katai step plan start --work-unit 41
  ```

- **The second line is the command that prints the reply.** For a reply to
  a message it is `katai message view` with the message's id. For the
  owner's own words in a unit, which answer no message, it is
  `katai work-unit view --work-unit <work-unit>`. The rule that approves katai's
  commands covers both
  ([0012](0012-katai-installs-itself-into-each-agent-from-its-binary.md)),
  and the session reads no file outside its own folders.
- **The text is put together when it is leased to an adapter**, that is,
  given to one request of the adapter for at most a minute (below), and not
  when the reply is queued, so its last line fits where the unit stands
  then.
- **In a unit the text ends with one line, the command that
  resumes the unit**: `katai step <stage> start --work-unit <work-unit>`. The
  stage is the one that the unit is in when the text is leased, also where
  the reply answers a message of an earlier stage or is the owner's own
  words. A unit with no run in flight gets no such line. The command
  prints the step that the run is at, and it prints the stage's frame
  first where the program
  cannot tell that this conversation still holds it: for a session that is
  new to the run, after a compaction that the adapter reported, and each
  time for a session of an agent whose adapter reports no compaction,
  which is Codex in this version. So a session that remembers nothing can
  go on from a pushed text.
- **A reply is at most 128,000 bytes** in UTF-8, as the command prints
  it. The owner set the bound: "we can cap responses at, say, 128kb
  (let's be strict until we have a reason not to)" (owner, 2026-12-08).
  The server counts when the owner sends and refuses a longer reply with
  the count, and his draft stays. The pushed text is at most three lines, so
  no command line of any system holds the bound. It is the owner's own, and
  it stays until he lifts it.

### Who gets a reply

- **A reply goes to the session that holds its unit**, and to no other
  (owner, 2026-12-08). Record [0022](0022-a-unit-is-held-by-one-session.md)
  says which session that is.
- **An assignment tells the session.** When the owner assigns a unit,
  the program pushes one line to the new session, which names the unit
  and the command that prints it, `katai work-unit view`. The line goes
  before the replies of the unit that are queued. It is delivered as a
  reply is: the event of the assignment queues it, its first line names
  the id of that event, and its delivery is an event. A post that moves a
  unit needs no such line.
- **A unit that moves takes its queued replies along, and no reply that
  is leased or delivered.** The binding changes at once, by a post and by the
  owner's assignment alike. A reply that is leased at that moment is not
  called back. Where its adapter then reports it delivered, the event names
  the earlier holder, and the web shows that.

### The states of a reply

- **A reply on its way belongs to its unit, and names no session until
  it is delivered.** It has one of four states:
  - `queued`: no agent has it. It goes to whichever session holds the
    unit when an adapter asks, and it waits where no session holds the
    unit, because its session took another one
    ([0022](0022-a-unit-is-held-by-one-session.md)). A reply is queued by
    the event that sent it.
  - `leased`: the server leased it to one request of an adapter, which has
    not said yet what became of it. This state is in the server's memory
    alone and is no event. Each time is an attempt with an id that no
    attempt had before, also not before a restart.
    After a minute without word the reply is queued again, and after a
    restart of the server every leased reply is queued. What an adapter
    reports names the request to deliver and the attempt. A request to
    deliver is the event that made the reply due: the send, or each time
    that the owner queued it again. A report that an earlier attempt was
    delivered is still written as an event, also for an attempt from before
    a restart, because the agent took the reply then. It completes the
    request that it belongs to and no other, so a late report of an old
    delivery does not swallow a reply that the owner has queued again since.
    A refusal of an earlier attempt changes nothing.
  - `delivered`: the agent took the pushed text, and the event names the
    session that took it, which the adapter's report names. In Claude
    Code the module submitted the prompt, or the plugin's hook gave the
    text to a running turn, and in Codex `codex queue` stored it.
    A reply that was delivered is not delivered again by itself.
  - `read`: a command of the session that holds the unit printed the
    reply, and the event names that session (below). It completes the
    request to deliver. A reply that was read is leased to no adapter any
    more, also where it was never delivered. A reply that was delivered and
    not read still waits: where the unit moves, a view of the session
    that holds it then prints it as new.

### When a reply is pushed

- **A reply waits until the session's work is done, unless the owner
  sends it now.** "by default, sending a message should wait until the
  session's work is done. Very often it sends a message, but continues
  doing other work, and we wouldn't want to disrupt that process (too
  much). The user has an additional button to override, 'send now',
  after it has submitted its reply" (owner, 2026-12-09).
  - In Claude Code the server leases a pushed text to the adapter only for a
    session that is idle
    ([0006](0006-katai-identifies-each-session-and-reaches-it.md)), and the
    web says that the reply waits for the session's work. In Codex, whose
    sessions are never known to be idle, the server pushes the text as soon
    as the reply is due, and Codex itself keeps it until the turn ends.
  - A reply that waits this way has a button "Send now", where the
    session's adapter can put a text into a turn that runs. The server
    then leases the text to the adapter's next request, marked as sent
    now, without waiting for the turn's end, and the adapter puts it into
    the running turn.
  - Claude Code's module tells the server whether a turn runs, and the
    plugin's hook puts a text that was sent now into the running turn
    (below). The owner picked a run of such a hook, on which the button
    in Claude Code rested, and settled its form in this record (owner,
    2026-12-10). A prompt that the plugin submitted while a turn waited on
    a shell command did not reach that turn. Claude Code queued it and
    started it as a turn of its own after that turn ended (run, Claude
    Code 2.1.334, 2026-12-10). A hook that ran after each tool call asked
    the server for the text, and the text reached the running turn when
    the shell command ended. The model acted on it before the turn ended
    (run, Claude Code 2.1.334, 2026-12-10). So the text reaches the turn
    at the end of the turn's next tool call. Where the turn ends without
    another tool call, the session is idle, and the module submits the
    text as a prompt like any other reply.
  - Codex takes a text only for after its turn: `codex queue` stores it,
    and Codex starts it when the turn has ended. So a session of Codex
    shows no such button. The server does not know whether a turn runs
    there, and a reply reads as delivered from the moment it is stored.

### Order, at least once, and refusals

- **The replies of one unit are delivered in the order in which the owner
  sent them.** The server leases the next one only when the one before it
  is delivered.
- **A reply can arrive twice, and none is lost.** The owner set the rule
  for every such choice: "when needing to decide on delivery consistency
  algorithms, prefer 'at least once' over 'at most once'" (owner,
  2026-12-08). The server leases a reply again where no
  report of its delivery reached it within the minute, and the agent can have
  taken the reply all the same: the server ended before the report was
  written, the command of the report failed, or `codex queue` stored the
  text and did not end in time. The program cannot tell these from a
  reply that the agent never took, and Codex cannot tell the second delivery
  from a new text. A report that finds no server is kept in a file and
  applied when a server runs again (below), so a server that ends and
  starts by itself delivers nothing twice. The first line names the reply's
  id, so the session sees that it is the same reply, and the command
  that the text names prints nothing as new the second time.
- **A reply that the agent refused** is queued, and an event keeps the time
  of the refusal and the session. It is not leased for that session again by
  itself until a command that the session itself ran arrives, which shows
  that a turn runs there again, or until the owner queues it again, or
  until the unit moves. That a turn runs again is in the server's
  memory alone. After a restart the reply waits for the next such command
  once more, and it is not lost.

### What the web shows

- **The web shows when a reply was delivered and when it was read**, and the
  time of the first step or post of that session after the read. Each is
  an event. A read says that the session ran the command which printed
  the reply, so the reply's text was in a turn of the model. It does not
  say that the model acted on it, which the step or the post after it
  shows.
- **The list of what waits names a reply as not delivered** while it is
  queued or leased, as not read while it is delivered, and a refused one as
  refused. The unit's view shows the state of each reply with its
  times. Every reply that was delivered or read has a button that queues it
  again, for the session that holds the unit then, whatever the session
  did since.

### How a reply reaches Claude Code

- **The installer writes a plugin with one module of plain JavaScript and one
  hook** into the user's skills folder, where Claude Code loads it
  ([0012](0012-katai-installs-itself-into-each-agent-from-its-binary.md)).
  The plugin knows the names of five commands of katai and nothing of the
  server: no address and no route. It keeps no state of katai and decides
  nothing. The module passes the session's id to each of its four commands as
  an argument, because a process that a module starts does not have it in its
  environment (run).
- **The module does three things:**
  1. In a loop, it runs `katai session next` with the session's current id
     and whether a turn runs. The command asks the server, which holds the
     request for up to 20 seconds, and prints nothing, or one line that
     names the reply on its way and the attempt, with the text below it.
     This call is also how the program knows that the session lives, and
     that the session can be woken. The module paces its calls as the
     owner set it: "Start with 1 seconds, exponential backoff until 16
     seconds" (owner, 2026-12-08). After a call that printed a text it
     starts the next one at once. After a call that printed nothing it
     starts the next one no sooner than a pause after the start of that
     call. The pause is 1 second at first, doubles with each call that
     printed nothing, up to 16 seconds, and is 1 second again after a text.
     The pause counts from the start of a call, so a call that the server
     held for 20 seconds is followed at once, and a reply never waits for
     the pause while a server runs. A server that does not answer, or one
     that answers at once, costs one process in 16 seconds.
  2. Where a text came and the session is still idle, it submits the text
     as a prompt, and runs `katai session ack` with that first line and
     the id of the conversation that it submitted to. Where Claude Code
     drops the prompt, it runs `katai session nack`. The outside tool's
     source shows that Claude Code drops a prompt after the owner stopped
     the session, until the owner types again. Where the session is no
     longer idle when the text comes, it submits nothing and reports
     nothing, and the reply is queued again after its minute. A text that
     the owner sent now reaches the module only while the session is idle,
     and the module then submits it like any other.
  3. It tells the program of a clear, a compaction and the session's end
     with `katai session changed`, as record
     [0006](0006-katai-identifies-each-session-and-reaches-it.md) says.
- **The plugin's hook runs after each tool call**, in every session that
  loads the plugin. It runs `katai session now`, which reads the session's id
  from the event that Claude Code passes on the command's standard input
  (run), and asks the server for a text that the owner sent now to that
  session. The server answers at once and holds no such request. Where a text
  comes, the command prints it as the hook's added context, which the model
  reads in the running turn. It then reports the delivery as
  `katai session ack` does, with an id that it gives the report. Where no
  server takes the report, it writes it into a file, as the module's
  commands do (below). Where no text comes, or no server answers, it prints
  nothing and ends with success. A hook declared in a settings file asked a
  stand-in server after a tool call, and its text reached the running turn
  (run, Claude Code 2.1.334, 2026-12-10). That the plugin's own hooks file
  declares the hook was read.
- **The server keeps what the plugin does not.** It leases one reply to one
  request: a second process on the same session gets nothing while the reply
  is `leased`. A request of the hook shows the server that a turn runs,
  because Claude Code runs the hook only after a tool call, and a tool
  call runs only in a turn (run, Claude Code 2.1.334, 2026-12-10). The
  server leases a text that the owner sent now to that request, and to the
  module's request once the module reports the session idle.
- **No error of katai becomes a prompt.** Where the command fails, or no
  server takes its request, the command prints nothing and the module asks
  again later. No server takes a request where none answers in time. A server
  that does not serve the command's API version takes none either: it answers
  the greeting, the command's first request, with 404
  ([0007](0007-one-server-per-user-is-started-by-the-user.md)).
- **The five commands keep their form over the versions of katai**, so a
  plugin that a session loaded before an update works with the command after
  it. No command starts a server, and one of the adapter stays silent where
  none answers. After an update the user restarts the server
  ([0007](0007-one-server-per-user-is-started-by-the-user.md)). Until then
  the adapter's commands talk to the old server where it serves their API
  version, and stay silent where it does not, so no reply is pushed in that
  case until the restart.

### Reports, and the files kept while no server runs

- **Two things that the plugin tells must not be lost**, because it tells
  each once and keeps no state of katai: that a reply was delivered, and that
  the session changed. Where no server takes `katai session ack`,
  `katai session changed` or the report of `katai session now`, the command
  writes what it tells into a file of the data folder. The server applies
  those files and removes each, at its start and before it answers any
  request of an adapter.
- **A report has an id of its own, which the module or the hook's command
  gives it**, and the command sends the same id to a server and writes it
  into the file. The event that a report becomes keeps the id. So a report
  that reached the server and whose answer was lost, and that was then
  written into a file as well, is one event, and so is a file that was
  applied before a crash kept it from being removed.
- **The command writes a file beside its target path and renames it**, so the
  server never reads half a file.
- **A delivery that is applied from a file is written as an event** like any
  report of a delivery, before the server queues again what was leased for
  more than a minute, so that a reply that the agent already took is not
  queued and delivered a second time.

### How a reply reaches Codex

- **The server runs `codex queue --thread=<id> --message=<text>`**, with the
  pushed text as the message. Codex stores it and starts a turn when the
  session is idle. The server ends a `codex queue` that has not ended after
  a minute, and the reply is then queued again like any that was leased
  without word.
- **The server runs the `codex` that it finds on its own `PATH`**, which is
  the one of the terminal that the user started `katai serve` in, with the
  home folder of Codex that this environment gives: "Just require codex to be
  in the path for now. If not, katai doesn't work (for now)" (owner,
  2026-12-09). Where no `codex` is on the `PATH`, the server says so when it
  starts and on each reply to a session of Codex, which is then not pushed
  and is read by hand. No request tells the server which program to run.
  katai installs nothing into Codex for this in its first version.
- **`codex queue` reaches a session that a terminal on this machine holds
  open or resumes later.** A session that is connected to a Codex server
  elsewhere, and one that was started without a terminal that waits, as
  `codex exec` does, are not woken: the text is stored and waits for a resume
  of that thread (read).

### The commands that print a reply

- **The text of a reply reaches a session by a command that the session
  runs**: the one that a pushed text names, or one that the session runs by
  itself where nothing was pushed
  ([0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)).
  `katai work-unit list` names the units with what is open in each and with
  the count of replies that are not read, and it prints no reply.
  `katai work-unit view` and `katai message view` print the messages and the
  replies in full, each with the path of its file.
- **For the session that holds the unit, a view prints each reply that
  waits as new, and that print is the read.** A reply waits while its
  request to deliver is open: it was sent, or queued again, and not read
  since. The command prints first and tells the server after the print,
  and the server writes the event of the read, which names the session.
  A command that is killed in between leaves the reply as it was, and
  the next view prints it as new again.
- **This is one rule for every session, with a push or without one.** A
  push carries no text, so a view is where every reply is read. A reply
  that waits is printed under a line that says it is new, so the session
  sees that it has not acted on it. A reply that is read before its text
  was pushed is not pushed.
- **A view by a session that does not hold the unit changes the state of
  no reply.**
- **Every milestone before the one on the agents works by views alone**,
  because the push is not built yet.
- **A `start` that takes a unit
  ([0022](0022-a-unit-is-held-by-one-session.md)) prints each reply that
  waits in the unit as new**, which is the read by the session that calls.
  As with a view, the command tells the server after the print. A
  command that is killed in between leaves the replies waiting for the
  session that now holds the unit. It also prints each reply that
  another session read, where that session called no step and posted
  nothing since, under a line that says so and names that session,
  because that session may still act on it.

### A session that was cleared, closed or replaced

- **Cleared.** In Claude Code a reply that is leased at the moment of a clear
  is submitted by the same module to the conversation that it has then, and
  its report names that one. In Codex the program does not learn of the
  clear. A reply is delivered to the thread of Codex that was left, and it
  waits there. Which session holds the unit then is in record
  [0006](0006-katai-identifies-each-session-and-reaches-it.md).
- **Closed.** In Claude Code a reply for an ended session stays queued. A
  session that is resumed keeps its id and gets it (read). In Codex the
  program does not learn that a session was closed, so the reply is
  delivered, which there means stored, and Codex brings it when the thread is
  resumed (read).
- **A change that the module could not tell.** Claude Code gives a module
  little time at the session's end, and a process that is killed tells
  nothing. The unit then stays with a session that is gone, and its
  replies are named as not delivered. The next post of the session that
  follows into that unit, with `--work-unit`, takes the unit, or its next
  `start` of a stage of the unit, or the owner assigns it.
- **Never reached.** A reply is in the state whatever happens to its
  delivery, and the list of what waits names it as not delivered
  ([0011](0011-the-web-shows-what-waits-and-where-each-unit-stands.md)).
  The owner assigns the unit to a session that lives, and that session
  gets it.
- **Two sessions of one unit.** Both write one run. The unit is with the
  one that posted or started a stage last, and a reply goes there.
- **A session that started a stage and has not posted there yet.** It
  holds the unit from its `start`, so a reply that the owner sends
  before its first post reaches it.
- **A session of Codex in a long turn.** The server runs `codex queue` as
  soon as a reply is due, so the reply is delivered while the turn still
  runs, and Codex holds it (read). Where the unit passes to another
  session in that time, the session of Codex still acts on the reply when
  its turn ends. katai cannot take a text back from Codex.
- **A reply that was delivered to a session that never acted.** It stays
  delivered, and the owner can queue it again for the session that holds the
  unit.

## Rejected alternatives

- **A reply sent now that the module submits as a prompt into the running
  turn of Claude Code.** Record 0006 held it until a run showed that Claude
  Code queues such a prompt and starts it as a turn of its own after the
  running turn ends (run, Claude Code 2.1.334, 2026-12-10). The owner then
  picked a run of a hook after each tool call, and the hook took its place
  when that run passed (owner, 2026-12-10).
- **A view that changes the state of no reply for a session that the
  program can push to**, so that a look at an old decision in the middle of
  a turn swallows no new reply. Record 0006 held it while the reply's
  own text was pushed. Rejected with the push that names a command: a
  view is then where every reply is read, and a second rule for sessions
  that can be pushed to would leave a reply printed and not read.
- **The reply's own text as the pushed prompt**, so that the session runs no
  command to read it. The owner picked it first (2026-12-08), over a
  line that names a command, and record 0006 held it for a day. He gave
  it up when Windows came in (2026-12-09): a command line of Windows
  holds 32,767 characters, which is below the bound of a reply, and
  Codex takes the pushed text as one argument. It also gave no event
  that says a reply was read.
- **A pushed line that names the reply's file**, which the session reads, as
  the owner proposed first: "maybe we should just communicate by files
  [...] and call it a day", with `@<file>` so that the agent puts the
  file's text into the prompt by itself. Rejected by him after a run
  (2026-12-09, Claude Code 2.1.334 and Codex 0.174.0):
  - `@<file>` is put into the prompt only where a person types it into
    Claude Code or passes it to `claude -p`. In a prompt that a plugin
    submits, and in every prompt of Codex, also one of `codex queue`, it
    stays plain text.
  - Told to read the file, Codex read it without a question. Claude Code
    called its read tool and then asked the user, because the user's
    setting kept reads outside the working folders for a question, and
    katai's data folder lies outside every project. A session that
    nobody watches would wait there.
- **A hook of Claude Code that waits in the background and exits with code 2**
  when a reply comes. It needs no code inside the agent, and it was record
  0006's first pick. Rejected after two runs: it starts a turn, and the
  model then judges a hook's notice for itself, which a fresh session
  declined to follow. A cleared session is such a session. A hook that
  cannot reach the server would also have to stay silent in every session
  of the user, where an error exit starts a turn.
- **A command that the session starts in the background and whose end wakes
  it.** Rejected: the model would have to start it at every wait, and the
  owner expects a text that is put into the session.
- **The socket that each Claude Code session listens on.** Rejected: its
  documentation covers how it is found and a part of what it takes, and
  it depends on the platform and on a switch of the vendor (read).
- **A channel of MCP.** Rejected: it works only in a session that was started
  with a flag for it (read).
- **A command that views a unit counting as the delivery of what it
  prints**, which an earlier form of record 0006 had. Rejected after the
  third attack: a session that looks up an old decision in the middle of
  a turn would swallow a new reply without acting on it. What a view
  prints to the session that holds the unit counts as the read instead, and
  the line above the reply says that it is new, so the session sees that it
  has not acted on it.
- **A reply that stays with the session it was queued for when the unit
  passes to another.** Rejected after the same attack: both sessions would
  act on one approval.
- **A fifth state, `confirmed`**, for a reply after whose delivery the
  session ran a command, with the button that queues a reply again only where
  it was missing. Rejected after Codex's attack: in Codex such a command can
  come from the turn that ran before the model read the reply, so the
  state would claim what the program does not know, and take the button
  away where it is needed.
- **A delivery that happens exactly once.** Rejected: the program would need
  the agent to say whether it holds a text, and neither agent does.
- **A view that marks a reply as delivered before it prints it**, which
  record 0006 had. Rejected with the owner's rule of at least once: a command
  that is killed in between would leave a reply that reads as delivered and
  was never seen.
- **A server that runs the Codex which each session's command names**: its
  program, the interpreter where a package runner started it, and its
  home folder. Record 0006 held it, and the owner had accepted that a
  request thereby names a program that the server runs: "Leave it and
  state it" (owner, 2026-12-08). An audit of the design then showed that
  such a path goes stale with every update of a runner's cache, and he
  picked the `PATH` (2026-12-09). What he gives up: a Codex that is
  started through a package runner and is not on the `PATH` is not
  reached, and neither is a session of a second home of Codex.
- **A key of the settings file that names the command of Codex where it is
  not on the `PATH`.** Left out by the owner for now.
- **A module that asks the server itself**, with the address and the routes
  in its code. A run showed that it works, and it saves a process
  per request. Rejected: the module would be a second client of the server
  with a version of its own, and a session that loaded it before an update
  would ask routes that are gone, in silence. The module runs the command,
  which is always the installed one.
- **Codex's app server**, which can start and steer a turn. Rejected: it
  needs a connection that the server keeps to each Codex, its command is
  marked experimental in Codex's own help, and `codex queue` is one command
  that ends.
- **A claim on disk that lets a reply be delivered once and never again**, as
  the outside tool has it. Rejected: its stuck deliveries need the person.
- **A reply that is delivered again and again until a command arrives.**
  Rejected: a session that does not act on it would be woken at the end of
  every turn.

## Consequences

- katai holds one file of JavaScript that runs inside Claude Code. It is
  plain JavaScript without a build, a few dozen lines, and no test of CI
  runs it ([0013](0013-ci-builds-tests-and-releases-the-binary.md)).
- The module and the hook run in every session of a Claude Code that
  loads plugins from the user's skills folder, also in one that never
  uses katai. The module starts one short-lived process every 20 seconds
  per session while a server holds its request, and every 16 seconds
  while none runs. The hook starts one short-lived process after each
  tool call. A session
  where the plugin is turned off, where a policy of an organisation keeps
  it out, or that runs on another machine than the install does not load
  it (read). That a module can run a command that takes 20 seconds was
  read in the outside tool's plugin. A run showed a short command.
- A session has the capability to be woken while the module's last call
  for it is younger than a minute
  ([0003](0003-katai-serves-two-agents-and-adapts-to-each.md)). A session
  that started before katai was installed, or in a Claude Code without
  modules, gets the step's base text and is not told that the reply
  arrives by itself.
- The loop of the module was not run as a whole. One run asked a stand-in
  server once a second, and another ran a short command once. The work
  item that builds the adapter runs the loop with a stopped turn, a minute
  that passes, a clear, a resume and the handover.
- Whether a module's command finds `katai` on its `PATH` in the desktop
  application and in the editor extension was not run.
- A session of Codex gets the frame of its stage with every `start`,
  because the program does not learn of a compaction there. That costs
  the frame's length at each reply.
- The interface of such a module exists from Claude Code 2.1.287. Its
  documentation is public, and a release of the agent can change it.
- A reply that arrives while a turn runs, and that the owner did not send
  now, waits for the turn's end. In Claude Code a reply that the owner
  sends now goes through the hook. In Codex the wait for the turn's end
  was read and not run, and the same holds for a turn that the owner
  interrupted, and for a thread that is closed and resumed later.
- Claude Code names the plugin as the sender of a prompt that the module
  submits (read). A fresh session that got katai's pushed text ran the
  command that prints the reply and then the one that resumes the unit,
  where a stand-in named `katai` printed the reply and the step (run,
  Claude Code 2.1.334, 2026-12-10; run, Codex 0.173.0 with
  `--sandbox workspace-write`, 2026-12-10). Codex's shell takes its
  `PATH` from the user's shell profile, and not from the process that
  started Codex, so its session found the stand-in only in a folder on
  the profile's `PATH` (run, Codex 0.173.0, 2026-12-10).
- A reply costs the session one command more than a pushed text would,
  and a reply that was delivered is not yet in the model's turn. The web
  shows that as delivered and not read.
- For the owner's own words in a unit the pushed text names
  `katai work-unit view`, which prints the whole unit with the new reply
  marked. A view that prints only what is new comes with a unit whose
  length makes that hurt.
- In Codex a cleared session's reply goes to the thread of Codex that was
  left. Whether Codex then runs that thread where the owner does not see
  it was not run. Codex's documentation gives a time of rest after which a
  thread without a viewer is unloaded, and this record rests on no length
  of it. The work item that builds the adapter runs it. Hooks for Codex, which
  would tell the program of the new thread, come with a unit where that
  cost a reply. They need the user's trust in the agent, again after each
  change of a hook (read).
- A reply that was delivered to a thread of Codex is stored by Codex, and
  katai cannot take it back. Where the owner assigns the unit to
  another session and queues the reply again, a later resume of the old
  thread of Codex brings the reply there too. Its first line names the
  reply and the message, and the state shows which session holds the
  unit.
- A reply that is delivered tells the owner that the agent took it, and not
  that the model acted on it. A turn that fails after the delivery leaves the
  reply delivered, and the unit's view shows that no step and no post
  followed.
- The `codex` on the server's `PATH` can be another version than the one
  that started a session, and another copy. `codex queue` of a copy of
  Codex 0.174.0 reached an idle session that the installed Codex 0.173.0
  had started, with the same home folder of Codex (run, Codex 0.173.0 and
  0.174.0, 2026-12-10). A copy with another home folder was not run.
- A user whose Codex is not on the `PATH`, as where a package runner
  starts it, gets no reply pushed into Codex until it is.
- The text of a reply to Codex is an argument of a command, so it shows in
  the machine's list of processes while that command runs, and the
  operating system bounds its length. The owner accepted both: "for now,
  this is an acceptable limitation", with the bound on a reply (owner,
  2026-12-08).
- Codex calls a conversation a thread. In this record "the thread of
  Codex" is that.
- No request names the program that the server runs
  ([0015](0015-whoever-reaches-the-server-is-trusted.md)).
- A report of a delivery that is lost delivers the reply a second time.
  A report that finds no server is kept in a file, so a report is lost
  only where its command is killed before it reaches a server or writes
  its file.
- The plugin's way is the outside tool's way, and the owner had named it
  as the way to take before the hook was tried: "we already decided earlier
  to take [that] approach, which is a claude code mod" (owner, 2026-12-08).
