# 0006. katai identifies each session by its agent's own id and pushes the owner's replies into it

Date: 2026-12-08

## Context

Several sessions work side by side, in one repository or in several
([0001](0001-katai-is-one-program-with-a-web-view.md)). The owner replies
to a message on the web, minutes or hours after a session posted it. His
first reply to a review took 8 minutes at the median and 166 minutes at the
90th percentile. He decided that "after the owner answers on the web, the
session goes on by itself where the agent can" (owner, 2026-12-08), and
asked for this part by name: "We'll need a system to properly identify and
reach the different active agents, needs to be properly designed" (owner,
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
only read. A cell that names its own run was run with the version and on the date
that it names, and every
other cell marked "(run)" was run with Claude Code 2.1.334 and Codex
0.174.0 on 2026-12-08
([0003](0003-katai-serves-two-agents-and-adapts-to-each.md)):

| Question                              | Claude Code                                                                                                     | Codex                                                                                                         |
| ------------------------------------- | --------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| What a session is                     | one conversation, with an id that is also the name of its session file (read)                                   | one thread, with an id                                                                                        |
| How a command learns the id           | `CLAUDE_CODE_SESSION_ID` (run)                                                                                  | `CODEX_SESSION_ID`, which a subagent keeps from its main session (run, Codex 0.173.0, 2026-12-15)             |
| What a clear does                     | a new id in the same process, which a plugin's code sees at once (run)                                          | a new `CODEX_SESSION_ID` after `/new` (run, Codex 0.173.0, 2026-12-15)                                        |
| What keeps the id                     | a compaction and a resume (read)                                                                                | `codex exec resume <id>` (run, Codex 0.173.0, 2026-12-15); a compaction (read)                                |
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
documentation at hand (2026-12-08). Three of its cases shaped this record.
A command of a turn that already ran says nothing about a reply that Codex
stored during that turn. Each run of `codex queue` makes a new id for what
it stores, so Codex cannot tell a second delivery of one reply from a new
reply. And a shell that one agent started inside the other has the ids of
both in its environment.

## Decision

### What a session is to the program

A session is one conversation of one agent. Its identity is the pair of
the agent and the agent's own id of the conversation. The program gives it
no id of its own: the pair names it in every event and stands in the routes
of the adapter.

The program learns of a session from every command of katai that runs in
it: the command sends the pair, the folder it runs in, and the adapter's
data on how the session is reached. In Claude Code the plugin below also
reports a session from its start to its end. The command never asks the
model for an id
([0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)).

- **A subagent's command carries the id of its main session.** A Claude
  Code subagent's shell has the main session's `CLAUDE_CODE_SESSION_ID`. A
  Codex subagent has a thread of its own in `CODEX_THREAD_ID` and keeps the
  main session's `CODEX_SESSION_ID`, which is the main session's thread.
  The environments of a subagent and its main session differ in nothing
  else (run, Claude Code 2.1.347 and Codex 0.173.0, 2026-12-15). So a
  subagent counts as its main session, and what it posts is posted by that
  session (owner, 2026-12-15).
- **Where the environment names a session of both agents**, one agent runs
  inside the other, and each wrote its own variable (run, Claude Code
  2.1.347 and Codex 0.173.0, 2026-12-15). The command cannot tell which
  session calls, so it exits 2 and says so (owner, 2026-12-15).
- **Where the environment names a session of one agent**, the command
  takes that session (owner, 2026-12-15).

A session has one of four states, which the view of a thread shows:

- `busy`: a turn runs, which the adapter's module in Claude Code (below)
  said at its last call, or a
  command of the session arrived within the last minute.
- `idle`: no turn runs and a reply can reach the session. In Claude Code
  the module's last call is younger than a minute and named no turn. In
  Codex nothing says it, so a session of Codex is never `idle`.
- `unknown`: the program cannot tell. Every session is `unknown` a minute after
  the last thing that the program saw of it, and after a restart of the
  server.
- `ended`: the module said so. A session that calls again lives again.

The session id says where a reply goes. It does not group anything: the
thread does that
([0008](0008-a-document-is-markdown-with-marked-parts.md)).

### What the program pushes

The program pushes a short text, which tells the session that a reply is
there and names the command that prints it. The session reads the reply
with that command. The owner picked it: "Only the command
`katai message view`, in both agents", which "also avoids issues with
permission directories and should provide another event to track in the
thread that the reply was actually read" (owner, 2026-12-09). What is pushed follows from an event of the
thread's log
([0005](0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md)),
and is due from the moment that event is written: a reply to a message,
the owner's own words in a thread, or the notice of an assignment. Its
first line names the reply, the message that it answers and the thread
([0008](0008-a-document-is-markdown-with-marked-parts.md)):

```
katai: reply 01a25549-5698-7c3a-9d41-5e0b6f2a8c17 to message 01a2553e-2010-7b22-8f03-2d9c41a7e650, "The cursor of the feed", in the thread of unit 41, "Paging for the feed"
Read it: katai message view 01a2553e-2010-7b22-8f03-2d9c41a7e650
Then run: katai step plan start --unit 41
```

- **The second line is the command that prints the reply.** For a reply to
  a message it is `katai message view` with the message's id. For the
  owner's own words in a thread, which answer no message, it is
  `katai thread view` with the thread. The rule that approves katai's
  commands covers both
  ([0012](0012-katai-installs-itself-into-each-agent-from-its-binary.md)),
  and the session reads no file outside its own folders.
- The text is put together when it is leased to an adapter, that is, given
  to one request of the adapter for at most a minute (below), and not when
  the reply is queued, so its last line fits where the unit stands then.
- **In the thread of a unit the text ends with one line, the command that
  resumes the unit**: `katai step <stage> start --unit <number>`. The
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
  the count, and his draft stays. The pushed text is three lines, so no
  command line of any system holds the bound. It is the owner's own, and
  it stays until he lifts it.
- **A reply goes to the session that holds its thread**, and to no other
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)). The session
  that posted into a thread last holds it: "When any coding agent posts in
  a thread / replies to a message / whatever, it assumes ownership of that
  thread and be the next target for a response" (owner, 2026-12-08). The
  session that starts a stage of a unit, with `katai step <stage> start`,
  takes the unit's thread in the same way: asked whether a session that
  starts a stage takes the thread, the owner picked "Open takes the
  thread", because "a thread and steps are somewhat the same" (owner,
  2026-12-08). The owner can also assign a thread to another session on
  the web, also to one of the other agent, and only to one that works in
  the thread's repository
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)). The binding
  follows a session
  over a clear. Nothing else moves it: no command that views, and no
  other step of a stage.
- **An assignment tells the session.** When the owner assigns a thread,
  the program pushes one line to the new session, which names the thread
  and the command that prints it, `katai thread view`. The line goes
  before the replies of the thread that are queued. It is delivered as a
  reply is: the event of the assignment queues it, its first line names
  the id of that event, and its delivery is an event. A post that moves a
  thread needs no such line.
- **A reply on its way belongs to its thread, and names no session until
  it is delivered.** It has one of four states:
  - `queued`: no agent has it. It goes to whichever session holds the
    thread when an adapter asks, and it waits where no session holds the
    thread, because its session took another one
    ([0008](0008-a-document-is-markdown-with-marked-parts.md)). A reply is queued by the event that sent
    it.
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
  - `read`: a command of the session that holds the thread printed the
    reply, and the event names that session (below). It completes the
    request to deliver. A reply that was read is leased to no adapter any
    more, also where it was never delivered. A reply that was delivered and
    not read still waits: where the thread moves, a view of the session
    that holds it then prints it as new.
- **A reply waits until the session's work is done, unless the owner
  sends it now.** "by default, sending a message should wait until the
  session's work is done. Very often it sends a message, but continues
  doing other work, and we wouldn't want to disrupt that process (too
  much). The user has an additional button to override, 'send now',
  after it has submitted its reply" (owner, 2026-12-09).
  - The server leases a pushed text to an adapter only for a session that
    is idle, and the web says that the reply waits for the session's
    work.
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
- **The replies of one thread are delivered in the order in which the owner
  sent them.** The server leases the next one only when the one before it
  is delivered.
- **A thread that moves takes its queued replies along, and no reply that
  is leased or delivered.** The binding changes at once, by a post and by the
  owner's assignment alike. A reply that is leased at that moment is not
  called back. Where its adapter then reports it delivered, the event names the
  earlier holder, and the web shows that.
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
- **The web shows when a reply was delivered and when it was read**, and the
  time of the first step or post of that session after the read. Each is
  an event. A read says that the session ran the command which printed
  the reply, so the reply's text was in a turn of the model. It does not
  say that the model acted on it, which the step or the post after it
  shows.
- **A reply that the agent refused** is queued, and an event keeps the time
  of the refusal and the session. It is not leased for that session again by
  itself until a command that the session itself ran arrives, which shows
  that a turn runs there again, or until the owner queues it again, or
  until the thread moves. That a turn runs again is in the server's
  memory alone. After a restart the reply waits for the next such command
  once more, and it is not lost.
- The list of what waits names a reply as not delivered while it is
  queued or leased, as not read while it is delivered, and a refused one as
  refused. The thread's view shows the state of each reply with its
  times. Every reply that was delivered or read has a button that queues it
  again, for the session that holds the thread then, whatever the session
  did since.

### How a reply reaches a session

**Claude Code.** The installer writes a plugin with one module of plain
JavaScript and one hook into the user's skills folder, where Claude Code
loads it
([0012](0012-katai-installs-itself-into-each-agent-from-its-binary.md)). The
plugin knows the names of five commands of katai and nothing of the server:
no address and no route. It keeps no state of katai and decides
nothing. The module passes the session's id to each of its four commands as
an argument, because a process that a module starts does not have it in its
environment (run). The module does three things:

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
   the session, until the owner types again. Where the session is no longer idle when the
   text comes, it submits nothing and reports nothing, and the reply is
   queued again after its minute. A text that the owner sent now reaches
   the module only while the session is idle, and the module then submits
   it like any other.
3. It runs `katai session changed` at a clear, with the id before and
   after, at a compaction and at the session's end. A clear is a
   conversation that a new and empty one replaces in the same process,
   and only that makes the threads follow. A load of another conversation
   that already exists, as a resume does, ends the one and starts the
   other, and no thread follows. The interface of a module has an event
   for each of these (read in the outside tool's plugin and in the
   interface's public declarations, and not run).

The plugin's hook runs after each tool call, in every session that loads
the plugin. It runs `katai session now`, which reads the session's id from
the event that Claude Code passes on the command's standard input (run),
and asks the server for a text that the owner sent now to that session.
The server answers at once and holds no such request. Where a text comes,
the command prints it as the hook's added context, which the model reads
in the running turn. It then reports the delivery as `katai session ack`
does, with an id that it gives the report. Where no server takes the
report, it writes it into a file, as the module's commands do (below).
Where no text comes, or no server answers, it prints nothing and ends with
success. A hook declared in a settings file asked a stand-in server after
a tool call, and its text reached the running turn (run, Claude Code
2.1.334, 2026-12-10). That the plugin's own hooks file declares the hook
was read.

The server keeps what the plugin does not. It leases one reply to one
request: a second process on the same session gets nothing while the reply
is `leased`. A request of the hook shows the server that a turn runs,
because Claude Code runs the hook only after a tool call, and a tool
call runs only in a turn (run, Claude Code 2.1.334, 2026-12-10). The
server leases a text that the owner sent now to that request, and to the
module's request once the module reports the session idle.

Where the command fails, or no server takes its request, the command
prints nothing and the module asks again later. No server takes a request
where none answers in time. A server that does not serve the command's API
version takes none either: it answers the greeting, the command's first
request, with 404
([0007](0007-one-server-per-user-is-started-by-the-user.md)). No
error of katai becomes a prompt.

Two things that the plugin tells must not be lost, because it tells each
once and keeps no state of katai: that a reply was delivered, and that the
session changed. Where no server takes `katai session ack`,
`katai session changed` or the report of `katai session now`, the command
writes what it tells into a file of the data folder. The server applies those files and removes each, at its
start and before it answers any request of an adapter.

- **A report has an id of its own, which the module or the hook's command
  gives it**, and the
  command sends the same id to a server and writes it into the file. The
  event that a report becomes keeps the id. So a report that reached the
  server and whose answer was lost, and that was then written into a file
  as well, is one event, and so is a file that was applied before a crash
  kept it from being removed.
- **The module numbers what it tells of a session's changes**, one after
  the other within its process, and the server applies the changes of one
  process in that order, whatever the names or the times of the files
  say. Between two processes the time of the report decides.
- The command writes a file beside its target path and renames it, so the
  server never reads half a file.

- A delivery that is applied from a file is written as an event like
  any report of a delivery, before the server queues again what was leased for
  more than a minute, so that a reply that the agent already took is not
  queued and delivered a second time.
- A change is a fact: the id before, the id after and its time. It is
  one event of the root log
  ([0005](0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md)).
  Applying it writes one event into the log of the thread that the
  earlier id held at that time and still holds, which binds the thread to
  the session that the change names. A session holds one thread at a
  time ([0008](0008-a-document-is-markdown-with-marked-parts.md)), so
  that is one thread or none. Where that session was itself left later,
  the thread goes on by the next change of that session, and so on.
  Where the server ends before that event is written, it writes it at
  its next start.
- One session can be left more than once: a conversation that was cleared
  can be loaded again and cleared again. The sessions that follow one
  another are therefore a tree, and the rule names no end of a chain. It
  reads who held a thread at the time of the change, so the order in which
  changes are applied does not matter, and a change that is applied twice
  changes nothing the second time.

The five commands keep their form over the versions of katai, so a plugin
that a session loaded before an update works with the command after it. No
command starts a server, and one of the adapter stays silent where none
answers. After an update the user restarts the server
([0007](0007-one-server-per-user-is-started-by-the-user.md)).
Until then the adapter's commands talk to the old server where it serves
their API version, and stay silent where it does not, so
no reply is pushed in that case until the restart.

**Codex.** The server runs `codex queue --thread=<id> --message=<text>`,
with the pushed text as the message. Codex stores it and starts a turn when the
session is idle. The server ends a `codex queue` that has not ended after
a minute, and the reply is then queued again like any that was leased
without word. The server runs the `codex` that it finds on its own `PATH`, which is the
one of the terminal that the user started `katai serve` in, with the home
folder of Codex that this environment gives: "Just require codex to be in
the path for now. If not, katai doesn't work (for now)" (owner,
2026-12-09). Where no `codex` is on the `PATH`, the server says so when it
starts and on each reply to a session of Codex, which is then not pushed
and is read by hand. No request tells the server which program to run.
katai installs nothing into Codex for this in its first version.

`codex queue` reaches a session that a terminal on this machine holds open
or resumes later. A session that is connected to a Codex server elsewhere,
and one that was started without a terminal that waits, as `codex exec`
does, are not woken: the text is stored and waits for a resume of that
thread (read).

### The commands that print a reply

The text of a reply reaches a session by a command that the session runs:
the one that a pushed text names, or one that the session runs by itself
where nothing was pushed
([0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)).
`katai thread list` names the threads with what is open in each and with
the count of replies that are not read, and it prints no reply.
`katai thread view` and `katai message view` print the messages and the
replies in full, each with the path of its file.

- **For the session that holds the thread, a view prints each reply that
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
- A view by a session that does not hold the thread changes the state of
  no reply.
- Every milestone before the one on the agents works by views alone,
  because the push is not built yet.
- `katai step <stage> start` is how a session takes up a run, so a
  `start` that begins or picks up a run binds the run's thread to the
  session that calls. The thread that the session held is let go
  ([0005](0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md)),
  so typing `katai-start` in a session that waits on another unit leaves
  that unit's replies waiting until a session takes it up. Where the
  session held a seed run without a brief, or a run of `setup` typed
  alone, that run ends, and the program archives its thread. A `start` that
  is refused, or that lists several waiting units, begins no run and binds
  no thread, and the session keeps the thread that it holds. The replies
  that wait in the thread that a `start` binds go to the session that
  calls, and the command prints each as new, which is the read by that session.
  As with a view, the command tells the server after the print. A
  command that is killed in between leaves the replies waiting for the
  session that now holds the thread. It also prints each reply that
  another session read, where that session called no step and posted
  nothing since, under a line that says so and names that session,
  because that session may still act on it. A `start` by the session
  that already holds the thread, as the last line of a pushed text asks
  for, moves nothing.
- No command that views moves a binding, and no step of a stage other
  than `start`.

### A session that was cleared, closed or replaced

- **Cleared.** In Claude Code the module tells the program that the new id
  follows the old one, and the thread of the old one goes to the new one. A
  reply that is leased at that moment is submitted by the same module to
  the conversation that it has then, and its report names that one. In
  Codex the program does not learn of the clear (read). A reply is delivered
  to the thread of Codex that was left, and it waits there. The session
  that follows holds katai's thread from its next post, or from its next
  `start` of a stage.
- **Closed.** In Claude Code a reply for an ended session stays queued. A
  session that is resumed keeps its id and gets it (read). In Codex the
  program does not learn that a session was closed, so the reply is
  delivered, which there means stored, and Codex brings it when the thread is
  resumed (read).
- **A change that the module could not tell.** Claude Code gives a module
  little time at the session's end, and a process that is killed tells
  nothing. The thread then stays with a session that is gone, and its
  replies are named as not delivered. The next post of the session that
  follows takes the thread, or its next `start` of a stage, or the owner
  assigns it.
- **Never reached.** A reply is in the state whatever happens to its
  delivery, and the list of what waits names it as not delivered
  ([0011](0011-the-web-shows-what-waits-and-where-each-unit-stands.md)).
  The owner assigns the thread to a session that lives, and that session
  gets it.
- **Two sessions of one unit.** Both write one run. The thread is with the
  one that posted or started a stage last, and a reply goes there.
- **A session that started a stage and has not posted there yet.** It
  holds the unit's thread from its `start`, so a reply that the owner sends
  before its first post reaches it.
- **The handover between two stages.** In Claude Code the handover
  replaces the conversation in its process, which is a clear, so every
  thread of the earlier conversation follows, also one of other work.
- **A session of Codex in a long turn.** The server runs `codex queue` as
  soon as a reply is due, so the reply is delivered while the turn still
  runs, and Codex holds it (read). Where the thread passes to another
  session in that time, the session of Codex still acts on the reply when
  its turn ends. katai cannot take a text back from Codex.
- **A reply that was delivered to a session that never acted.** It stays
  delivered, and the owner can queue it again for the session that holds the
  thread.

## Rejected alternatives

- A reply sent now that the module submits as a prompt into the running
  turn of Claude Code. The record held it until a run showed that Claude
  Code queues such a prompt and starts it as a turn of its own after the
  running turn ends (run, Claude Code 2.1.334, 2026-12-10). The owner then
  picked a run of a hook after each tool call, and the hook took its place
  when that run passed (owner, 2026-12-10).
- A view that changes the state of no reply for a session that the
  program can push to, so that a look at an old decision in the middle of
  a turn swallows no new reply. This record held it while the reply's
  own text was pushed. Rejected with the push that names a command: a
  view is then where every reply is read, and a second rule for sessions
  that can be pushed to would leave a reply printed and not read.
- The reply's own text as the pushed prompt, so that the session runs no
  command to read it. The owner picked it first (2026-12-08), over a
  line that names a command, and this record held it for a day. He gave
  it up when Windows came in (2026-12-09): a command line of Windows
  holds 32,767 characters, which is below the bound of a reply, and
  Codex takes the pushed text as one argument. It also gave no event
  that says a reply was read.
- A pushed line that names the reply's file, which the session reads, as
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
- A hook of Claude Code that waits in the background and exits with code 2
  when a reply comes. It needs no code inside the agent, and it was this
  record's first pick. Rejected after two runs: it starts a turn, and the
  model then judges a hook's notice for itself, which a fresh session
  declined to follow. A cleared session is such a session. A hook that
  cannot reach the server would also have to stay silent in every session
  of the user, where an error exit starts a turn.
- A command that the session starts in the background and whose end wakes
  it. Rejected: the model would have to start it at every wait, and the
  owner expects a text that is put into the session.
- The socket that each Claude Code session listens on. Rejected: its
  documentation covers how it is found and a part of what it takes, and
  it depends on the platform and on a switch of the vendor (read).
- A channel of MCP. Rejected: it works only in a session that was started
  with a flag for it (read).
- A command that views a thread counting as the delivery of what it
  prints, which an earlier form of this record had. Rejected after the
  third attack: a session that looks up an old decision in the middle of
  a turn would swallow a new reply without acting on it.
  It stays for a session that the program cannot push to, where it is the
  only way.
- A reply that stays with the session it was queued for when the thread
  passes to another. Rejected after the same attack: both sessions would
  act on one approval.
- A command with which a session takes a thread over, `katai thread
take`. Rejected by the owner: "an agent can never take over a thread
  themselves". A session gets a thread by posting into it or by starting a
  stage of its unit, which he decided afterwards, and by no command that
  exists only to take one.
- A thread that only a post moves, so that a session which starts a stage
  holds the unit's thread from its first post there. This record held it
  for some hours, with the reason that a session which only started a
  stage has said nothing to the owner yet. Rejected by the owner, who
  found it odd that a session starts a stage and does not own the thread:
  "to me it seems like they should be identical" (owner, 2026-12-08).
- A `start` that hands the queued replies to the calling session and
  leaves the thread with another session, which this record had
  beside the rule that a reply goes to the holder and to no other.
  Rejected after a review of the design: the holder would miss a reply
  and get the next one, and the session that got the first would get
  none after it.
- A thread that every step of a stage moves to the session that calls it.
  Rejected by the owner with his pick of "Open takes the thread": two
  sessions that cross on one run would pass the thread back and forth
  with each step.
- A fifth state, `confirmed`, for a reply after whose delivery the session
  ran a command, with the button that queues a reply again only where it
  was missing. Rejected after Codex's attack: in Codex such a command can
  come from the turn that ran before the model read the reply, so the
  state would claim what the program does not know, and take the button
  away where it is needed.
- An assignment that waits while a reply of the thread is leased. Rejected
  after the same attack: a waiting assignment is a state of its own that
  has to survive a restart, and a reply that an agent already holds can be
  called back in neither agent.
- A delivery that happens exactly once. Rejected: the program would need the
  agent to say whether it holds a text, and neither agent does.
- A view that marks a reply as delivered before it prints it, which this
  record had. Rejected with the owner's rule of at least once: a command
  that is killed in between would leave a reply that reads as delivered and
  was never seen.
- A server that runs the Codex which each session's command names: its
  program, the interpreter where a package runner started it, and its
  home folder. This record held it, and the owner had accepted that a
  request thereby names a program that the server runs: "Leave it and
  state it" (owner, 2026-12-08). An audit of the design then showed that
  such a path goes stale with every update of a runner's cache, and he
  picked the `PATH` (2026-12-09). What he gives up: a Codex that is
  started through a package runner and is not on the `PATH` is not
  reached, and neither is a session of a second home of Codex.
- A key of the settings file that names the command of Codex where it is
  not on the `PATH`. Left out by the owner for now.
- A module that asks the server itself, with the address and the routes in
  its code. A run showed that it works, and it saves a process
  per request. Rejected: the module would be a second client of the server
  with a version of its own, and a session that loaded it before an update
  would ask routes that are gone, in silence. The module runs the command,
  which is always the installed one.
- Codex's app server, which can start and steer a turn. Rejected: it needs
  a connection that the server keeps to each Codex, its command is marked
  experimental in Codex's own help, and `codex queue` is one command that
  ends.
- An id of katai's own per session. Rejected: the session would have to
  keep it, and the agent's id is already in every command's environment.
- A claim on disk that lets a reply be delivered once and never again, as
  the outside tool has it. Rejected: its stuck deliveries need the person.
- A reply that is delivered again and again until a command arrives.
  Rejected: a session that does not act on it would be woken at the end of
  every turn.
- A reply that goes to every session that posted into its thread.
  Rejected by the owner: a thread is bound to a single session.
- Two ways could pick one session where a command has both agents'
  variables. The command could walk up its parent processes and take the
  agent whose process it meets first, or each session could set a marker
  for its own commands. Rejected by the owner: "No process walk, no
  marker, no `sysinfo`" (owner, 2026-12-15). `sysinfo` is the Rust crate
  that the walk would have used to read the parent processes.

## Consequences

- A command trusts the variable of one agent. A terminal opened in a tmux
  server that an agent's shell command started inherits that session's
  variable, and a command typed there reads as that session. The owner
  leaves this case unhandled: "we trust the session variables. in general,
  unless it's about security, we assume well behaving users / agents that
  don't do anything weird" (owner, 2026-12-15).
- A session of one agent that runs inside the other cannot run the
  commands of katai that need to know which session calls them, because
  such a command is refused where both agents' variables are set.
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
  item that builds the adapter runs the loop with a stopped turn, a minute that
  passes, a clear, a resume and the handover.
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
- For the owner's own words in a thread the pushed text names
  `katai thread view`, which prints the whole thread with the new reply
  marked. A view that prints only what is new comes with a thread whose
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
  katai cannot take it back. Where the owner assigns katai's thread to
  another session and queues the reply again, a later resume of the old
  thread of Codex brings the reply there too. Its first line names the
  reply and the message, and the state shows which session holds the
  thread.
- A reply that is delivered tells the owner that the agent took it, and not
  that the model acted on it. A turn that fails after the delivery leaves the
  reply delivered, and the thread's view shows that no step and no post followed.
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
- Two sessions that call steps of one run can cross, and the thread goes
  back and forth between them with each post and each `start`.
- Codex calls a conversation a thread. In this record "the thread of
  Codex" is that, and "a thread" alone is katai's.
- Nothing proves an id. Whatever reaches the server can call as any
  session, and no request names the program that the server runs
  ([0015](0015-whoever-reaches-the-server-is-trusted.md)).
- A report of a delivery that is lost delivers the reply a second time.
  A report that finds no server is kept in a file, so a report is lost
  only where its command is killed before it reaches a server or writes
  its file.
- A session that starts a stage of a unit takes the unit's thread, also
  from a session that still works on that unit. The view of the unit
  names the session that holds the thread and the session that called the
  last step.
- The plugin's way is the outside tool's way, and the owner had named it
  as the way to take before the hook was tried: "we already decided earlier
  to take [that] approach, which is a claude code mod" (owner, 2026-12-08).
