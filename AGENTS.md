# katai

katai is a staged workflow for coding agents: one program that runs the
steps of each stage, keeps the state of every unit and serves a web view on
which the owner replies to the messages that sessions post, such as
questions and reviews. `doc/overview.md` says what
it does for a user and what its words mean, such as a unit and a work
item. This file is for agents that change katai itself.

This branch is the second katai, built from scratch beside the first one,
which lives on `main` until the switch
(`doc/adr/0014-the-new-katai-is-built-beside-the-old-one.md`).

## Layout

A path marked here exists on this branch, and a path marked planned does
not exist yet.

| Path                    | What it holds                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      | State   |
| ----------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------- |
| `doc/`                  | The overview, the architecture, the stages document, the requirements and the decision records. `doc/AGENTS.md` says what each holds                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | here    |
| `Cargo.toml`            | The Cargo workspace: its members, the fields that every crate shares, and the lints                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | here    |
| `Cargo.lock`            | The exact version of every dependency, which each command that builds reads with `--locked`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | here    |
| `rust-toolchain.toml`   | The Rust version, which rustup installs for every command in the workspace                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         | here    |
| `deny.toml`             | The licences that `cargo deny` allows                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | here    |
| `crates/katai-doc/`     | The document model. `crates/katai-doc/AGENTS.md` says what it holds                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | here    |
| `crates/katai/`         | The binary. `crates/katai/AGENTS.md` says what it holds                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            | here    |
| `stages/<stage>/`       | The texts of one of the six stages, of the codebase analysis in `stages/codebase-analysis/`, or of the test stage in `stages/test/`, whose `AGENTS.md` lists its texts. Only `stages/test/` exists so far, and each other folder comes with its stage. A folder holds those of these files that its stage prints: `frame.md` with the stage's part of the frame, which is the text printed once per run, `steps/<template>.md`, `tasks/<task>.md` with what a step gives a subagent to do, and `refusals/<refusal>.md` with the stage's refusals at `start`. The codebase analysis prints its `frame.md` with its first step, because it keeps no run. Each is a template that cargo compiles into the binary, with values and loops and no `if`, so a case gets a file of its own ([0010](doc/adr/0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)) | here    |
| `stages/.gitattributes` | Keeps a checkout from rewriting the line ends of the texts                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         | here    |
| `stages/shared/`        | What the stages share. `stages/shared/AGENTS.md` lists the files that exist so far, and the others come with the first stage that prints them. The folder is for the shared part of the frame, the step `handover`, the template `setting`, with which a step asks for a setting, the template `delegate`, with which a step gives its work to a skill, and `errors/<error>.md`, the templates of the refusals and errors of a wrong call that any stage gives a session, such as the refusal of a call of a step that the run does not offer                                                                                                                                                                                                                                                                                                                                                      | here    |
| `skills/`               | What `katai install` writes into an agent: the skills that the owner types, the skill on posting a message, the standards, the github skill, the subagents, and the plugin that hands a reply to a session                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         | planned |
| `web/`                  | The templates, the styles and the scripts of the pages                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             | planned |
| `.github/workflows/`    | CI, and the release workflow, which is planned. `.github/workflows/AGENTS.md` says what each workflow checks and why a workflow copies a pin or a runner's label                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | here    |
| `.gitignore`            | `/target`, where cargo builds                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      | here    |
| `README.md`             | How a user installs katai                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          | planned |
| `LICENSE`               | The MIT licence                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | here    |

## Where each kind of knowledge lives

- A decision that a later change could undo without knowing why is a
  record in `doc/adr/`. `doc/adr/AGENTS.md` says the form of a record. When
  a decision changes, its record is rewritten in place.
- What a part's folder holds, what each of its files does and how its
  tests run is in that folder's `AGENTS.md`. A part's folder is one that
  the layout above lists, and a row such as `stages/<stage>/` lists each
  folder that it matches. A folder inside a part, such as `src/`, needs no
  `AGENTS.md` of its own, and its files are rows of the part's
  `AGENTS.md`. Where such a folder holds a kind of document with rules of
  its own, as `doc/adr/` does, the part's `AGENTS.md` links an `AGENTS.md`
  of that folder. The work item that makes a part's folder writes its
  `AGENTS.md`, and turns the folder's row in the layout from planned to
  here, or adds the row where the layout has none. A work item that adds a
  file adds the file's row to the `AGENTS.md` of its part, or to the layout
  above where the file lies at the root.
- What a part of the program is and how it talks to the others is in
  `doc/architecture.md`.
- Which stages there are and what each step does, reads, writes and asks
  is in `doc/stages.md`, which also lists each question to the owner with
  the step that asks it.
- What the owner requires is a line of `doc/requirements.md`.
- A rule that a stage follows lives in the texts of that stage, in
  `stages/<stage>/`, in `stages/shared/` where every stage follows it, or
  in a rule file of the standards.
- What a user needs is in `README.md` and `doc/overview.md`.
- A reason that concerns one function lives in the comments of that
  function.

## What may go into katai

katai is public and has to work for someone who has never heard of its
author. A sentence belongs in katai only if a stranger with a GitHub
repository could use it unchanged.

- No company, no person, no private repository. katai's author and its
  repositories are named only where a file needs them: the copyright line
  of `LICENSE`, the install lines of `README.md`, and a plugin of a coding
  agent that the installer offers.
- No tracker product other than GitHub, and no id of a real ticket.
- No product for asking the user or showing a review. katai asks and shows
  on its own pages. Where a record has to speak of the tool that the first
  katai left, it says "the outside tool".
- No coding agent by name in a stage text, a rule file or a subagent's
  text. A coding agent is named in the adapter of that agent, in `doc/` and
  in `README.md`. A stage text speaks of what every agent has, and a template
  of a step is printed only for a session that has the capability it needs
  (`doc/adr/0003-katai-serves-two-agents-and-adapts-to-each.md`).
- No outside skill by name.
- The owner's own words may be quoted in a record, as "owner, <date>".

What holds for one user in every repository belongs in that user's own
configuration of the coding agent. What holds in one repository belongs in
that repository's instruction file.

## Changing katai

- A change opens its design with the end state: what the owner types and
  sees, what a session runs and receives, and what lies on disk.
- No TypeScript anywhere in the repository. The pages' scripts, and the one
  module of the plugin for a coding agent, are plain JavaScript with no
  build step.
- Every version is pinned: the Rust toolchain in `rust-toolchain.toml`,
  each dependency through the tracked `Cargo.lock` and `--locked`, each
  action of a workflow by its commit hash, each tool that CI installs by its
  exact version and hash, and each runner by its operating-system version. A
  `Cargo.toml` names its dependencies with ordinary ranges
  ([0013](doc/adr/0013-ci-builds-tests-and-releases-the-binary.md)).
- Each commit passes what CI runs, from the root of the workspace, because
  a required check reads only the last commit of a push
  ([0013](doc/adr/0013-ci-builds-tests-and-releases-the-binary.md)):

  ```
  rustup toolchain install
  cargo fmt --all --check
  cargo clippy --workspace --all-targets --locked -- -D warnings
  cargo test --workspace --locked
  cargo deny --locked check
  ```

  On a local machine, `cargo install cargo-deny@0.22.3 --locked` installs
  the version of `cargo deny` that CI uses. CI installs it through an
  action that checks the binary's hash. `.github/workflows/ci.yml` runs
  the same commands with the same version, and the notes there name this
  file. These copies depart from rule 9 of `code.md` of the standards, one
  home per value, because a reader should not have to parse a workflow to
  learn them. A change of a command or of the version edits both files
  (owner, 2026-12-10). CI runs clippy on Linux, macOS and Windows, so code
  that only another system compiles is linted only in CI.

- `cargo build --workspace --locked` builds every crate, and
  `cargo install --path crates/katai --locked` installs the binary from the
  worktree until a release brings it.
- A claim about a coding agent that a change rests on is verified by a run
  with the installed version, and the record names the run with its date
  and the agent's version.
- A stage text is written for a step of `doc/stages.md`. What the owner
  sees or answers in the first katai stays, unless a decision record drops
  it
  ([0010](doc/adr/0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)).
- The records of the first katai are inspiration and are not copied.
  `doc/adr/0016-the-records-of-the-first-katai.md` lists each. The work
  item that builds a stage writes a record from scratch for each subject
  of those records that concerns the stage and still applies, as far as no
  record of this branch decides it.
- Commit messages are one line: `type(scope): subject`, imperative and
  lowercase, with no body.
- A change reaches the branch through a pull request, which lands by a
  fast-forward: the branch takes each commit of the pull request as it is,
  with no squash and no merge commit. Where the branch moved since the
  pull request was cut, the pull request is put on top of it first. GitHub
  has no button that does this, so the pull request lands by a push of its
  last commit, and GitHub then shows it as merged. The repository's rules
  refuse a history that is not linear, a forced push and a commit without
  a signature. Each commit lands as it was written, so each one has the
  one-line form above.
- A value that does not depend on case, such as a host name or an email
  address, is compared without case and stored in lower case. A value is
  brought into its stored form before it is stored. A folder's path is
  compared without case on every system, so two paths that differ only in
  case count as one folder. It is stored as it was given, because a system
  that tells two cases of a folder apart finds the folder only by the given
  spelling (owner, 2026-12-11).
- A test of code that reads or writes files, or that talks to a service,
  runs against the real files in a temporary folder, or the real service,
  through the functions that a caller uses. Only a drawn test, which runs
  hundreds of cases, runs on values alone. This departs from rule 6 of
  `tests.md` of the standards, a behavior is tested at the lowest kind that
  reaches it, because the repository prefers tests with real files and
  real services. Where a behavior holds for a set of inputs, its test draws
  the inputs, and the cases that matter on their own are rows of one table
  (owner, 2026-12-11).
