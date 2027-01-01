# 0024. A unit's folder holds its artifacts and every version of them

Date: 2026-12-08

## Context

The first katai gave each unit a numbered folder with its brief, its plans
and the files of its checks. It had five copies of the reads of git and
GitHub. A review and its answer were in no file at all.

The owner proposed that the unit's number comes from its folder: "you can
just create a directory and derive the next number from that" (owner,
2026-12-09). They picked the folders by repository and the number: "let's go
for the number" (owner, 2026-12-09). The log of a unit, `events.jsonl`,
lies in the same folder
([0005](0005-the-state-is-one-event-log-per-unit.md)).

## Decision

### The number and the folder

- **A unit's number comes from what is on the disk.** Only the server makes
  the folder of a unit, and an agent writes to no folder in it but
  `artifacts/`. The server begins at the number after the highest unit
  that the read model knows, and takes the first number that has no folder
  below `work_units/`, by making that folder. Making a folder that exists
  fails, so no two units share one.
- **A message and a reply each have an id**, a UUID version 7 in its usual
  text form, as an event has. The server makes it when it takes the post or
  the reply, so it keeps no count and finds none at a start (owner,
  2026-12-11).
- **A unit's folder is its number, for life.** It lies below the folder of
  its repository
  ([0023](0023-a-repository-is-known-by-the-folder-of-its-main-worktree.md)),
  as `<data>/repos/feed-518cce/work_units/0041/`, and it is made with the
  unit and never moved or renamed. There is no other folder for a unit or
  for a run. The owner picked the folders by repository and the number
  (owner, 2026-12-09).
- **No path holds a name.** A unit has a title
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)), which the
  owner can change, and the title stands in the unit's log and in no
  folder's name. So a rename moves nothing, and a path that katai printed
  works for good. The tools that the owner compared keep it the same way:
  each names what it stores by an id, and keeps the name as data inside.
- **Every unit's folder has the same layout**: `events.jsonl`, `messages/`
  with the documents and the replies, `drafts/`, `artifacts/` and
  `versions/`. Only a stage writes artifacts, so a unit in which no stage
  ran has no folder `artifacts/` and no folder `versions/`.

### The artifacts

- **What a stage or a reader writes for a unit is an artifact.** An
  artifact is a file of any kind, and most are Markdown. The brief, the
  plans, the review of each pull request, the candidate lessons, the lessons
  and the tasks and answers of the readers are artifacts. They lie in the
  folder `artifacts/` of the unit, with the readers' files in
  `artifacts/checks/` (owner, 2026-12-22). A message that a session posted
  is no artifact, and it lies in `messages/`. A lock file that katai leaves
  beside an answer
  ([0025](0025-a-file-is-written-whole-and-changed-under-a-lock.md)) is no
  artifact either, so it gets no version. A unit keeps every artifact,
  and no stage deletes one.
- **An artifact has one path for the life of the unit.** Every stage reads
  and changes it there, and an agent gives no version a name. Only katai
  writes to `versions/`.
- **The folder `artifacts/` is open to every stage** (owner, 2026-12-18). A
  stage has to write its required output, which the stages document gives
  as its "Output" ([stages.md](../stages.md)), and may write any other file
  there. Every later stage may read and change every artifact, also one that
  an earlier stage wrote. A posted message, a kept version and the log are
  not changed. The program tracks every artifact in the folder and has no
  list of names.
- **The event of a step says how every artifact stood, and not who changed
  one.** The owner or a second session can edit an artifact between two
  calls, and the program cannot tell who did (owner, 2026-12-22).

### The versions

- **Each version of an artifact that stood at a step or at a post is kept
  as a file.** Before each step that writes an event, and before each post
  of a message of a stage, the server looks at every artifact of the unit.
  A post outside a stage keeps none, because only a stage writes artifacts.
  The server keeps a copy of each one that changed since the last event that
  named the artifacts, so neither a session nor a list in the program has to
  name the file (owner, 2026-12-22).
- **The copies of one artifact lie in one folder**, as
  `versions/<path of the artifact>/<id>.<extension>` (owner, 2026-12-22).
  The id is a UUID version 7 of a type of its own, so a listing of the
  folder shows how the artifact changed over time. Each copy gets a new id,
  so a copy that a crash left never blocks a retry.
- **The server collects the versions first and then appends the event with
  them.** The append writes the new copies as it writes every file that an
  event brings (owner, 2026-12-22).
- **The event names a copy of every artifact in its list of files**, each
  with its digest, and the path of a copy says which artifact it is of. So
  what a message showed is read from its event, an artifact that was not
  there is not in the list, and nothing is found by searching back through
  the log ([0008](0008-a-document-is-markdown-with-marked-parts.md)).
- **The server reads an artifact once**, and takes its digest and its copy
  from the same bytes. An artifact that is deleted while the server looks is
  not in the list, because editors make files that live for a moment (owner,
  2026-12-22).
- **A symbolic link in `artifacts/` is no artifact.** It has no version and
  gives no error, because an error for it is more code than the case is
  worth (owner, 2026-12-22).
- **An artifact that cannot be read, or whose name a log cannot hold**, such
  as one with a colon, **fails the call with its path.** If it were passed
  over, it would have no history, and nothing would say so.
- **A text that was written over between two calls is not kept.** The text
  that a check reads is the exception, because the command that prepares the
  check saves it (owner, 2026-12-22). Where the check reads a change, the
  event of that command names the commit that the readers read, so a later
  check can tell which commits not every reader has seen
  ([0018](0018-the-stages-run-the-checks-that-a-measurement-kept.md)). A
  saved text of a plan has no commit, and the follow-up read of a plan
  compares the plan with the earliest text that was saved for an initial
  reader of the pass.
- **A copy that no event names, because the server ended in between, is left
  and counts for nothing.** The next call compares with what the last event
  named.

### The files that events name, and the owner's replies

- **A file that an event names is on the disk before the event.** The
  document of a message, the text of each of its embeds and the bytes of a
  figure are files beside each other, and the event of the post names them,
  each with its size and a digest of its bytes. The server has the system
  write each file and its folder to the disk before it appends the event.
- **An event names the files that it brings**, which the server writes for
  it. The event of a step also names the kept copy of each artifact that did
  not change, which an earlier event brought (owner, 2026-12-22).
- **A file that an event brings is written only where nothing lies**, so no
  event replaces the file of another, or the log.
- **At its start the server looks whether each file that a log names is
  there**, and compares neither its size nor its digest. A file that is gone
  is named with its event, and the event stands (owner, 2026-12-11). The
  server looks at a start alone, and not when it reads a log after an
  append (owner, 2026-12-26). The event of a step names the kept copy of
  every artifact, so a look after an append would look for every artifact
  of the unit at each step, and only a start reports what the look finds.
- **Before it draws a message or checks an approval against it, the server
  holds the file against its digest.** A file that differs, as after a part
  of a folder was put back from an older copy, is named as damaged with its
  event, and only what needs that file stops.
- **A file whose event was never written is named by nothing.** Such a file
  keeps its name. Each post has a new id, so no later post gets a file of
  the same name.
- **The owner's reply to a message is also written as a Markdown file** into
  `messages/` of the unit's folder, beside the document as they saw it. The
  event holds the typed reply that the program acts on. The file holds the
  same reply as text, for the retrospective's reader and for a search across
  units. The file is derived, so the event does not name it under `files`:
  the server writes it after the event, from the event and the message, with
  the same code that makes the text that is pushed to a session. At its
  start it writes the file of each reply again where the file is missing or
  differs. Each reply is a file of its own, named by its id, as `r-<id>.md`
  beside the message's `m-<id>-<name>.md`, where the name is the one of the
  posted document, as `plan-review`. So a second reply to one message and
  the owner's own words in a unit have files too. The reply's event names
  the message that it answers.
- **A draft of the owner's reply is a file of its own**, in `drafts/` of the
  unit's folder, named by what it answers: a message, or the unit itself for
  words that the owner writes unasked. It is written whole at each save with its
  revision and the idempotency key of its form. It is no event. The server
  removes it after the event of the reply, and at its start it removes each
  draft whose idempotency key a sent reply holds.
- **A draft is never moved**: the form of a message that has no draft shows
  the draft of the nearest message before it in its chain of revisions that
  has one, with each pick and each comment carried through every revision in
  between ([0008](0008-a-document-is-markdown-with-marked-parts.md)). The
  form carries the idempotency key of that draft, so the send removes that
  draft as well as its own.

### What a run reads from git and the code host

- **What a command reads from git and the code host is the repository state of
  a run, and it stands in the event of the step that it was read for** (owner,
  2026-12-24). It has no file and no id of its own. It is kept from the first
  call of a run. It is read again at the steps that judge a pull request, and at
  `handover` in a stage that reads pull requests, because its text names the next
  stage. The events of these steps hold the new read. It is derived, and the
  page that shows it says when it was read.
- **The repository state also holds what the session handed in about a pull
  request**, which is its whole state where katai could not read it, and its
  checks alone where the host shows none
  ([0031](0031-katai-reads-what-it-decides-on-and-the-agent-reads-the-rest.md)).
  Of each such pull request it says that the session gave this and why katai's
  own read was not enough.
- **The event holds only the values that the steps use**, and not the whole
  answers of git and the code host, because every start reads every event. The
  state has two properties so far, the pull request of each work item and the
  default branch. A stage that needs another one adds it together with its
  reader.
- **A read that failed is kept as failed with its reason**, such as a fetch
  that the sandbox or the network refused, and no step takes it for an empty
  answer.
- **The step that merges a pull request reads it again first**, so a run that
  ended after the merge and before its next call goes on from a pull request
  that reads as merged.

## Rejected alternatives

- **A folder that carries the unit's name and is renamed when the name comes
  or changes**, as `work_units/0041-feed-paging/`. An earlier form of record
  0005 renamed the folder of a seed's run to the folder of its unit.
  Rejected by the owner after they weighed it: a name comes in the middle of a
  seed, when a session and its subagents hold the folder's path, and a
  rename by the owner can meet a session at work. The server knows that a
  session works only in Claude Code, so it could not refuse such a rename
  for both agents.
- **Links by name beside the folders**, as `by-name/0041-feed-paging`, which
  the owner picked first and record 0005 held for some hours. Rejected by
  the owner: they rest on what a filesystem offers, which differs on Windows,
  and `katai work-unit list` already says the same.
- **A file per name that points to the folder.** Rejected: it repeats what
  `katai work-unit list` says.
- **A random short id for a unit**, as `7c3f9a`. It is found by a search and
  needs no counting. Rejected by the owner, who picked the number: the
  folders then sort by age.
- **A unit that is named by its first command**, so that the folder has its
  name from the start. Rejected by the owner: "someone could say 'ticket
  1234' which isn't known to the agent then, and it would have a much better
  name if it's one or two steps further in the process" (owner,
  2026-12-09).
- **One folder for all units of all repositories.** Rejected by the owner:
  "We would organize things per project / repo anyway".
- **Numbers that an event of the root log reserves ahead**, in blocks, so
  that none is ever given twice, which record 0005 held after Codex's attack
  on a number that was one more than the highest in the logs: a line that
  cannot be read hid the numbers behind it. Rejected by the owner for the
  folders and the file names, which stay readable where a log is damaged
  (2026-12-09). What reserved blocks closed and this does not: a number that
  comes back after a folder was moved away.
- **The versions of a unit's files inside the events.** Rejected: a reader
  is a subagent that opens files by their paths.
- **A number for each message and each reply, counted from the names of
  their files**, which record 0005 held. Rejected by the owner (2026-12-11):
  "it means we need to keep track of some counter separately, and I don't
  like to have to manage state when I don't really need to". What the owner
  gives up: a short number to read.
- **A reply's file named by its id and the id of its message.** Rejected by
  the session: the name would repeat what the reply's event says, in 83
  characters.
- **A folder of versions per step**,
  `versions/<number>-<stage>-<step>/`, which record 0005 held. Rejected by
  the owner (2026-12-22), because it spreads the history of one artifact
  over many folders.
- **The artifacts directly in the unit's folder**, which record 0005 held.
  Rejected by the owner (2026-12-22), because katai would keep a list of its
  own files to pass over, which the owner called fragile.
- **A fixed list of artifacts in the program.** Rejected by the owner
  (2026-12-22), who picked "katai finds what changed". A file outside the
  list has no history.
- **A command by which a session posts each file.** Rejected by the owner
  with the same pick, although "only officially posted files" was the
  owner's first direction. A file that a session forgets to post has no
  history. What the owner gives up is a clear mark of what is official.
- **Git below the unit's folder.** Rejected by the owner with the same pick.
  Plain files give the same diffs, and katai would have to guard against the
  owner's git settings and stale locks.
- **An overlay filesystem.** Rejected by the owner with the same pick,
  because it is tied to one operating system.
- **A collection of the versions inside the write of the log**, which would
  keep two calls at one moment from copying one artifact twice. Rejected by
  the owner (2026-12-22): "writing an event should only write an event, not
  do anything else".
- **An error for a link in `artifacts/`, a rule for names that start with a
  dot, and a report that names a missing copy once.** Rejected by the owner
  (2026-12-22), because each is more code than its case is worth.
- **A list of the artifacts as a field of the step's event.** Rejected by
  the owner (2026-12-22), because an event has one list of files.
- **A look for each named file at every read of a log**, also at the read
  after an append, which this record held. Rejected by the owner
  (2026-12-26): each step would look for every artifact of the unit, and
  only a start reports a file that is gone.
- **The repository state of a run as a file that the step's event names**,
  which this record held. Rejected by the owner (2026-12-24): each read would
  need a file with an id of its own, so that a later read does not replace
  an earlier one, and that is "painful to keep track of" and "not simple".
- **A watch of the folder `artifacts/`**, which would also keep a text that
  is written over between two calls. Rejected because it would keep
  half-written texts, and because it needs a process that never misses an
  event.
- **The word "assets" or "documents" for the files that the stages write.**
  Rejected for "artifacts" (2026-12-22), because assets usually means files
  that a program ships with, and documents suggests text only.

## Consequences

- The folder of a unit holds its whole history: its artifacts, each version
  of them, the owner's replies as text, and the log of what happened. A
  person, a session and the retrospective read it with any tool.
- What the number from the folder costs: a number can be given again after
  the folder that held the highest one was deleted by hand.
- A unit's folder that is deleted by hand can give its number to a new
  unit, and a number alone then no longer says which unit is meant. The id
  of an event or of a message is never given twice.
- The id of a message has 36 characters. The server writes the files of the
  messages, and a session reaches a message through a command that katai
  printed with the id, so nobody types one.
- A unit's folder that is moved by hand to another number cannot be read,
  because its lines name the unit.
- The list of every artifact grows with the unit and stands in the event of
  every step, and a start reads all of these events. If the owner finds a
  start slow, an event can leave the list out where nothing changed.
- A copy that someone deletes by hand is reported at the next start and at
  each start after it, once per event that names it, and no step makes it
  again.
- Two calls of one unit at one moment may copy one artifact twice. Where
  someone edits the artifact between the two and the later call is recorded
  first, the last event names the older text. The next step names the newer
  text again, and no text is lost.
- A clock that steps back puts two copies of an artifact in the wrong order
  in a listing.
- The id in the name of a copy takes 36 bytes, so an artifact whose
  extension has more than about 200 bytes cannot be copied, and the append
  fails with the path of the copy.
- A unit that the owner or the program archived keeps its log, its artifacts
  and what is on its way to a session
  ([0011](0011-the-web-shows-what-waits-and-where-each-unit-stands.md)).
  Nothing removes a unit's folder.
- The folders of units are numbers. Someone who lists a repository's folder
  sees numbers, and `katai work-unit list` says which number is which unit.
  Nothing in the storage rests on a link or on another feature of one
  filesystem.
- A message that was posted outside a stage and whose answer was lost on the
  way to the command is posted a second time when the session runs the
  command again, and the owner sees two. A post of a stage that is run again
  stays one message
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)).
- The repository state makes the event of a step longer, and a start reads
  all of these events. If one read turns out to be large, that read can move
  into a file that the event names.
