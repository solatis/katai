# 0007. One server per owner is started by the owner, and listens where the settings say

Date: 2026-12-08

## Context

The owner reads and answers from another device: "Remote support is
actually important" (owner, 2026-12-08). They picked "One shared server" over
a server per review (owner, 2026-12-08). They picture that "when a workflow
starts, a background server starts".

The first draft of this record ran the server as a service of the operating
system, behind a proxy on a fixed loopback port. The owner rejected both as
things to enforce: "For now, just the first command, we will make service
installation something for the future. Right now keep things simple", and
"isn't the proxy my personal setup, and shouldn't we rather have more
flexible setups? [...] what we should do is idiomatic system integration.
the loopback port could work, but we really shouldn't force the user into
that direction. simple things should be simple, complex things should be
possible" (owner, 2026-12-08).

An audit of the whole design then counted what a server costs that a
command starts, and the owner picked "The user starts it, with
`katai serve`" over the first command (owner, 2026-12-09). The same day they
had picked a restart by hand over a server that updates itself.

What the research found, and what this record has to live with:

- A process that a sandboxed command of Codex starts stays in that sandbox
  (read in Codex's source). A server that was started there could write
  only where the sandbox lets it, and it could not reach the socket of
  Codex's own background server, through which a reply reaches a Codex
  session.
- A process that a command of Claude Code started outlived that command in
  a run. A reading of Claude Code's documentation in the first design says
  that such processes are stopped when the agent exits, and no run checked
  that.
- The outside tool that katai leaves starts its server from any call,
  keeps one per user by a lock, and tells a running server from a stale
  record by asking it.

When `katai status` became the first command that greets the server, the
owner asked for versioned routes: "routes should be versioned [...]
/api/v1/agent/hello [...] so that we separate the regular web frontend
from api-style communication" (owner, 2026-12-15).

When the settings file was built, the owner decided how it is read and
changed (2026-12-11). On a key that the program does not know: "i would
argue we should raise an error unknown keys; this prevents accidental
misstakes". On what the file holds: "default values that were never set,
will not be written ... if the user never explicitly changed defaults,
this makes migration to newer versions (with changed defaults) easier". On
the names of a list: "This implies we require uniqueness in lists; I think
this is ok ... this should be captured as a current decision, and to be
revised if we ever run into requirements that conflict this". On the write
by a rename: "This avoids the extremely hypothetical scenario that another
process reads the config file half-written". On who may read the file: "a
settings file should only be read and write allowed by its owner where
possible / reasonable / canonical".

When the models of the subagents came into the file, the owner asked for a
role that no stage starts yet: "we're planning to add a developer subagent
in the future, better add this role already" (owner, 2026-12-24).

## Decision

One server per owner serves every repository, unit and session of that owner
(owner, 2026-12-08). It is the command `katai serve`.

- **The owner starts it** (owner, 2026-12-09). `katai serve` runs in the
  foreground, in a terminal or under whatever they run their programs
  with. Whoever started it stops it and starts it again, as with any
  program. No command of katai starts, stops or restarts a server.
- **A command that finds no server of its data folder says why.** It
  prints one line and exits 2. Where nothing answers and no process holds
  the data folder's lock, the line names the address that it asked and
  the command `katai serve`. Where the lock is held and nothing of this
  data folder answers, where a server of another data folder answers, or
  where the server does not serve the command's API version, the line
  says that. It is the same for every session, in a sandbox or outside one.
  What an adapter runs stays silent
  ([0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md)).
- **One server per data folder.** A lock in the data folder keeps a second
  `katai serve` from the folder: it says that a server runs there, and
  exits. The lock is one file that is never replaced or removed. The
  server writes a record of itself into the data folder: its process, its
  address and its katai version. The record is a hint that a command checks
  by asking the server, and no lock.
- **Where it listens is a setting.** Without settings the server listens on
  the loopback address, on port 5282, which is the simple case: the pages
  open on the same machine. An owner who wants more names the address to
  bind, and the address that links are printed with:

  ```yaml
  # ~/.config/katai/config.yaml on Linux
  server:
    bind: "127.0.0.1:5282"
    public_url: "https://katai.example.net"
    hosts:
      - katai.lan
  models:
    claude-code:
      explore:
        model: haiku
      judge:
        model: opus
        effort: high
  ```

  On macOS the file is `~/Library/Preferences/katai/config.yaml` (owner,
  2026-12-10), and on Windows `%APPDATA%\katai\config.yaml`.

  The file is YAML, which the owner picked over TOML: "I'm generally
  more familiar with YAML and all my
  applications use that" (owner, 2026-12-08).

  The server allows only its own hosts, a host and a port each:
  the loopback names (`localhost`, `127.0.0.1` and `[::1]`), the address
  of `bind` and each name of `hosts` on
  the port that it bound, and the host and port of `public_url` (owner,
  2026-12-15) ([0015](0015-whoever-reaches-the-server-is-trusted.md)).
  katai prescribes no proxy and no tunnel. A proxy in front of the loopback
  port, a bind to an address of a private network, and a tunnel are each
  the owner's own setup, and the overview names what each needs.

- **The settings are a file, and the web changes it too.** The owner
  asked for both: the settings lie in a file at one place, and "these
  things should be configurable through UI as well" (owner, 2026-12-08).
  A page of the web shows `bind`, `public_url` and `hosts` and changes
  them. A change is a compare-and-set: the page sends the keys that the
  owner changed and, for each of them, the expected value, the one that it
  showed. The server reads the file again under the file's lock
  ([0025](0025-a-file-is-written-whole-and-changed-under-a-lock.md)),
  changes those keys and keeps the rest with its comments, and writes the
  file atomically. A test pins that the comments stay
  ([0002](0002-the-program-is-written-in-rust.md)).
  Where the value of a key in the file differs from the expected value,
  as after an edit by the owner in a terminal, the change is a conflict:
  the server writes nothing and the page shows both values.
  - A change of `public_url` or of `hosts` through the page holds at
    once, because the page gives the server the new addresses when it
    writes the file. An edit of a key of the server in a terminal holds
    from the next start of the server, which reads these keys only at its
    start (owner, 2026-12-15).
  - What the stages read, such as the models, is read again at each lookup
    of a setting, so an edit in a terminal holds at once (owner,
    2026-12-24).
  - A change of `bind` holds from the next start of the server, and the
    page says so, because a new address can cut off the device that
    changed it.
  - The page refuses a change that takes away the name under which its
    own request came.
  - A file that is no YAML, or that holds a known key with a value of the
    wrong kind, is refused whole. The read fails with one line that names
    the file and the line of the parse error and, for a key, names the key and
    what was expected. The command that read the
    settings, such as the start of the server, then stops (owner,
    2026-12-11).
  - A key that the program does not know is a parse error too, at the top of
    the file and inside every section, so that a misspelled key does not
    pass without effect (owner, 2026-12-11).
  - `models` holds, per coding agent and role of a subagent, a model and an
    optional effort. A role without an effort runs at the session's effort
    (owner, 2026-12-24). The effort is there because a study of 2026-12-22
    found that it matters as much as the model.
  - The roles are `explore`, which finds and reads files, `trace`, which
    follows code across files, `judge`, which judges a plan or a change, and
    `developer`, which writes code. No stage starts a developer yet, and the
    key exists for the subagent that is planned (owner, 2026-12-24).
  - A model is the word that the agent takes when it starts a subagent, or
    `session` for the session's own model. katai checks it against no list,
    because it knows no agent's models. An effort is a level of the scale of
    record [0005](0005-the-state-is-one-event-log-per-unit.md).
  - A role with an effort and no model is a parse error, because the effort
    would run at a model that the owner did not name.
  - A change of a role is a compare-and-set of its model and its effort
    together, because the two are one choice.
  - The file holds only the keys that the owner set. A default is never
    written, so that a later default reaches every owner who did not set
    the key, and a change can take a key out again (owner, 2026-12-11).
  - A list in the settings holds each entry once, and a name twice in
    `hosts` is a parse error. This is revisited when a list needs an entry
    twice (owner, 2026-12-11).
  - The host of `public_url` is an address of katai on the port of
    `public_url` (owner, 2026-12-15). Listing it in `hosts` as well is no
    mistake (owner, 2026-12-11), and katai then also allows that host on
    the port that it bound.
  - Where the settings file is a symbolic link, as into a folder of
    dotfiles, the read and the write use the file that the link points
    to, and the link stays (owner, 2026-12-11).
  - The page changes `hosts` by single edits that name the host: add a
    name, take a name out, change a name into another. The write edits
    the list of the file entry by entry and never puts a new list in its
    place, so a comment beside a name that stays or is changed is kept
    (owner, 2026-12-11).
  - Only the account that owns the settings file can read and write it after
    katai wrote it, where the system has a usual way for that (owner,
    2026-12-11).
- **How a command finds the server.** It reads the address from the
  settings and greets the server at `/api/v1/agent/hello`, the greeting of
  its API version. Where an address binds every address of the machine,
  the command asks the loopback one. Where no server of its data folder
  answers there and the data folder's lock is held, a server runs at
  another address, as after a change of `bind` that holds from the next
  start. The command then asks the address that the server's record,
  `server.json`, names. The response names the data
  folder and the version of the server, so a command knows that the
  listener is this owner's katai, and no other program on that port.
- **What the server holds in memory.** The read model, which it builds from
  the logs of the data folder at its start, the open streams of pages and the
  waiting requests of sessions. Whatever has to outlive the server is a
  file of the data folder: an event in a log, or one of the files that
  the record of a unit's folder names
  ([0024](0024-a-units-folder-holds-its-artifacts-and-every-version-of-them.md)).
- **It runs until the owner stops it, or until a task of the event store
  panics.** The event store is the logs with the tasks that write and read
  them, and the tasks that start the units, list them and give each call of a
  stage its turn. Such a panic stops the server as Ctrl-C does, and the server names
  the panic. A panic in a request ends that request alone
  ([0017](0017-the-servers-concurrency-is-tasks-with-mailboxes.md)). It
  does not end by itself while nothing is open, because the page that
  shows where each unit stands has to answer.
- **A crash, or a restart of the machine.** Nothing starts the server until
  the owner does. An open page shows that it
  lost the server, and connects again when one is there. The owner loses
  what they typed since the last save of their draft, which happens a second
  after each change. A session that waits for a reply keeps waiting,
  because its message and what is queued for it are in the data folder.
- **An update is a restart by hand.** The server never replaces itself,
  and no command of a session ends it: "It's always a manual command, we
  don't support self-updates (as of now). This may change in the future,
  but not a feature of the first version" (owner, 2026-12-09). It is the
  same on every system.
  - After an update of the package the owner stops `katai serve` and
    starts it again, where they run it, and runs `katai install` again
    ([0012](0012-katai-installs-itself-into-each-agent-from-its-binary.md)).
  - Until the restart the old server runs. Every command sends its katai
    version with its greeting, so that a server can answer an older
    command in the form that this command knows (owner, 2026-12-14). A
    server keeps serving every API version that it served (owner,
    2026-12-15). The same server and command work together, a newer
    server works with an older command, and an older server does not work
    with a newer command: "same server + same client = ok. newer server +
    old client = ok. older server + new client = not ok" (owner,
    2026-12-15). A command whose API version the server does not serve
    exits 2 with one line that names the command's katai version and API
    version, and the server's katai version where its record names it. The line
    says to start `katai serve` of this katai where the server is an older
    katai, and to give the home another address where it is another
    program. No command ends a
    server, so an old binary that still lies on a `PATH` cannot end one
    whose logs it could not read.
  - The new server reads the events of older versions as the newest and
    writes no log again
    ([0005](0005-the-state-is-one-event-log-per-unit.md)).
    A message that waited before the restart waits after it.
- **Work on katai itself.** A build from a clone uses a data folder, a
  settings file and an address of its own, through `--home <folder>` or
  its variable `KATAI_HOME` (owner, 2026-12-10). The data then lies in
  `<folder>/data/` and the settings in `<folder>/config.yaml`, so the
  build's page of settings never writes the owner's file. Where that file
  names an address other than the installed server's, the build never
  reaches that server. Without that file the build takes the default port
  5282, as the installed server does. `--config <file>` or `KATAI_CONFIG` names the settings
  file alone. An option beats its own variable, and `--home` also beats a
  `KATAI_CONFIG` that the owner's shell exports.

## Rejected alternatives

- A read of the server's own keys on each request, so that an edit in a
  terminal holds at once. Rejected by the owner (2026-12-15): it adds a
  read per request and a rule for a file with a parse error, and the
  settings page of the web, which is the only way to change these keys for a
  server that runs, gives the server the new addresses itself.
- A server that the first command starts in the background, which the
  owner pictured first and this record held until the audit: "For now,
  just the first command" (owner, 2026-12-08). They gave it up
  (2026-12-09). A server that a command starts has to outlive that
  command on three systems, two commands can start one at the same
  moment, and a command has to wait until the server answers. An owner who uses
  Codex had to start the server by hand all the same, because a command
  in Codex's sandbox can start none, and whether a server that a command
  of Claude Code started outlives that Claude Code was never run. It also
  needed commands that stop and restart the server, and an installer that
  restarts it.

- A settings file in TOML, which this record held first. Rejected by the
  owner, who uses YAML in all their applications.
- The default for a key with a bad value, with a warning. Rejected by the
  owner (2026-12-11): a server that binds another address than the file
  says is harder to notice than one that does not start.
- An unknown key that is kept, which the owner first picked and then took
  back (2026-12-11): a misspelled `bnid` would be kept and have no
  effect.
- A model alone per role. Rejected by the owner (2026-12-24), who picked the
  model with an optional effort: an effort that came later would need a new
  form of the key.
- `judge: sonnet` as a short form of a role with a model alone. Rejected by
  the session: a change would have to turn one form into the other.
- A link that the write replaces by a plain file. Rejected by the owner
  (2026-12-11): their dotfiles would stop following the settings.
- A write into the settings file itself. Rejected by the owner
  (2026-12-11): a crash or a full disk in the middle can leave half a
  file.
- The whole list of host names sent by the page. Rejected by the owner
  (2026-12-11): a changed name would land at the end without its comment.
- Edits of the list of host names by offset. Rejected by the owner
  (2026-12-11): an offset says which name is meant only against the list
  that the page read.
- A `public_url` whose host must be listed in `hosts`. Rejected by the
  owner (2026-12-11), because they would write the name twice and the
  example above would be refused.
- A file of its own that tracks which values the owner set. Rejected by the
  owner's pick (2026-12-11), because the settings file already shows it.
- The default written into the file at the first change. Rejected by the
  owner's pick (2026-12-11), because a later default would not reach
  them.
- A digest of the whole file as the state that the page sends. Rejected by
  the owner's pick (2026-12-11), because it would refuse a change after
  any edit of the file, also of a comment.
- A list that may hold a name twice. Rejected by the owner's pick
  (2026-12-11), because an edit by name would not say which entry it
  means.
- Wider permissions of the file after a write. Rejected by the owner's
  pick (2026-12-11), because no reader other than the account that owns the
  file needs it.
- On macOS, the settings file in `~/Library/Application Support/katai`
  with the data in a subfolder `data/` of it, or in `~/.config/katai`.
  Rejected by the owner, who picked `~/Library/Preferences`, the folder
  that macOS keeps for settings, apart from the data that sessions may
  write.
- `--root` for the folder that a build from a clone moves everything
  below. Rejected by the owner: the installer already calls that folder
  `--home`, and a second word would name one idea twice.
- An option that beats only its own variable. Rejected: `--home` with a
  `KATAI_CONFIG` that the owner's shell exports would read their
  settings file and bind the installed server's address.
- A service of the operating system that `katai install` writes, which was
  this record's first draft. Rejected by the owner for now: it is more to
  install and is there when nobody uses katai. It comes back as an option
  that an owner picks, in the idiom of each system, and is never forced.
- A fixed loopback port with a proxy as the way to another device.
  Rejected by the owner as the one way: the proxy is their own setup.
- A server per review on a free port. Rejected by the owner: several
  sessions share one server, and one address is what a second device opens.
- A port that moves between runs, with a file that says where the server
  is, as the outside tool has it. Rejected: whatever stands in front of the
  server would have to follow the port.
- A server that ends when nothing is open. Rejected for the reason above.
- A command with a higher version that asks the server to end and starts
  its own, which was this record's form until a review of the design.
  Rejected: a command inside Codex's sandbox can ask a server to end and
  cannot start one, so the first command after an update would leave no
  server, and a server that the owner runs under a program of their own
  would be replaced by one that this program does not hold.
- A server that replaces itself when a command of a higher version
  calls: it puts the new program in its own process and keeps its lock
  and its port. This record held it after a review of the design, with a
  second way for Windows, where a process cannot put another program in
  its own place. Rejected by the owner: "I would be fine with making the
  update process more manual and less automatic, ie more traditional:
  shutdown old server, start new server" (owner, 2026-12-09). It was
  the part of this record that no run had shown, and it needed a way per
  system. It may come back after the first version.
- A socket file in place of a port for the commands. Rejected: Codex's
  sandbox allows a socket file only by a setting per path (read), and it allows
  the loopback address with the network access that katai already asks
  for.
- A number of the interface between a command and a server, which a
  command named in its greeting, its first request to the server, and
  which this record held first. The owner replaced it by the API version
  in the path of the routes: "i feel, however, that "just" using api
  versions is much more common" (owner, 2026-12-15).
- An unversioned greeting, `/api/hello`, whose response lists the API
  versions that the server serves, which the session recommended. Rejected
  by the owner, who picked "Greeting versioned too", because "servers
  will - likely - never drop old versions, but instead provide backwards
  compatibility" (owner, 2026-12-15). What they give up: a server older
  than the command answers 404 and cannot name its own version, which
  the command then reads from the record where it can.
- A greeting without the command's version, which the session
  recommended. Rejected by the owner: "there's no reason for a client not
  to send the version of the command/api it thinks it's using" (owner,
  2026-12-14).
- A command that trusts the greeting's response alone and never tests the
  lock. Rejected by the owner, who picked "As the record says"
  (2026-12-14): a record stays after its server stops, and only a held
  lock says that its address may answer.

## Consequences

- No code says yet which key of the settings holds at once and which from
  the next start of the server. The work item that builds the page of the
  settings adds that code, because the page is the first to need it (owner,
  2026-12-15).
- On macOS katai keeps a YAML file in `~/Library/Preferences`, where Apple
  keeps the property lists of its own settings system.
- An older katai refuses a settings file into which a newer one wrote a
  key that the older one does not know.
- A known key with no value, such as `bind:` with nothing after it, reads
  as if the key were absent and is no mistake, and so does `server:` with
  no value. An owner's template starts that way, with every line under a
  key commented out.
- A mistake below `models` stops the server at its start and each command
  that looks for the server, because they read the same file.
- A misspelled model shows only when a subagent starts.
- The removal of a role takes the comments inside it along. The removal of
  its effort takes the comment beside the effort along.
- A file with several YAML documents is refused.
- `bind` takes an address and no name such as `localhost`, because a name
  can resolve to several addresses. A file whose `bind` holds a name is
  refused as a file with a value of the wrong kind.
- A settings file that is a link that points at nothing is refused by the
  read and by the write, and is not taken for a missing file. The write
  cannot know where the owner wants the file, and a read that gave the
  defaults would start the server on them without a word. So an owner whose
  dotfiles are not checked out yet cannot start the server, and no
  command that reads the settings runs.
- Where the settings file has a second name by a hard link, a change
  gives the file under the settings file's name its new content, and the
  second name keeps the old content, because the write replaces a file by
  a rename.
- An editor that saves the settings file while katai changes it can lose
  its edit, because it takes no lock
  ([0025](0025-a-file-is-written-whole-and-changed-under-a-lock.md)).
- The owner starts `katai serve` once per login, in a terminal or under a
  program of their own, before the first command of a session. The
  overview and the README say so where they say how katai is installed.
  Until then every command of a session stops with its one line, and no
  page answers. The service that the owner left for later closes this.
- While the server is down, nothing starts it: an open page waits for
  it, and so does the module of each session. A session that waits for a
  reply goes on only after the owner started the server and sent
  their reply.
- After an update the old server runs until the owner restarts it. The
  commands work with it where it serves their API version, so what is new
  in the server, such as a page, is not there until the restart. The owner
  learns of it only where the old server refuses a command, from that
  command's line. Where the old server does not know a command's request,
  that line says only that it answered 404. It does not tell the
  owner to restart the server. The owner left that out: "for now - we can assume the server and client always
  are the exact same version" (2026-12-23). Where
  it does not serve their API version, every
  command of a session stops with the line that names the command's
  version, and the server's where its record names that address, which
  tells the owner to restart it, and the commands of an adapter stay
  silent, so no reply is pushed until the restart.
- A restart drops the streams of the open pages and the waiting requests
  of the adapters, and each connects again.
- A command reaches a server that is bound to another address than the
  loopback one at that address. The one run in Codex's sandbox reached the
  loopback address, and no other was run
  ([0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)).
- A server that listens beyond the loopback address is open to everyone who
  reaches that address
  ([0015](0015-whoever-reaches-the-server-is-trusted.md)).
- Two users of one machine each set a port of their own.
- Something in front of the server has to pass an event stream without
  buffering it.
