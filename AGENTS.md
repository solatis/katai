# katai

katai is a staged workflow for coding agents: one program that runs the
steps of each stage, keeps the state of every unit and serves a web view on
which the owner replies to the messages that sessions post, such as
questions and reviews. `doc/overview.md` says what it does for an owner, and
`doc/glossary.md` says what its words mean, such as a unit and a work item.
This file is for agents that change katai itself.

This branch is the second katai, built from scratch beside the first one,
which lives on `main` until the switch
(`doc/adr/0014-the-new-katai-is-built-beside-the-old-one.md`).

## Layout

A path marked here exists on this branch, and a path marked planned does
not exist yet.

| Path                  | What it holds                                                                                                                                                                                                                                                                                                                                                 | State   |
| --------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------- |
| `doc/`                | The overview, the glossary, the architecture, the stages document, the requirements and the decision records. `doc/AGENTS.md` says what each holds                                                                                                                                                                                                            | here    |
| `Cargo.toml`          | The Cargo workspace: its members, the fields that every crate shares, and the lints                                                                                                                                                                                                                                                                           | here    |
| `Cargo.lock`          | The exact version of every dependency, which each command that builds reads with `--locked`                                                                                                                                                                                                                                                                   | here    |
| `rust-toolchain.toml` | The Rust version, which rustup installs for every command in the workspace                                                                                                                                                                                                                                                                                    | here    |
| `deny.toml`           | The licences that `cargo deny` allows                                                                                                                                                                                                                                                                                                                         | here    |
| `crates/katai-doc/`   | The document model. `crates/katai-doc/AGENTS.md` lists its files                                                                                                                                                                                                                                                                                              | here    |
| `crates/katai/`       | The binary. `crates/katai/AGENTS.md` lists its files                                                                                                                                                                                                                                                                                                          | here    |
| `stages/`             | The texts of the stages, as templates in the binary. `stages/AGENTS.md` lists its folders and says which exist so far                                                                                                                                                                                                                                         | here    |
| `skills/`             | What `katai install` writes into an agent: the skills that the owner types, the skill on posting a message, the standards, the github skill, the subagents, and the plugin that hands a reply to a session. Also the instructions for whoever changes a rule, which are not installed. `skills/AGENTS.md` lists its files and says which folders exist so far | here    |
| `web/`                | The templates, the styles and the scripts of the pages                                                                                                                                                                                                                                                                                                        | planned |
| `.github/workflows/`  | CI, and the release workflow, which is planned. The documents of that folder say what each workflow checks and why a workflow copies a pin or a runner's label                                                                                                                                                                                                | here    |
| `.gitignore`          | `/target`, where cargo builds                                                                                                                                                                                                                                                                                                                                 | here    |
| `README.md`           | How an owner installs katai                                                                                                                                                                                                                                                                                                                                   | planned |
| `LICENSE`             | The MIT licence                                                                                                                                                                                                                                                                                                                                               | here    |

## Where each kind of knowledge lives

Temporary: `skills/katai-standards/knowledge.md` holds the rules of this
section that apply to every repository. They stand here too until the
sessions that work on katai load the standards, which starts with the switch
([0014](doc/adr/0014-the-new-katai-is-built-beside-the-old-one.md)). What
holds for this repository alone stays here after that.

- A decision that a later change could undo without knowing why is a
  record in `doc/adr/`. `doc/adr/AGENTS.md` says the form of a record. When
  a decision changes, its record is rewritten in place.
- Before you work in a folder below the root, open the nearest `AGENTS.md`,
  in that folder or above it, and the `README.md` where the table there
  names one for your task. This holds for `doc/` too. Not every agent loads
  these files by itself.
- Which files a folder below the root holds is in the `AGENTS.md` of that
  folder, which is an index. It holds one sentence on what the folder is, a
  table with a row for each file and each subfolder, and the commands that
  are run for this folder alone. A subfolder that holds only the tests of a
  file in the table gets no row where it has an index of its own
  (owner, 2026-12-24). The columns are `File`, `What` and
  `When to open`. "When to open" names tasks with a verb, such as "changing
  how a line is written". No rule, reason or account of how the code works
  stands in it.
- What the code of a folder does not show is in the `README.md` beside the
  index: the instructions, the invariants, the reasons and the departures
  that concern the folder. A departure says where the folder's code does
  not follow the standards, which are the rule files of
  `skills/katai-standards/`. `skills/AGENTS.md` lists them. A departure
  cites a rule by its title in those files, with the title on one line,
  because whoever changes a title searches for it. The README exists only
  where there is such knowledge, and the index has a row for it. In this
  repository the code may depart from the standards only where an
  instruction file, such as this one, states the departure. The README of a
  folder is an instruction file too, so the code may follow a departure that
  it states, also one that concerns a single file.
- An instruction in a README says what to do, what goes wrong otherwise and
  each exception that changes how to apply it. A reader who opens no other
  document can tell a change that it permits from a similar one that it
  forbids. Where a record holds the decision, the README links it, with the
  record's number as the link's text, for the alternatives and the costs.
  The instruction then stands in two places. This departs from the rule
  "One home for a rule or a value" of `code.md` of the standards, because a
  reader who opens
  no other document has to tell a permitted change from a forbidden one
  (owner, 2026-12-24).
- Every folder is encouraged to have an `AGENTS.md`, also one with a single
  file, and none is required to. The files of a subfolder without one are
  listed by their path in the nearest folder above it that has an index.
  The layout above lists the files that no index covers, such as those at
  the root. A work item that adds, renames or
  removes a file updates its row. The work item that makes a folder of the
  layout turns its row from planned to here, or adds the row.
- In the root, in `doc/` and in the folders below `doc/`, the `AGENTS.md` is
  not only an index. It also holds rules, and the root `README.md` is for
  owners ([0021](doc/adr/0021-a-folder-has-an-index-and-a-readme.md)).
- What concerns one file is in its header comment, except a departure, and
  what concerns one function is in the comments of that function. What
  concerns a file that can hold no comment, such as a `.jsonl` file, is in
  the README of its folder.
- What a part of the program is and how it talks to the others is in
  `doc/architecture.md`.
- Which stages there are and what each step does, reads, writes and asks
  is in `doc/stages.md`, which also lists each question to the owner with
  the step that asks it.
- What the owner requires is a line of `doc/requirements.md`.
- A rule that a stage follows lives in the texts of that stage, in
  `stages/<stage>/`, in `stages/shared/` where every stage follows it, or
  in a rule file of the standards.
- What an owner needs is in the root `README.md` and `doc/overview.md`.

## What may go into katai

katai is public and has to work for someone who has never heard of its
author. A sentence belongs in katai only if a stranger with a GitHub
repository could use it unchanged.

- No company, no person, no private repository. katai's author and its
  repositories are named only where a file needs them: the copyright line
  of `LICENSE`, the install lines of the root `README.md`, a plugin of
  a coding agent that the installer offers, and the test of the reader of
  pull requests, `crates/katai/src/code_host/tests.rs`.
- A product that hosts code or tickets, such as GitHub, GitLab or Shortcut,
  may be named in a document and in the code that reads that product (owner,
  2026-12-28). A text in `stages/` names none of them but GitHub. Another
  name reaches such a text only as a value that the program fills in, such as
  the host of the repository, because the text would otherwise be wrong for a
  repository on another product.
- No id of a real ticket.
- No product for asking the owner or showing a review. katai asks and shows
  on its own pages. Where a record has to speak of the tool that the first
  katai left, it says "the outside tool".
- No coding agent by name in a stage text, a rule file or a subagent's
  text. A coding agent is named in the adapter of that agent, in `doc/` and
  in the root `README.md`. A stage text speaks of what every agent has, and
  a template of a step is printed only for a session that has the
  capability it needs. The text on waiting for a subagent is the one
  exception: there are two of them, and a session gets the one that fits how
  its agent waits
  (`doc/adr/0003-katai-serves-two-agents-and-adapts-to-each.md`).
- No outside skill by name.
- The owner's own words may be quoted in a record, as "owner, <date>".

What holds for one owner in every repository belongs in that owner's own
configuration of the coding agent. What holds in one repository belongs in
that repository's instruction file.

## Changing katai

- A change opens its design with the end state: what the owner types and
  sees, what a session runs and receives, and what lies on disk.
- Before you name a thing in code, in a document or in a text that katai prints,
  look the word up in `doc/glossary.md`. The top of that file says which words it
  lists. A change that brings in such a word, or replaces one, edits the file in the
  same commit.
  Otherwise two words for one thing come back, and a reader looks for a difference
  that is not there
  ([0043](doc/adr/0043-a-glossary-defines-the-words-that-can-be-got-wrong.md)).
- Before you change a rule of the standards or an existing stage text, even
  where you change only words, read "Changing a rule" in `skills/README.md`.
  Otherwise one remark of the owner becomes a rule, and the next remark
  reverses it. A new text is no such change
  ([0038](doc/adr/0038-a-rule-of-katai-changes-on-two-cases-or-the-owners-request.md)).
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
  file. These copies depart from the rule "One home for a rule or a value"
  of `code.md` of the standards, because a reader should not have to parse
  a workflow to learn them. A change of a command or of the version edits
  both files (owner, 2026-12-10). CI runs clippy on Linux, macOS and
  Windows, so code that only another system compiles is linted only in CI.

  `cargo test` needs `gh` with a login for github.com and a network, because
  a test reads pull requests of katai's own repository (owner, 2026-12-28).
  That test departs from the rules "Each test has data of its own" and
  "A test works in a folder and on services of its own" of `tests.md` of the
  standards: it reads data that it did not create, on a service that was not
  started for it. It would otherwise have to open and merge a pull request
  in a real repository in each run, so it reads closed and merged ones that
  exist. Three tests of the linter depart from the first of the two rules too
  (owner, 2027-01-01). One reads `doc/stages.md` of this repository, because it compares the form of
  a plan there with the one in the code, so that the two stay equal. One looks
  up each title of a rule that a diagnostic cites in the file of
  `skills/katai-standards/` that holds the rule, for the same reason. The third
  runs the linter on the files of this repository, so that they break none of
  its rules. It fails for a file below a folder with an index, such as
  `crates/katai/`, that has no row there, also before `git add`. A test of
  anything else creates its data
  ([0013](doc/adr/0013-ci-builds-tests-and-releases-the-binary.md)).

- `cargo build --workspace --locked` builds every crate, and
  `cargo install --path crates/katai --locked` installs the binary from the
  worktree until a release brings it.
- A claim about a coding agent that a change rests on is verified by a run
  with the installed version, and the record names the run with its date
  and the agent's version.
- A stage text is written for a step of `doc/stages.md`. What the owner
  sees or answers in the first katai stays, unless a decision record drops
  it
  ([0014](doc/adr/0014-the-new-katai-is-built-beside-the-old-one.md)).
- The records of the first katai are inspiration and are not copied.
  `doc/adr/0016-the-records-of-the-first-katai.md` lists each. The work
  item that builds a stage writes a record from scratch for each subject
  of those records that concerns the stage and still applies, as far as no
  record of this branch decides it.
- Commit messages are one line: `type(scope): subject`, imperative and
  lowercase, with no body.
- A change reaches the branch through a pull request, which is merged by a
  fast-forward: the branch takes each commit of the pull request as it is,
  with no squash and no merge commit. Where the branch moved since the
  pull request was cut, the pull request is put on top of it first. GitHub
  has no button that does this, so the pull request is merged by a push of its
  last commit, and GitHub then shows it as merged. The repository's rules
  refuse a history that is not linear, a forced push and a commit without
  a signature. Each commit reaches the branch as it was written, so each one has the
  one-line form above.
- A state that only a mistake in katai's own code can bring about is a
  defect, and a defect ends in a panic (owner, 2026-12-26). The message of
  the panic is one sentence. It names the defect, or, where it is the
  message of an `expect` or an `unreachable!`, it says what the code relies
  on. A stage's definition that breaks a rule of the step engine is a
  defect, and so is a missing value that the code itself should have set.
  Give a defect no error type, no case of an error enum and no line for the
  owner. No caller can do anything about a defect, so such a type is code
  and tests that only a defect reaches. What an owner, a file, the network,
  the system or another program can bring about is no defect. It is an
  error value, and a command that it ends prints it as its reason: the one
  line `katai: <reason>`, or for a call of a step the text of the error. A
  panic there gives the owner nothing that says what to mend. A setting that
  no repository may give, such as `judge_model`, shows the line between the
  two. Where the text of a step asks for it, only the stage's code brought
  that about, so `format_missing_setting` in
  `crates/katai/src/steps.rs` panics with "a step asks for the setting
  `judge_model`, which no repository may give". Where an owner passes it to
  `katai settings set`, `parse_setting_assignments` in
  `crates/katai/src/stage_settings.rs` returns a `SettingAssignmentError`,
  and the command prints its line. The code departs from this rule in the
  places below, and each says why:
  - A write to standard output that fails, as on a pipe that its reader
    closed, comes from outside and ends in a panic. The standard print
    panics, and the command has no line of its own for it
    ([0004](doc/adr/0004-a-session-talks-to-the-program-by-the-command-katai.md)).
  - A read of git's output for which the system returns an error comes from
    outside and ends in a panic. `run_program` in
    `crates/katai/src/programs.rs` waits with `wait_with_output` of the
    standard library, which panics there, and a wait of katai's own would
    be more code for a failure that only a broken system brings about
    ([0002](doc/adr/0002-the-program-is-written-in-rust.md)).
  - A unit's folder on disk with the number `u32::MAX` comes from outside
    and ends in a panic. It leaves no number for the next unit, so
    `next_work_unit_number` in `crates/katai/src/read_model.rs` and
    `claim_work_unit_folder` in `crates/katai/src/files.rs` panic. They
    return no error for it, because the numbers start at 1 and no
    repository holds four billion units.
  - A new text of a settings file that does not read back is an error
    value, `RoundTripFailed` in `crates/katai/src/settings.rs`, although
    only a mistake in the code that wrote the text brings it about.
    `crates/katai/src/README.md` keeps that branch and gives the reason.
  - The error answer of the server, `ErrorResponse` in
    `crates/katai/src/server.rs`, has a case for the sentence of a defect. The
    session has to read that sentence, and it runs in another process than the
    panic.

  Alternatives and costs:
  [0010](doc/adr/0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md).

- A value that does not depend on case, such as a host name or an email
  address, is compared without case and stored in lower case. A value is
  brought into its stored form before it is stored. A folder's path is
  compared without case on every system, so two paths that differ only in
  case count as one folder. It is stored as it was given, because a system
  that tells two cases of a folder apart finds the folder only by the given
  spelling (owner, 2026-12-11). The comparison is that of the lower case
  that the standard library gives, with one exception to the rule: the
  small Greek sigma has a form of its own at the end of a word, and the
  two small forms count as two letters. A capital sigma (`\u{3a3}`) equals
  the final form (`\u{3c2}`) at the end of a word and the other form
  (`\u{3c3}`) elsewhere, so a path that ends in the capital and the same
  path with `\u{3c3}` at its end are two folders. katai has no code for
  this one letter (owner, 2026-12-26).
- A test of code that reads or writes files, or that talks to a service,
  runs against the real files in a temporary folder, or the real service,
  through the functions that a caller uses. Only a drawn test, which runs
  hundreds of cases, runs on values alone. This is stricter than the
  standards, which also let logic such as a parser have its cases at its own
  level, because the repository prefers tests with real files and real
  services. Where a behavior holds for a set of inputs, its test draws the
  inputs, and the cases that matter on their own are rows of one table
  (owner, 2026-12-11).
