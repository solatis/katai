# 0013. CI builds, tests and releases the binary, and a package per operating system brings it to an owner

Date: 2026-12-08

## Context

The first katai had no CI and no release. An owner cloned the repository and
ran the installer, and nothing was compiled. Its tests ran by hand, one
command per folder of scripts.

The owner decided that "new iteration should have CI", and named their
direction for releases: "i think we'll want to use github releases + proper
per-OS packages" (owner, 2026-12-08). The program is a compiled binary
([0002](0002-the-program-is-written-in-rust.md)). Asked whether CI also
tests on Windows, the owner picked "Windows fully, with a release" over tests
alone and over no Windows (owner, 2026-12-09).

What the research found about releases of a Rust program: one tool writes
the release workflow for GitHub and builds an archive per platform, a shell
installer, an installer for PowerShell (read), a Homebrew formula in a tap
and checksums. It signs a binary on
macOS and does not notarize it. Apple cannot attach a notarization to a
bare binary. Tools of their own build a `.deb` and an `.rpm`.

## Decision

### What CI checks on every pull request

- The format and the lints of the code, with warnings as errors. The lints
  are clippy's default set and its pedantic set, set once for the
  workspace, and a lint that proves noisy is allowed by a line with its
  reason (owner, 2026-12-10).
- The tests, on Linux, on macOS and on Windows. A test is one of five
  kinds:
  - **A unit test** of a function, such as the parsing of a document and
    the placing of a comment.
  - **A snapshot of a text**: every step of every stage printed in each
    context of its tests, and every layout drawn for a sample document.
    A change to a text shows as a change to its snapshot in the pull
    request.
  - **A test of the server without a socket**: a request to the router, and
    the events of a scratch data folder after it. A list of events and
    the read model that they add up to is a test without a server.
  - **A test of the binary**: the program run as an owner runs it, against a
    scratch data folder and a scratch home, such as an install and a
    message from `katai message post` to the reply that
    `katai session next` prints.
  - **A test of a function with the real program or service that it uses**,
    such as `git` on a scratch repository, or GitHub.
- One test in a real browser, at the width of a phone and of a desktop.
  It opens a message, selects words and writes a comment, and on the
  phone comments on a whole part. It loads the page again and finds its
  draft, sees a part change when a second message is posted meanwhile
  while its own form stays, and answers and sends. It is the only test of
  the pages' scripts, so it has one case per script. It also sends a
  reply from a page of another name and sees it refused
  ([0015](0015-whoever-reaches-the-server-is-trusted.md)).
- The licences and the security advisories of the dependencies, by
  cargo-deny. A dependency carries a permissive licence or MPL-2.0, from
  the list in `deny.toml`. The owner picked "Allow MPL-2.0 for every
  crate" when `directories` brought `option-ext`, which is MPL-2.0 alone
  (owner, 2026-12-10). A new licence is a reviewed commit to the list
  (owner, 2026-12-10).

No test runs a coding agent, because a run of an agent needs an account
and costs money. What an adapter does with an agent is verified by a run by
hand, which the record of the adapter names with its date and the agent's
version ([0003](0003-katai-serves-two-agents-and-adapts-to-each.md)).

One test asks the real GitHub, through `gh`, for the state of pull requests
that are closed or merged. It runs in every `cargo test`: "This is simpler and
more consistent and - for now - I am the only contributor and it's not an
unreasonable ask" (owner, 2026-12-28). It reads katai's own repository, which
the token of the workflow may read. A run by hand needs `gh`, a login for
github.com and a network.

The module of the plugin for Claude Code has no test of its own. Claude
Code has a runner for the tests of a plugin, with stand-ins for a process
and for a model, and it takes test files in TypeScript (read), which this
repository does not hold. The module therefore decides nothing: what it
runs is four of the five `katai session` commands, `next`, `ack`, `nack` and
`changed`, and a test of the binary covers each of them with every answer
that a module can give, among them a report that comes late and one that
never comes.

Every version that katai chooses is pinned and moves only by a commit: the
Rust version in `rust-toolchain.toml`, each dependency in `Cargo.lock`,
each action by its commit hash, each tool that CI installs by its version
and hash, and each runner by its operating-system version. "Always pin
versions everywhere, if not for stability also to protect against
toolchain security vulnerabilities" (owner, 2026-12-10). Two inputs move
without a commit. GitHub replaces the image build behind a runner label on
its own schedule, and a hosted runner cannot be pinned to one build. The
advisory database is read at its newest state on every run, so that a new
advisory stops a merge (owner, 2026-12-10).

The checks are required checks of the GitHub ruleset of `master`, so a push
lands on `master` only when the checks of its last commit pass (owner,
2026-12-10). The ruleset covers `master` alone, and no ruleset guards
`main`, the branch of the first katai (owner, 2026-12-10). A required check
reads only the last commit of a push, so whoever makes a commit runs the
same commands before it.

### What a release is

A release is a tag `v<version>`. Until the switch
([0014](0014-the-new-katai-is-built-beside-the-old-one.md)) the tags are
cut on the branch `master`, as versions below 1.0, so that the new katai can
be installed and run on real units before it replaces the first one. Until
the release workflow exists, the binary is built from the
worktree with `cargo install`. The release workflow builds the
binary for macOS on arm64 and on x86-64, for Linux on x86-64 and on
arm64 and for Windows on x86-64, and publishes on GitHub Releases:

- an archive per platform, with checksums,
- a shell installer that fetches the archive of the owner's platform,
- an installer for PowerShell that does the same on Windows,
- a Homebrew formula in a tap of katai's own, and
- a `.deb` and an `.rpm` for Linux.

The version is the one of the Cargo workspace, and `katai --version` prints
it with the commit it was built from.

An owner installs the binary by one of these, and then runs `katai install`
([0012](0012-katai-installs-itself-into-each-agent-from-its-binary.md)). An
update is the package's update and `katai install` again.

## Rejected alternatives

- No release, with a build from a clone by each owner. Rejected by the
  owner. An owner would need the Rust toolchain. A build from the worktree
  serves the work on katai itself, and every owner until the first release.
- An update command inside katai that replaces its own binary. Rejected: a
  package manager already does it, and a binary that a package installed
  must not be replaced behind the package's back.
- A package for every Linux distribution's own repository. Rejected for
  now: the release's files serve an owner of any of them.
- Tests that run a coding agent in CI. Rejected for the reason above.
- A plain `cargo test` that leaves the test against GitHub out, with a second
  command for it in CI and by hand. Rejected by the owner (2026-12-28), who has
  one command run every test.
- A stand-in for `gh` in that test. Rejected by the owner (2026-12-28): a
  stand-in does not notice a change of the real `gh` or of GitHub.
- A pull request of another public project in that test. Rejected by the session
  that planned it: whether the token of the workflow may read its checks is not
  known.
- Browser tests written in TypeScript. Rejected by the owner's rule for
  the whole repository. The browser test is driven from a language that the
  repository's rules allow.
- Following the newest stable Rust. Rejected by the owner: a Rust release
  could turn CI red with no change of katai.
- Only clippy's default lints. Rejected by the owner: the stricter set is
  cheap to turn on in an empty workspace and costly later.
- Any OSI licence but the GPL family. Rejected by the owner: a licence
  would enter without anyone deciding it.
- An exception for `option-ext` alone, with MPL-2.0 kept off the list for
  every other crate. Rejected by the owner, who allowed MPL-2.0 for every
  crate. The cost is that a crate under MPL-2.0 can now enter without a
  change to `deny.toml`.
- Exact versions in each `Cargo.toml`. Rejected by the owner: the lock file
  already fixes every build, and exact ranges make two crates that need
  different patch versions of one dependency fail to resolve.
- A pinned copy of the advisory database. Rejected: a new advisory would
  reach katai only by a commit, after the merge that it should have
  stopped.
- A new ruleset for `master` beside `default`, and a ruleset of its own for
  `main` with the same five rules. Rejected by the owner, who asked to
  "Remove main from the existing ruleset and integrate the checks into the
  existing one" (owner, 2026-12-10).

## Consequences

- The repository holds workflows, a lock file and a list of allowed
  licences, and a change to a dependency is reviewed.
- A release of the binary says where the source of each MPL-2.0 crate in it
  can be found, as section 3.2 of that licence asks of whoever distributes
  an executable.
- The Rust version, the actions, cargo-deny and the runners' operating
  systems are raised by hand, each by a commit.
- A new advisory or unmaintained notice against a locked crate turns CI
  red on every open pull request, also one that changes only a document,
  until a commit raises the crate or ignores the advisory in `deny.toml`
  with its reason.
- No rule on GitHub stops a deletion of `main`, a forced push, a merge
  commit, an unsigned commit or a push without a pull request there.
- CI runs for `master`, before and after the switch.
- A release is a tag, so the version on the released branch is raised by a
  commit before the tag.
- The release workflow takes tags below 1.0 on `master` until the switch.
  The switch tags the commit that passed the test of the switch.
- A binary for macOS that is not notarized may be refused when a browser
  downloaded it. Homebrew and the shell installer fetch it without the mark
  that makes macOS ask, which was read and not run. Signing and
  notarization need a developer account of the publisher, and they come
  with the first owner whom macOS stops.
- The tap is a second repository.
- `cargo test` fails without `gh`, a login or a network, and when GitHub does
  not answer. The test that reads pull requests breaks when somebody opens a new
  pull request from one of the two old branches whose pull requests it reads. A
  new name of katai's repository does not break it, because GitHub answers for
  the old name too.
- Every pull request has to pass on three systems, so a test of the data
  folder meets what differs between them at once: how a file is renamed
  and locked, and where an account's folders lie
  ([0025](0025-a-file-is-written-whole-and-changed-under-a-lock.md),
  [0007](0007-one-server-per-owner-is-started-by-the-owner.md)).
- **Windows is tested by CI alone**: "the only way we can/will run
  windows is through CI. Linux we could theoretically test through local
  docker, but probably also mostly through CI" (owner, 2026-12-09). CI
  tests katai's own parts on Windows: the data folder, the server, the
  commands, the installer against a scratch home, and an install from a
  release. The runs by hand of the agents are made on macOS.
- No coding agent is run on Windows, because CI runs none. How each
  agent behaves there, such as where it names its session, how a reply
  reaches it and where it keeps its files, stays read and not run until
  an owner on Windows reports it.
- A binary for Windows is not signed, and Windows may warn before it runs
  one that a browser downloaded (read, not run). A package of a package
  manager of Windows, and a binary for Windows on arm64, come with an owner
  who asks.
