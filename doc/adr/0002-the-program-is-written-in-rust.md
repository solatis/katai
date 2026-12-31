# 0002. The program is written in Rust, on axum and askama

Date: 2026-12-08

## Context

The first katai was Python with the standard library alone, so that a clone
ran on any machine with Python 3. One program with a server, a state and
pages needs more than the standard library offers
([0001](0001-katai-is-one-program-with-a-web-view.md)). The owner has much
more experience with Rust than with the alternatives, and named it:
"very rich type system, solid web frameworks and a solid asyncio story", and
"I don't like typescript personally" (owner, 2026-12-08). They picked "Rust is
decided" over a comparison of languages, and "It can hold any dependency it
needs/wants".

A probe measured a set of crates close to the one below, once, on a laptop
with 16 cores: 252 crates, a clean release build of 34 seconds, and a
stripped binary of 9 MB. The probe also held an SDK for MCP and a cleaner
of HTML, which this record does not pick, and it lacked the editor of TOML
files. Without the SDK the binary is about 2 MB smaller. The bundled
SQLite, the code highlighter and the final link dominate both numbers.
The probe held SQLite too, which katai does not use
([0005](0005-the-state-is-one-event-log-per-unit.md)),
so the program is smaller than the probe by that much.

## Decision

The program is written in Rust (owner, 2026-12-08). It is one binary,
`katai`, which holds the commands, the server, the pages' templates and
assets, and the texts of the stages.

| Part                                                     | Pick                                                             | Why                                                                                                                                                                                                                                                                |
| -------------------------------------------------------- | ---------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Web framework                                            | axum on tokio                                                    | It is the smallest of the maintained frameworks (66 crates for a minimal server), serves event streams, and a test calls a router with no socket. How the server uses tokio's tasks and threads is [0017](0017-the-servers-concurrency-is-tasks-with-mailboxes.md) |
| Templates                                                | askama                                                           | A template is checked when the program is compiled, and one block of a template renders alone, which gives a page its parts. The step texts of the stages are templates of the same engine ([0027](0027-a-stage-text-is-a-template-without-conditions.md))         |
| Storage                                                  | files: one log of JSON lines per unit, through serde_json        | [0005](0005-the-state-is-one-event-log-per-unit.md). No database                                                                                                                                                                                                   |
| Markdown                                                 | pulldown-cmark                                                   | It gives the place in the source of every part, and it reads an id after a heading and the first line of a fence, which the documents use                                                                                                                          |
| Diff inside a line                                       | similar                                                          | It has no dependency                                                                                                                                                                                                                                               |
| Reading git and running its actions                      | the command `git`, run by the `katai` command                    | The part "Running git" below says why and how, and [0042](0042-katai-runs-the-routine-git-actions.md) says which actions katai runs                                                                                                                                |
| Reading a pull request, opening it and changing its base | the command `gh`                                                 | [0031](0031-katai-reads-what-it-decides-on-and-the-agent-reads-the-rest.md) and [0042](0042-katai-runs-the-routine-git-actions.md) say when katai uses it and what happens otherwise. katai requires no `gh` (owner, 2026-12-23)                                   |
| Code highlighting                                        | syntect, with classes in the HTML and its pure-Rust regex engine | Its grammars cover the common languages at 2 MB. A highlighter on tree-sitter cost 25 MB for 16 languages                                                                                                                                                          |
| Assets                                                   | rust-embed                                                       | A debug build reads the styles and the scripts from disk, and a release build holds them in the binary. The stage texts are templates and are compiled in every build                                                                                              |
| Command line                                             | clap                                                             |                                                                                                                                                                                                                                                                    |
| The settings file of Codex                               | toml_edit                                                        | It keeps the comments and the order of an owner's file, but for the losses that [0012](0012-katai-installs-itself-into-each-agent-from-its-binary.md) names                                                                                                        |
| The settings file of Claude Code                         | jsonc-parser, with its feature `cst`                             | It keeps the layout of an owner's file. `serde_json` with its order kept would save a crate, and it would write the whole file in a layout of its own                                                                                                              |
| The settings of katai                                    | a YAML file, read and changed through yaml-edit                  | The owner picked YAML. The crate keeps the comments of an owner's file, which a test of the settings pins                                                                                                                                                          |

The repository is a Cargo workspace. The document model, which is the
parsing of a document, the placing of a comment and the typed reply, is a
crate of its own without a web framework, so that its tests run without a
server.

**Running git.**

- katai requires `git` and uses no library for it (owner, 2026-12-23). A
  fetch needs the command in any case.
- It looks for `git` on the search path and then in the usual install
  folders of the system (owner, 2026-12-23), because a coding agent can
  start its shell with a short search path. It skips a relative entry of
  the search path, because the entry could name a program that a repository
  holds.
- A run has no time limit of katai's own (owner, 2026-12-26), because git
  has limits of its own and can wait for the owner, as for the touch of a
  security key. A run lasts until git ended and each process that git
  started has closed its output.
- A failed run keeps its reason. An exit keeps its status and its message.
  katai does not tell a refusal by a sandbox or by the network apart from
  other failures, because git exits with 128 for those and for many others,
  and only the wording of its message differs.
- A read of git's output for which the system returns an error ends katai
  with a panic (owner, 2026-12-27). katai waits for git with
  `wait_with_output` of the standard library, which panics there.
- git prints English messages, does not ask for a password on the terminal
  and takes no optional lock. It gets none of the variables that name
  another repository, such as `GIT_DIR`, which git sets for
  `git rebase --exec`.

## Rejected alternatives

- Staying on Python. Rejected by the owner, who asked for a typed language.
- TypeScript, on Node or Bun. Rejected by the owner.
- actix-web and Rocket. Rejected: each builds more than twice as many crates
  for the same server, and Rocket had no release for two years.
- A template engine that reads its templates at runtime, such as minijinja.
  Rejected: a mistake in a template would show on a page and not in the
  build. It comes back if the pages need templates that change without a
  build.
- A Markdown parser that builds a tree, such as comrak. Rejected: it reads
  no attributes after a heading, which the documents use for the id and the
  kind of a section.
- A library for git inside the program. Rejected by the owner (2026-12-23):
  "if we still need `git` for a fetch and `gh` for the token, there's little
  value". The token is the one for GitHub, which `gh` holds where it is
  installed. git2 without network support adds 8 crates, and gix adds 67 to 103.
- The search path alone, or a setting for the path of `git`. Rejected by the
  owner (2026-12-23), who picked the usual folders after the search path.
- A time limit of katai's own for each run of git, at which katai ends git.
  Rejected by the owner (2026-12-26): "Rely on timeouts of git itself. If,
  for example, an MFA security key prompt or something must be accepted, we
  wait as long as necessary. Git is trusted to behave well and long timeouts
  are exceptional and not a risk."
- The end of every process that git started at such a limit, through the crate
  `process-wrap`. Rejected by the session: on Windows it reports the end of
  git only once every process that git started has ended, and git can leave
  a daemon running on purpose. On the other systems it puts git into a process
  group of its own, where git misses the Ctrl-C that ends katai.
- A limit of 20 seconds for each run of `gh`, after which katai asks the
  session for the state of the pull request. Rejected by the owner
  (2026-12-28), who has katai wait for `gh` as it waits for git.
- A wait of katai's own that reads both outputs of git, so that a failed
  read is an error with a line for the owner. Rejected by the owner
  (2026-12-27): it takes 31 lines and a thread, and only a broken system
  brings such a failure about.
- The crate `which` for the search. Rejected by the session: on Windows it
  takes any file with an ending as a program, and it finds nothing where
  `PATHEXT` is not set.
- A second YAML crate that reads the settings into types, beside the crate
  that changes the file. Rejected by the owner (2026-12-11), because two
  parsers can disagree about one file.
- A change of the settings that is written without a read-back of the new
  text. Rejected by the session, because the YAML crate is young and a
  settings file that does not read would stop the server.
- A changed value written with the quotes that the owner wrote around it.
  Rejected by the session, because the program would have to quote and
  escape a value itself, which the crate does.
- An SDK for MCP. Rejected with MCP itself
  ([0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)).

## Consequences

- An owner installs a binary for their platform, and nothing runs from a
  clone ([0013](0013-ci-builds-tests-and-releases-the-binary.md)).
- A change to a stage text reaches an owner with a new binary.
- A clean build on a CI runner takes several times the 34 seconds, because
  a runner has 3 or 4 cores.
- The versions of the crates are pinned and their licences and advisories
  are checked in CI, as
  [0013](0013-ci-builds-tests-and-releases-the-binary.md) says.
- The list of the usual install folders has to be kept up to date. An
  install of Git for Windows for one user, below `%LOCALAPPDATA%`, is found
  only through the search path.
- An owner whose only git lies behind a relative entry of the search path gets
  the error that lists the folders.
- With a short search path, git does not find a helper that lies in its own
  folder, such as `git-lfs`.
- On macOS `/usr/bin/git` is there also without the developer tools. git
  then counts as found, and each run fails with the text that names the
  missing tools.
- A git that hangs, as in a folder of a drive that hangs, holds the command
  until the owner or the coding agent ends it.
- katai waits for `gh` without a limit of its own too (owner, 2026-12-28). A
  read of one pull request took about a second. A `gh` that hangs holds the
  command until the owner or the coding agent ends it.
- A command that reads a pull request therefore does not return at once. It is
  one of the two exceptions to the rule on the commands that a session runs,
  which requirement 8 of [the requirements](../requirements.md) holds. The other
  is a command that fetches, pushes, or opens or changes a pull request, and
  record [0042](0042-katai-runs-the-routine-git-actions.md) says how it waits.
- A process that git leaves running, such as a daemon, holds the command as
  long as it keeps git's output open.
- An owner who points git at a repository by `GIT_DIR` alone cannot use katai
  there.
- The first caller that has to tell a refusal by a sandbox or by the network
  apart adds a case to the error.
- That pulldown-cmark gives the whole first line of a fence, and byte
  ranges for text of more than one byte per character, is read in its
  documentation and not run. The first work item that parses a document tests
  both.
- katai's own settings are a YAML file, which the owner picked
  ([0007](0007-one-server-per-owner-is-started-by-the-owner.md)), and the
  program reads it and changes it through one crate, yaml-edit, so that
  what the read accepts is what the write can change (owner, 2026-12-11).
- The crate keeps the comments when a value changes, with a few exceptions,
  which the comment of `prepare_settings_change` in
  `crates/katai/src/settings.rs` lists. A test of the settings pins that.
- Its parser accepts a file that is no YAML, such as one with a tab as
  indentation or a key given twice, so the read also runs the crate's
  strict check and refuses what it reports as an error.
- It keeps the comments inside a list only while the list is edited entry
  by entry, so the host names change by single edits
  ([0007](0007-one-server-per-owner-is-started-by-the-owner.md)).
- A changed value loses the quotes that the owner wrote around it, and a
  key that is taken out takes the comment on its line with it.
- The crate is young, so two things guard against a fault of a later
  version. Before the program writes a change, it reads the new text
  back, and writes nothing where that text does not read as settings.
  Where a version loses a comment, the test of the settings fails.
