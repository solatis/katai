# 0005. The state is one log of events per thread, the documents are Markdown files, and there is no database

Date: 2026-12-08

## Context

The first katai kept its state in files. Each unit had a numbered folder
with its seed report, its plans and the files of its checks. The stage of a
unit was read from `Status:` lines at the top of those files, which the
owner chose over reading it from which files exist (owner, 2026-12-07:
"Status lines"). A session wrote most status lines by hand, and a script
wrote the others. Each stage kept a run file per checkout, which a second
session of the same stage overwrote. Every stage had its own copy of the
code that reads a plan's header, and five copies of the reads of git and
GitHub. A review and its answer were in no file at all.

The program now serves several sessions and a web view at once
([0001](0001-katai-is-one-program-with-a-web-view.md)). The owner's
directions for the state were: "I very much think of a combination of
sqlite + vanilla markdown, but we can also do .json / .jsonl + markdown.
actually, i'm not sure at all", and "I think very much in a 'projection' +
'events' + 'subscribe to projection changes' way", as in an earlier program
of his, of which he adds that it "may be complete overkill" and that it
"eventually crumbled under technical debt" (owner, 2026-12-08).

That earlier program was studied before anything was taken from it. It
keeps a list of events in memory, folds one projection from them on the
server, and sends the browser the differences. Its history shows what the
design cost: every read of the page had to become an event, a case of the
fold and a field of the projection; the types were written a second time by
hand for the browser; the fold read untyped payloads, and one mismatch
froze the projection without a sign; the log was never written to disk, so
a restart lost it; and cases for retired events stayed "for replay" that
nothing ran. What held up: one fold on the server, a browser that computes
nothing, and one path for a first load and a reconnect.

The outside tool that katai leaves keeps an append-only file per project
and reads it whole at each start. It moved to SQLite once and moved back,
and its source does not say why.

The first form of this record put the state into one SQLite database, with
a journal of events beside the tables, and rejected events as the truth
because of what they cost the earlier program. The owner came back to it:
"couldn't all thread interactions be modeled as events? [...] And those
threads, are all pretty much one collection of events, right? Shouldn't it
be modeled as such in the data layer as well" (owner, 2026-12-08). Read
again with that question, eleven of the nineteen tables held nothing but
what happened in a thread, cut into tables. And most of what the earlier
program paid does not come from events: it comes from one log in memory,
from a projection that is sent to the browser, and from reads that are
events. The owner picked "Event logs per thread, no database": "moving
away from SQLite is the right choice, because it makes things much more
transparent and SQLite doesn't necessarily solve any real problems for us"
(owner, 2026-12-08). He likes lines of JSON "because of their simplicity
and agents can analyze them easily for e.g. postmortems".

## Decision

What happened is an event, and the events are the truth. A text is a
Markdown file. There is no database.

| What                                                                                                                         | Who reads it                             | Home                                                                           |
| ---------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------- | ------------------------------------------------------------------------------ |
| A text that a session or a reader wrote: the seed report, a plan, "How it works", a message for the owner, a reader's answer | a model or a person, as text             | a Markdown file in the folder of the unit or of the thread                     |
| What happened: a step, a post, a reply with what the owner picked, a reply that was handed, a state that was reached         | the program, and a model or a person too | one line of the log of its thread, `events.jsonl` in the folder of that thread |
| What the owner replied and remarked, as he would read it back                                                                | a model or a person, as text             | a Markdown file beside the message, which the program writes from the event    |
| Where everything stands now                                                                                                  | the program alone                        | the server's memory, which is built from the logs                              |

### The logs

- **Each thread has one log**, the file `events.jsonl` in the thread's
  folder. A unit is a thread
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)), so the log of
  a unit lies in the unit's folder, beside its plans. One line is one
  event, as one object of JSON: its number, its time, its kind, the
  session that caused it where one did, and what it carries.

  ```
  {"seq":4811,"at":"2026-12-08T10:41:07Z","kind":"message_posted","session":["claude-code","9b9e..."],"run":41,"message":12,"name":"plan-review","title":"The cursor of the feed","file":"messages/m0012-plan-review.md"}
  {"seq":4812,"at":"2026-12-08T10:53:20Z","kind":"reply_sent","reply":31,"message":12,"decision":"approve","answers":[{"item":"cursor","picked":["Opaque token"]}],"file":"messages/r0031-to-m0012.md"}
  {"seq":4815,"at":"2026-12-08T10:53:21Z","kind":"reply_handed","reply":31,"session":["claude-code","9b9e..."]}
  ```

- **One more log holds what belongs to no thread**, `<data>/events.jsonl`:
  a repository that a command first ran in, and a session that the program
  first saw, that was cleared into another one, or that ended.
  `<data>` is `~/.local/share/katai`.
- **An event has a kind from a closed list and a type in Rust.** The issue
  that builds each part makes the list exact. What it holds, by what the
  first form of this record kept in tables:

  | In the log of              | Events                                                                                                                                                                                                                                          |
  | -------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
  | a thread                   | the thread was made; a message was posted, with what it showed, which message it replaces and where each earlier comment stands on it; a reply was sent, with the mark of its form, each answer, each comment and its anchors with their places |
  | a thread, for delivery     | a reply or the notice of an assignment was handed, with the session; a reply was refused; the owner queued a reply again; the thread was bound to a session by a post, an `open`, the owner or a clear                                          |
  | a thread that is a unit's  | a run was opened; a step was printed, with the facts that the session reported and whether the frame was printed; a run ended; the unit got its name                                                                                            |
  | a thread that is a unit's  | a unit or an issue reached a state, by a step or by the owner's `katai state set`                                                                                                                                                               |
  | the log that has no thread | a repository was seen, or its remote changed; a session was seen, or the way to reach it changed; a session was cleared into another one, compacted, or ended                                                                                   |

- **What has to hold together is one event, and one event is one line.**
  A reply with its answers, its comments and their anchors is one line,
  and so is a post that also takes the thread. A line is written whole or
  not at all, so no reply exists without its answers, and nothing has to
  be written in two places at once. A command writes a second event only
  where each stands by itself:
  - The first that the program sees of a session or of a repository, and a
    change of how a session is reached, is an event of the log without a
    thread, written before the event of the thread. A crash between the
    two leaves a session that is known and has done nothing.
  - A reply that a command hands by printing it is handed by an event
    after the print
    ([0006](0006-katai-identifies-each-session-and-reaches-it.md)). A
    command that is killed between the two leaves the reply queued.
- **The state of a thread follows from its own log.** What happens to a
  thread is an event of that thread, also where another thing caused it.
  A session that is cleared is one event of the log without a thread, and
  then one event in the log of each thread that the session held, which
  binds that thread to the session that follows. Where the server ends in
  between, it writes at its next start the events that are missing: for
  each thread that the earlier session held at the time of the clear and
  still holds. So the folder of a unit says who held its thread at every
  moment.
- **A number orders the events across all logs.** The server gives each
  event the next number, `seq`, whichever log it goes into. A page
  follows that number
  ([0009](0009-pages-are-rendered-on-the-server.md)).
- **The numbers of threads, messages, replies, runs and units** come from
  the logs as well. Each is one more than the highest that the lines hold
  which the server could read, plus the count of the lines that it could
  not read, so a damaged log never makes the server give a number twice.
  A cut last line counts as no line: nothing was told of it.

### The server

- **Only the server writes a log.** For each command and each request of
  a page it checks what is asked against the state in its memory, appends
  the event's line to the log and has the system write it to the disk,
  applies the event to the state, and tells the open pages
  ([0009](0009-pages-are-rendered-on-the-server.md)). Nothing changes the
  state in another way.
- **At its start the server reads every log** and applies each event
  through the same function that applies a new event. So the code that
  replays runs at every start, and a fix of that function reaches every
  thread at the next start. It finds a log only where a thread's folder
  lies, and never inside a folder of versions.
- **What the state holds** is where each unit and issue stands, the runs,
  the threads with their messages and replies and what is open, which
  session holds each thread, what is on its way to a session, and for each
  part of a page the number of the last event that changed it.
- **What is in memory alone:** whether a session lives right now, a reply
  that was given to an adapter and not yet reported, that a session whose
  agent refused a reply shows a turn again
  ([0006](0006-katai-identifies-each-session-and-reaches-it.md)), the open
  streams of pages and the waiting requests. After a restart every session
  is quiet, every given reply is queued, and a refused reply waits again
  for its session.
- **The last line of a log that is cut off**, because the server ended
  while it wrote, is cut out of the file at the next start, and the server
  says so. Any other line that cannot be read makes its thread unreadable:
  the server names the file and the line, shows the thread as damaged,
  takes no command for it, and serves the others. A line of the log
  without a thread that cannot be read keeps the server from starting.
- **A read is never an event.** A page that is opened, a command that
  views, and the save of a draft write no line. Where the print of a
  command hands a reply, the hand is an event, as every hand is, and the
  view is none.
- **A release that changes the form of an event rewrites the logs once.**
  Each log names the number of its form in its first line. A server that
  starts with a newer form writes each log again beside its place and
  renames it, before it reads any. The program holds the rewrite of each
  earlier form into the next one and runs them one after another, so a
  user who skips a release loses nothing. The function that applies an
  event knows the events of the newest form only, and none that was
  retired. A server that finds a form newer than its own does not start,
  and says so. A step back to an older katai needs the backup of the data
  folder from before the update. A release that renames or removes a step
  rewrites every event that names it, also in the runs that are finished.

### The summaries

The owner asked for something to look at beside the events: "We'll also
want to be able to have metadata next to the events, I think, for quick
inspection", and "some overall index of historical threads" (owner,
2026-12-08). Both are the state, written out. In his words it is "a
serialization of a projection".

- **`thread.json` lies beside each log** and holds the thread as it
  stands: its title, its unit and stage, the last step, each issue with
  its state, the session that holds it, each message with what it asks
  and whether it is open, each reply with its decision and where it is on
  its way, and the number of the last event that it includes.
- **`<data>/threads.jsonl` lists every thread**, one line each, also the
  ones that are long finished: its number, its folder, its repository and
  unit, its title, when it started, the number and the time of its last
  event, and whether something in it waits for the owner. It is one file
  that a person or an agent searches to find a thread of last month.
- **The server writes them and never reads them.** The owner picked "Only
  written". After each event of a thread the server writes that thread's
  `thread.json` whole. It writes `threads.jsonl` whole where a line
  changed, at most once a second. At its start, when it has read the
  logs, it writes every summary again. Each names the number of its last
  event, so a reader who compares it with the log sees how fresh it is.
- **How far a summary can be behind.** A `thread.json` is one event
  behind its log where the server ended between the two. `threads.jsonl`
  can be behind by the events of its last second. Both stay so until a
  server runs again.
- **A thread that is damaged** has a `thread.json` that says so and names
  the line, and `threads.jsonl` lists it as damaged.
- A summary that is wrong or missing changes nothing that the server
  does, because the server builds its state from the logs alone.

### The files

- **What a session or a reader writes is a Markdown file.** The seed report,
  the plans, "How it works", the candidates, the record of the postmortem,
  the tasks and answers of the readers and the messages that a session
  posts for the owner lie in the unit's folder,
  `<data>/repos/<host>/<owner>/<repo>/units/<number>-<slug>/`, with the
  readers' files in `checks/`. A unit keeps every file, and no stage deletes
  one.
- **Every thread's folder has the same parts**: `events.jsonl`,
  `thread.json`, `messages/` with the documents and the replies, and
  `drafts/`. A unit's folder holds the unit's documents beside them.
- **A file that an event names is on the disk before the event.** The
  document of a message, the text of each of its embeds and the bytes of
  a figure are files beside each other, and the event of the post names
  them. The server has the system write each file and its folder to the
  disk before it appends the event. A file whose event was never written
  is named by nothing, and its number is free. Before the server writes
  the files of a number, it moves each file of that number that no event
  names into `lost/` of the folder, so the files of a post that a crash
  cut never lie beside the next post of that number.
- **The owner's reply to a message is also written as a Markdown file**
  into `messages/` of the thread's folder, beside the document as he saw
  it. The event holds the typed reply that the program acts on. The file
  holds the same reply as text, for the postmortem's reader and for a
  search across units. The file is derived: the server writes it after the
  event, and at its start it writes the file of each reply that has none
  or an empty one.
  Each reply is a file of its own, named by its number and the message
  that it answers, as `r0031-to-m0012.md` beside `m0012-plan-review.md`,
  so a second reply to one message and the owner's own words in a thread
  have files too.
- **A draft of the owner's reply is a file of its own**, in `drafts/` of
  the thread's folder, named by its message, written whole at each save
  with its revision and the mark of its form. It is no event. The server
  removes it after the event of the reply, and at its start it removes
  each draft whose mark a sent reply holds. A draft is never moved: the
  form of a message that has no draft shows the draft of the message that
  it replaces
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)).
- **A file that the program writes is written whole or not at all.** It
  writes a file beside its place and renames it, so no reader meets half
  a reply. A log is the one file that it appends to.
- **A run that has no unit yet has a folder of its own**,
  `<data>/runs/<number>/`, with its log and its messages, such as the
  seed's questions. When the unit gets its name, the server appends that
  event and then renames the folder to the unit's folder. At its start it
  renames each run's folder whose log names a unit, so a crash between
  the two loses nothing and leaves no file in two places. It never
  renames onto a folder that exists, and says so instead. A file that
  something still writes into the run's old folder after the rename lies
  in a folder without a log. The server moves such files into the unit's
  folder at the unit's next step and at its start.
- **A thread outside a stage lies with its repository**, in
  `threads/<number>-<name>/` of the repository's folder, and a thread
  without a name has its number alone. A thread of a folder that is no
  repository lies in `<data>/threads/<number>-<name>/`, and its first
  event keeps the path of the folder that the command ran in. The number
  is the thread's own, so two folders that each name a thread `notes` have
  two folders on disk.
- **A repository is known by its main checkout first, and by its remote
  second.** Its event keeps the path of its folder in the data folder,
  which is `repos/<host>/<owner>/<repo>/` from the remote `origin` at the
  first call, and `repos/local/<name>-<number>/` where it has no remote,
  with a number that is one more than the highest of the repositories
  that the events hold, so two checkouts of one name that have no remote
  have two folders. A
  remote that is added, renamed or moved later is one more event and
  leaves the folder where it is, so no unit and no thread loses its files.
- **Every version of a unit's files is kept as files.** Each call of a step
  for a unit, and each post of a message of a stage, first copies each
  document of the unit's folder that changed since its last kept copy
  into `versions/<number>-<stage>-<step>/`, as in the first katai, so
  that a later analysis and a reader can open a version by its path. The
  log, the summary, the drafts and the versions themselves are not
  copied. The number is one more than the highest folder that
  `versions/` holds, and a call that finds nothing changed makes no
  folder. The event of a post names the folder that holds what the
  message showed
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)). What is
  kept is each file as it stood at a step or at a post, and not what a
  session wrote and wrote over in between. A folder of versions whose
  event was never written, because the server ended in between, is left,
  and the next call copies what changed since.
- **What a command reads from git and GitHub is a snapshot of a run**, kept
  as a file of the run that the step's event names, and read again at the
  steps that judge a pull request. It is derived, and the page that shows
  it says when it was read. A read that failed is kept as failed with its
  reason, such as a fetch that the sandbox or the network refused, and no
  step takes it for an empty answer. The step that lands a pull request
  reads it again first, so a run that ended after the merge and before its
  next call goes on from a pull request that reads as merged.
- **What a user sets is a key of the settings file**
  ([0007](0007-one-server-per-user-is-started-by-the-first-command.md)),
  also what a stage asks for, such as the model of each subagent's role,
  which the seed asks for once. The server writes the file, so a command
  in a sandbox can set a key.

### What the events say

- **The state of an issue is an event, and no line of its plan.** An issue
  is `draft`, `approved`, `reviewed` or `merged`, a seed report `seeded` or
  `planned`, and a postmortem `waiting` or `recorded`, at the same moments
  as before. The program writes the event when the step that earns the
  state is called, and it writes `approved` and `reviewed` only where, for
  the unit's run of that stage, the latest message of the name that the
  step rests on holds the owner's approval
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)). No session
  edits a state. Where a state is wrong, the owner sets it in a terminal
  with `katai state set`, which is an event too. That command refuses to
  run where its environment names a session of an agent, which keeps a
  session from using it by mistake.
- **A run is found by its unit and its stage, or by its number.** A run
  has a number. A call that names a unit reaches the run of that unit's
  stage. Before a unit has its slug, as in the seed, every command that a
  step prints names the run, `--run <number>`, so a session that holds two
  such runs reaches each by its number, and so does a session that follows
  another after a clear. An `open` that names neither is what the owner
  types. For the seed it starts a new run. For a later stage it finds the
  unit that waits for that stage, and where several wait, it prints them
  with the command of each. Where the checkout has an unfinished seed run
  without a unit, the first step names it with the command that takes it
  up, `katai step seed open --run <number>`. That command binds the run's
  thread to the session that calls and prints the replies that wait in it
  ([0006](0006-katai-identifies-each-session-and-reaches-it.md)). A run
  keeps its number for good, also after its unit has a name. A run that
  is finished answers `open` with one line that says so and names the
  stage that the unit is in. A call that names the step that the run is
  already at, with the same facts, prints that step again and writes no
  event, so a command whose answer was lost can be run again.
- **A thread is bound to one session, and each change of that is an
  event**, with its time and with what made it: a post, the open of a
  stage, the owner's assignment or a clear of the session that held it.
  So the web and the thread's own log can say
  who held a thread when
  ([0006](0006-katai-identifies-each-session-and-reaches-it.md)).
- **The events are the trail.** What the web shows as the trail of a unit
  is its log, one line of text per event, and what a page follows is the
  number of the last event
  ([0009](0009-pages-are-rendered-on-the-server.md),
  [0011](0011-the-web-shows-what-waits-and-where-each-unit-stands.md)).
- **The record of the postmortem keeps its header for an analysis across
  units.** The program writes the lines `Unit:`, `Repository:`, `Issues:`,
  `Seeded:`, `Plans approved:`, `Reviewed:` and `Recorded:` from its state
  when the record is written, and the line `Messages:` with the file of
  each message of the unit, where the first katai's record named the
  conversations of a review channel.
- **A plan's header stays in the plan.** Its lines, such as `Branch:` and
  `Merge style:`, are what the plan stage decided, and the session writes
  them. One reader in the program checks them, where five scripts each read
  their own set of keys.

## Rejected alternatives

- One SQLite database as the truth, with a journal of events beside its
  tables, which was this record's first form. Rejected by the owner, with
  the words above. What it gave: a change of several facts as one
  transaction, a list across every repository as one query, and readers
  beside the writer without a lock of katai's own. The logs give the
  first by one line per event, the second from the state in memory, and
  the third by one server that alone reads and writes. What it cost: a
  state that no editor and no `grep` reads.
- The logs as the truth with a database beside them, which is rebuilt from
  the logs and answers the lists across threads. Rejected by the owner's
  pick: the state in memory answers those lists, and a second store would
  have to be kept in step.
- The same events as the rows of one table in a database. Rejected by the
  owner's pick: a person and an agent read lines of JSON with any tool.
- A server that starts from the summaries and reads a log only when its
  thread is opened or its summary is behind its log. It starts faster
  with many threads. Rejected by the owner, who picked "Only written": a
  summary that a build with a fault wrote would stay wrong until it is
  built again, and the read of every log is fast enough. It comes back
  with a start that he finds slow, and the summaries are there for it.
- One log for everything. Rejected: a unit's history would not lie in the
  unit's folder, and a damaged line would stop every thread.
- Files alone, with status lines and one JSON file per message, as the first
  katai and its first design of a server had it. Rejected: several sessions
  and the server would write the same files, and a status that a session
  edits by hand is a status that the program cannot trust. What the owner
  gives up: the state of an issue no longer shows when he opens its plan.
- Differences of a projection sent to the browser, as the earlier program
  had it. Rejected: the browser would hold the state a second time. A page
  asks the server for its changed part again.
- A read as an event, as the earlier program had it. Rejected: it is what
  made every page a case of the fold there.
- A function that applies events which still knows the events of an
  earlier form. Rejected: in the earlier program such cases stayed and
  nothing ran them. A release rewrites the logs. What stays in the program
  is the rewrite of each form into the next, which a test runs against a
  log of that form.
- A clear of a session as one event, with the threads that follow it
  worked out from the order of the numbers, which this record held for an
  hour. Rejected after an attack: the log and the summary of a unit would
  not say who held its thread after a clear.
- A number of each kind that is kept in a file of its own. Rejected: it
  would be a second truth beside the logs.
- The versions of a unit's files inside the events. Rejected: a reader is
  a subagent that opens files by their paths.

## Consequences

- The folder of a unit holds its whole history: its documents, each
  version of them, the owner's replies as text, and the log of what
  happened. A person, a session and the postmortem read it with any tool.
- The form of an event is read by more than the program. A session that
  reads a log by itself depends on that form, and a release can change
  it, and so can the form of a summary. The skills name the commands that
  view a thread as the way to read it, and the log and the summary as
  what is there beside them.
- The server reads every log at each start, and holds the state of every
  thread in memory. A scratch run read 1,000 logs of 150 events each,
  58 MB, in 0.29 seconds in Python. It was not run in Rust, and the issue
  that builds the server measures it.
- No list on the web is a query. Each is code over the state in memory.
- A log that someone changes by hand can make its thread unreadable, and
  the server says which line. A wrong state is still repaired with
  `katai state set`, which appends an event, and not with an editor.
- A lost log loses what happened in its thread, while the documents and
  the text of every answer stay in the folder. A backup of `<data>` holds
  everything.
- One server at a time may write a data folder, which its lock keeps
  ([0007](0007-one-server-per-user-is-started-by-the-first-command.md)).
  A second server on the same folder would give numbers twice.
- A command that views is no event, so the logs do not say that a session
  only looked.
- A log that is put back from an older copy holds lower numbers than the
  files beside it. The server then gives those numbers again and moves
  the files that no event names into `lost/`.
- The rewrites of the earlier forms stay in the program for as long as a
  user may come from such a form.
- The record of the first katai on status lines ends, and so does the sentence
  of each frame that tells a session to edit a status. The owner decided
  status lines one day before this record, against reading the stage from
  which files exist, and approved the exact header lines of the
  postmortem's record. This record moves the states out of the files and
  renames one of those lines. Asked, he picked the program as the home of
  the state (owner, 2026-12-08).
- Two seeds in one checkout each have a run of their own, where the first
  katai's second seed overwrote the first one's run file.
- A Codex session that was cleared before its unit had a slug has a new id
  that the program cannot tie to the old one. Its `open` starts a new run
  and names the unfinished one, and the session takes that up by the
  command that the step prints. Any session of that checkout gets the same
  command, and the thread goes to the one that runs it.
- A session can still write a state on purpose, with `katai state set` in
  an environment that it emptied.
- A run no longer belongs to a checkout's path alone. Two sessions that call
  steps of one unit write one run, and each event names the session that
  called. The program cannot tell a late command of an earlier visit of
  a step from a command of the visit that runs, so two such sessions can
  cross, as two sessions of one stage did in the first katai.
- A message that was posted and whose answer was lost on the way to the
  command is posted a second time when the session runs the command
  again, and the owner sees two.
- The program checks a step's facts by their types. It still trusts the
  session on how a step ended, because the step that the next call names is
  the session's report.
