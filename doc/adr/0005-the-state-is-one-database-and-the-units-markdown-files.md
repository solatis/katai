# 0005. The state is one database, the documents are Markdown files, and a journal records each change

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

## Decision

The truth has two homes, and who reads a thing decides its home.

| What                                                                                                                                                                                 | Who reads it                              | Home                                                                                 |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------- | ------------------------------------------------------------------------------------ |
| A text that a session or a reader wrote: the seed report, a plan, "How it works", a message for the owner, a reader's answer                                                         | a model or a person, as text, by its path | a Markdown file in the folder of the unit or of the thread                           |
| What the owner replied and remarked, as he would read it back                                                                                                                        | a model or a person, as text, by its path | a Markdown file in the folder of the unit or of the thread, which the program writes |
| What the program has to know to pick the next step or to draw a page: the state of an issue, which message is open, who posted it, what was picked, whether a reply arrived, a draft | the program alone                         | a row of the database                                                                |

The owner's reply is in both, in two forms. The rows hold what he picked
and decided, which the program acts on. The file holds the same as text,
which a session and the postmortem's reader read. The rows are the truth,
and the program writes the file from them.

Why the rows are no plain files, in three points:

1. One reply changes several facts at once: the reply, each answer in it,
   the place of each comment, and the row of what is pushed to a session.
   A database writes all of them or none. With one file per fact, a crash
   between two writes leaves a decision whose reply never reaches its
   session, or a pushed reply that the state does not hold. The state of
   an issue is not among them: the step that the session calls after the
   reply writes it, in a transaction of its own.
2. A page asks across everything, such as what waits in every repository.
   A database answers that with a query. With files, each page would read
   every folder, or the program would keep an index in memory and fold
   every change into it, which is the design that cost the earlier program.
3. Several commands and several pages read while the server writes. A
   database gives that without locks of katai's own.

What this costs: a row is not read or repaired with an editor or with
`grep`, and the schema changes by migrations.

Why the texts are no rows: a model opens a file by its path, a version of
a file is a copy that a person can compare, and the texts stay readable
where the database is lost.

- **What a session or a reader writes is a Markdown file.** The seed report,
  the plans, "How it works", the candidates, the record of the postmortem,
  the tasks and answers of the readers and the messages that a session
  posts for the owner lie in the unit's folder,
  `<data>/repos/<host>/<owner>/<repo>/units/<number>-<slug>/`, with the
  readers' files in `checks/`. A unit keeps every file, and no stage deletes
  one. `<data>` is `~/.local/share/katai`.
- **What happens is a row in one SQLite database**, `<data>/katai.db`: where
  a unit and each of its issues stand, the runs of the stages with the facts
  that a session reported, the sessions, the threads with the messages
  that sessions posted and the owner's replies and comments, the drafts of
  his replies, and the replies on their way to a session. Only the server
  writes the database.

A sketch of the tables, which the issue that builds each part makes exact:

```
repos       id, host?, owner?, name, main_checkout, folder
units       id, repo, number, slug, folder, state
issues      id, unit, slug, state, item, branch, base, pull_request
states      unit, issue?, state, at, run
runs        id, repo, unit?, stage, checkout, session, snapshot, facts, last_step, ended_at?
frames      run, session, printed_at
sessions    agent, agent_session_id, follows?, followed_at?, reach, folder, transcript?, state, last_seen, compacted_at?
threads     id, repo?, folder?, unit?, run?, name?, title, session
bindings    thread, session, from, by
messages    id, thread, run?, name, revises?, title, layout, document, embeds, shown, replaced, posted_by, posted_at
replies     id, thread, message?, form, decision?, words, sent_at
answers     reply, item, picked, skipped, note
comments    id, reply, words
anchors     id, comment, anchor
places      anchor, message, place
drafts      thread, message?, revision, body
deliveries  id, thread, reply?, notice?, attempt, state, given_at?, handed_at?, handed_to?,
            refused_at?, refused_by?, command_after?
settings    key, value
journal     seq, at, repo?, unit?, run?, session?, kind, line, data
```

`states` keeps each state that a unit or an issue reached with its time.
`frames` says which session got the frame of a run and when. `follows`
names the session that a session replaced at a clear, with the time of
that change, and several sessions can follow one
([0006](0006-katai-identifies-each-session-and-reaches-it.md)). `reach` is
the adapter's data on how a session is reached, and the row of a session
keeps what its last command sent. `embeds` holds what the command read for
each embed of a document, and `shown` the commits and the kept version
that a message of a stage showed. `form` is the mark of the form that
sent a reply. `places` holds the place of each anchor on each message of
a chain of revisions
([0008](0008-a-document-is-markdown-with-marked-parts.md)).

- **The state of an issue is a column, and no line of its plan.** An issue
  is `draft`, `approved`, `reviewed` or `merged`, a seed report `seeded` or
  `planned`, and a postmortem `waiting` or `recorded`, at the same moments
  as before. The program writes each state when the step that earns it is
  called, and it writes `approved` and `reviewed` only where, for the
  unit's run of that stage, the latest
  message of the name that the step rests on holds the owner's approval
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)). No session
  edits a state. Where a state is wrong, the owner sets it in a terminal
  with `katai state set`, which the journal records. That command refuses
  to run where its environment names a session of an agent, which keeps a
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
  up, `katai step seed open --run <number>`. That command binds the run's thread to the session that
  calls and prints the replies that wait in it
  ([0006](0006-katai-identifies-each-session-and-reaches-it.md)). A run
  keeps its number for good, also after its unit has a name. A run that
  is finished answers `open` with one line that says so and names the
  stage that the unit is in. A call that names the step that the run is
  already at, with the same facts, prints that step again and changes
  nothing, so a command whose answer was lost can be run again.
- **The record of the postmortem keeps its header for an analysis across
  units.** The program writes the lines `Unit:`, `Repository:`, `Issues:`,
  `Seeded:`, `Plans approved:`, `Reviewed:` and `Recorded:` from its state
  when the record is written, and the line `Messages:` with the file of
  each message of the unit, where the first katai's record named the conversations
  of a review channel.
- **What a user sets through a stage is a row of `settings`**, such as the
  model of each subagent's role, which the seed asks for once. A command in
  a sandbox can then set it, because the server writes it.
- **A plan's header stays in the plan.** Its lines, such as `Branch:` and
  `Merge style:`, are what the plan stage decided, and the session writes
  them. One reader in the program checks them, where five scripts each read
  their own set of keys.
- **Every version of a unit's files is kept as files.** Each call of a step
  for a unit first copies each file of the unit's folder that changed since
  its last kept copy into `versions/<number>-<stage>-<step>/`, as in the
  first katai, so that a later analysis and a reader can open a version by
  its path. What is kept is each file as it stood at a step, and not what
  a session wrote and wrote over between two steps. A folder of versions
  whose step was never written, because the server ended in between, is
  left, and the next call copies what changed since.
- **A file that the program writes is written whole or not at all.** It
  writes a file beside its place and renames it, so no reader meets half
  a reply.
- **The owner's reply to a message is also written as a Markdown file**
  into `messages/` of the unit's folder, beside the document as he saw it.
  The database holds the typed reply that the program acts on. The file
  holds the same reply as text, for the postmortem's reader and for a
  search across units. The file is derived: the server writes it after the
  reply is committed, and at its start it writes the file of each reply
  that has none. Each reply is a file of its own, named by its number and
  the message that it answers, as `r0031-to-m0012.md` beside
  `m0012-plan-review.md`, so a second reply to one message and the owner's
  own words in a thread have files too. The bytes of a figure are a file
  beside its message, written before the message's row. The messages of a
  run that had no unit yet, such as the seed's questions, lie in a folder
  of the run. When the unit gets its folder, the program copies each file
  of the run's folder there, then writes the unit's folder into the
  thread's row, then removes the run's folder. At its start the server
  does the same again for each run's folder whose run has a unit, so a
  crash at any point of the move loses no file and leaves none in two
  places. The server finds the folder of a thread from the state at the
  moment it writes a file, so a reply that is committed around that move
  lands in the unit's folder.
- **A thread outside a stage lies with its repository.** Its messages and
  replies are files in `threads/<number>-<name>/` of the repository's
  folder, and a thread without a name has its number alone. A thread of a
  folder that is no repository lies in `<data>/threads/<number>-<name>/`,
  and its row keeps the path of the folder that the command ran in. The
  number is the thread's own, so two folders that each name a thread
  `notes` have two folders on disk.
- **A repository is known by its main checkout first, and by its remote
  second.** Its row keeps the path of its folder in the data folder, which
  is `repos/<host>/<owner>/<repo>/` from the remote `origin` at the first
  call, and `repos/local/<name>-<number>/` where it has no remote, with
  the number of its row, so two checkouts of one name that have no remote
  have two folders. A remote that is
  added, renamed or moved later updates the row and leaves the folder
  where it is, so no unit and no thread loses its files.
- **A thread is bound to one session, and the binding is a row.** The
  thread's row names the session that its replies go to, and each change
  of it is kept with its time and with what made it, a post, the open of a
  stage, the owner's assignment or a clear, so that the web can say who held a thread when
  ([0006](0006-katai-identifies-each-session-and-reaches-it.md)).
- **A journal records each change of what the owner can see.** In the same
  transaction as a change of state, the server appends one row to
  `journal`: a step that was printed, a message that was posted, a reply,
  a reply handed, a session that started or ended. A row has a kind from a
  closed list, the line of text that the trail shows for it, and a payload
  with a type in Rust. The save of a draft writes no row. The journal is
  the trail that the web shows and the feed that a page follows
  ([0009](0009-pages-are-rendered-on-the-server.md),
  [0011](0011-the-web-shows-what-waits-and-where-each-unit-stands.md)).
- **The journal is not the truth.** The tables are. No state is rebuilt from
  the journal. A row keeps the line that was written with it, so the trail
  of an old unit shows a row of a kind that was retired since, and no code
  reads that row's payload.
- **What a command reads from git and GitHub is a snapshot of a run**, kept
  with the run and read again at the steps that judge a pull request. It is
  derived, and the page that shows it says when it was read. A read that
  failed is kept as failed with its reason, such as a fetch that the
  sandbox or the network refused, and no step takes it for an empty
  answer. The step that lands a pull request reads it again first, so a
  run that ended after the merge and before its next call goes on from a
  pull request that reads as merged.
- The schema changes by numbered migrations that run forward when the
  server starts. A server that finds a schema newer than its own does not
  start, and says so. A step back to an older katai needs the backup of the
  data folder from before the update. A release that renames or removes a
  step holds a migration for the runs that stand at it.

## Rejected alternatives

- Files alone, with status lines and one JSON file per message, as the first
  katai and its first design of a server had it. Rejected: several sessions
  and the server would write the same files, a reply with its answers and
  its push to a session is one transaction, and a status that a
  session edits by hand is a status that the program cannot trust. What the
  owner gives up: the state of an issue no longer shows when he opens its
  plan, and a wrong state is repaired with a command of katai and not with
  an editor.
- An append-only file of JSON lines with projections folded in memory, as
  the owner's other direction and the outside tool have it. Rejected: the
  whole log is read at each start and grows by a line per change, and each
  page needs a hand-written fold where a query would do.
- Events as the truth, with the tables as projections that are rebuilt from
  them. Rejected: it is what cost the earlier program most. Every read
  becomes an event and a fold, a retired event needs its case for as long as
  logs exist, and katai has no use for a rebuild. The journal keeps what the
  owner asked of events: a record of what happened, and something a page can
  follow.
- Differences of a projection sent to the browser. Rejected with it: the
  browser would hold the state a second time. A page asks the server for its
  changed part again.
- The versions of a unit's files as rows in the database. Rejected: a reader
  is a subagent that opens files by their paths.
- The state in the unit's files with the database as an index that can be
  rebuilt. Rejected: the sessions, the bindings of threads and what is on its
  way to a session have no file to rebuild from, so the database would be the truth for those anyway, and
  two kinds of truth for state are harder to reason about than one.

## Consequences

- A lost or damaged database loses where the units stand, while their
  documents and the text of every answer stay in the folders. A backup of
  `<data>` holds both.
- SQLite in its write-ahead mode needs a local disk. The data folder cannot
  lie on a network filesystem.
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
  command, and the thread goes to the one that posts.
- A session can still write a state on purpose, with `katai state set` in
  an environment that it emptied.
- An analysis across units reads the database for the states and dates, and
  the folders for the texts.
- A run no longer belongs to a checkout's path alone. Two sessions that call
  steps of one unit write one run, and the journal says which session called
  each step. The program cannot tell a late command of an earlier visit of
  a step from a command of the visit that runs, so two such sessions can
  cross, as two sessions of one stage did in the first katai.
- A message that was posted and whose answer was lost on the way to the
  command is posted a second time when the session runs the command
  again, and the owner sees two.
- The program checks a step's facts by their types. It still trusts the
  session on how a step ended, because the step that the next call names is
  the session's report.
