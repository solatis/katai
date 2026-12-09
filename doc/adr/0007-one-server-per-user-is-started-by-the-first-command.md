# 0007. One server per user is started by the first command that needs it, and listens where the settings say

Date: 2026-12-08

## Context

The owner reads and answers from another device: "Remote support is
actually important" (owner, 2026-12-08). He picked "One shared server" over
a server per review (owner, 2026-12-08). He pictures that "when a workflow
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

## Decision

One server per user serves every repository, unit and session of that user
(owner, 2026-12-08). It is the command `katai serve`.

- **The first command starts it** (owner, 2026-12-08). A command that a
  session or a person runs and that finds no server starts one as a process
  of its own, which outlives the command, waits until it answers, and goes
  on. A lock in the data folder lets two commands at once start one server,
  and keeps a second server from the folder. The lock is one file that is
  never replaced or removed. The record of the server is a hint that a
  command checks by asking the server, and no lock.
  The server writes a record of itself into the data folder: its process,
  its address, its build and the path that it was started by.
- **`katai serve` also runs by hand**, in a terminal or under whatever the
  user runs their programs with. A command then finds that server and
  starts none.
- **Where it listens is a setting.** Without settings the server listens on
  the loopback address, on port 5282, which is the simple case: the pages
  open on the same machine. A user who wants more names the address to
  bind, and the address that links are printed with:

  ```yaml
  # ~/.config/katai/config.yaml
  server:
    bind: "127.0.0.1:5282"
    public_url: "https://katai.example.net"
    hosts:
      - katai.lan
  ```

  On Windows the file is `%APPDATA%\katai\config.yaml`.

  The file is YAML, which the owner picked over the TOML of this
  record's first form: "I'm generally more familiar with YAML and all my
  applications use that" (owner, 2026-12-08).

  The server answers only under the names that it is set up with: the
  loopback names, the address of `bind`, the host of `public_url` and
  each name of `hosts`
  ([0015](0015-whoever-reaches-the-server-is-trusted.md)). katai prescribes no proxy and no tunnel. A proxy in front of the loopback
  port, a bind to an address of a private network, and a tunnel are each
  the user's own setup, and the overview names what each needs.

- **The settings are a file, and the web changes it too.** The owner
  asked for both: the settings lie in a file at one place, and "these
  things should be configurable through UI as well" (owner, 2026-12-08).
  A page of the web shows `bind`, `public_url` and `hosts` and changes
  them. The page sends the keys that the owner changed and the state of
  the file that it showed. The server reads the file again, changes those
  keys and keeps the rest with its comments, and writes the file whole.
  Where a key that the page changes was changed in the file meanwhile,
  as by the owner in a terminal, it writes nothing and shows both values.
  That the comments are kept rests on a crate that was not run
  ([0002](0002-the-program-is-written-in-rust.md)).
  - A change of `public_url` or of `hosts` holds at once.
  - A change of `bind` holds from the next start of the server, and the
    page says so, because a new address can cut off the device that
    changed it.
  - The page refuses a change that takes away the name under which its
    own request came.
- **How a command finds the server.** It reads the address from the
  settings and asks `/agent/hello`. Where the setting binds every address
  of the machine, the command asks the loopback one. Where no server
  answers there and the lock is held, a server runs at another address,
  as after a change of `bind` that holds from the next start: the command
  then asks the address that the server's record names. The answer names the data folder, the
  version of the server and the number of the interface between a command
  and a server, so a command knows that the listener is this user's katai,
  and no other program on that port.
- **What the server holds in memory.** The state, which it builds from the
  logs of the data folder at its start, the open streams of pages and the
  waiting requests of sessions. Whatever has to outlive the server is a
  file of the data folder: an event in a log, or one of the files that
  the record of the state names
  ([0005](0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md)).
- **It runs until it is stopped.** `katai server stop` stops it. It does
  not end by itself while nothing is open, because the page that shows
  where each unit stands has to answer, and the next command would only
  start it again.
- **A crash, or a restart of the machine.** Nothing starts the server until
  the next command of a session or a person. An open page shows that it
  lost the server, and connects again when one is there. The owner loses
  what he typed since the last save of his draft, which happens a second
  after each change. A session that waits for a reply keeps waiting,
  because its message and what is queued for it are in the data folder.
- **An update.** The server replaces itself, and no command ends it. Every
  command sends its version with its first request, also a command of an
  adapter and a command inside a sandbox. Where that version is higher
  than the server's, the server finishes the requests that it holds and
  replaces its own program, in its own process, by the one at the path
  that it was started by. So it keeps its terminal, or whatever the user
  runs it under, and it needs nothing of the command, which waits until
  the server answers again. An update that puts the new binary where the
  old one lay, as each package of a release does
  ([0013](0013-ci-builds-tests-and-releases-the-binary.md)), is found
  this way. The new server reads the events of older versions as the newest and writes no log again. A message
  that waited before the update waits after it.
  - The server's record keeps the highest version that it replaced itself
    for, so it does that once per version.
  - The server keeps its lock and its listening port over the
    replacement, and hands both to the program that takes its place. So
    a command that arrives while the new program rewrites and reads the
    logs waits for its answer, finds no free lock and starts no second
    server.
  - Where the server still has the lower version after that, the command's
    binary lies at another path than the server's. The command then talks
    to the server where both have the same number of the interface, and
    else exits 2 and names both versions and both paths.
  - A command with a lower version, such as an old binary that still lies
    on a `PATH`, asks for nothing: it talks to the server that runs where
    both have the same number of the interface, and else exits 2 and names
    both versions. So an old command cannot end a server whose logs it
    could not read.
  - On Windows a process cannot put another program in its own place.
    There the server starts the new program as a process of its own and
    ends, and the new one takes the lock and the port. The server does
    this itself, so it still needs nothing of the command, which waits
    until a server answers again. The new server no longer runs in the
    terminal, or under the program, that the user started the old one
    with (owner's pick of Windows, 2026-12-09).
- **Work on katai itself.** A build from a clone uses a data folder, a
  settings file and an address of its own, through one option that names
  a folder for all three, or its environment variable. So it never meets
  the installed server, and its page of settings never writes the user's
  file.
- **What an adapter runs never starts a server.** The command that the
  plugin's module runs for what is due for a session
  ([0006](0006-katai-identifies-each-session-and-reaches-it.md)) stays
  silent where no server answers, so a session that never used katai
  starts nothing.
- **Inside a sandbox a command starts no server.** Where a command runs in
  an agent's sandbox, it says in one line that no server answers and that
  `katai serve` starts one, and exits 2.

## Rejected alternatives

- A service of the operating system that `katai install` writes, which was
  this record's first draft. Rejected by the owner for now: it is more to
  install and is there when nobody uses katai. It comes back as an option
  that a user picks, in the idiom of each system, and is never forced.
- A fixed loopback port with a proxy as the way to another device.
  Rejected by the owner as the one way: the proxy is his own setup.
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
  server, and a server that the user runs under a program of their own
  would be replaced by one that this program does not hold.
- A socket file in place of a port for the commands. Rejected: Codex's
  sandbox allows a socket file only by a setting per path (read), and it allows
  the loopback address with the network access that katai already asks
  for.

## Consequences

- After a restart of the machine no page answers until a session or the
  owner runs a command of katai. A user who reads from a phone first has to
  start `katai serve` some way of their own. The service that the owner
  left for later closes this.
- A user of Codex alone has to start `katai serve` in a terminal once per
  login, because a command in Codex's sandbox starts none. The overview
  and the README say so where they say how katai is installed. Whether a
  rule of Codex lets katai's command run outside the sandbox, so that it
  can start the server there, was read in Codex's documentation and not
  run. The milestone on reaching the agents runs it.
- While the server is down, nothing that waits starts it: an open page
  waits for it, and so does the module of each session. A session that
  waits for a reply goes on only after a session or a person ran a command
  and the owner sent his reply.
- Whether a server that a command of Claude Code started outlives that
  Claude Code was not run. Where it does not, the next command starts it
  again, and the pages are gone in between.
- A server that replaces itself drops the streams of the open pages and
  the waiting requests of the adapters, and each connects again. It finds
  the new binary only at the path that it was started by. Where an update
  removed that path, the server goes on as it is, and the commands follow
  the rule of the interface's number until the user starts `katai serve`
  again. That a server replaces its program in its own process under each
  way of starting it was not run. Nor was the way of Windows: that a server
  starts its successor and ends, and what a command meets in the moment
  between the two. The milestone on the server runs both.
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
