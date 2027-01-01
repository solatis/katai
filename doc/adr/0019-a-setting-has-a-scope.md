# 0019. A setting has a scope, and the narrowest scope that gives a value wins

Date: 2026-12-18

## Context

A setting is a value that the stages read and that someone had to give
once, such as the base branch or the merge style.

In the first katai a value of the repository was kept in the local note,
which only the seed read, or it was asked again and kept nowhere:

- The base was read from the local note by the seed only. It was asked 7
  times for units that are merged into one branch, and answered the same way 7
  times.
- The merge style was asked per work item, in two stages.
- Whether a CI checks pull requests was asked per work item and kept
  nowhere.
- Whether a met milestone is closed was asked per milestone in two stages
  and kept nowhere.
- A conflict between two rules, and who uses the code, were answered per
  unit, and the same answer was asked again in the next unit.
- The model of a role was asked by the first seed.

## Decision

- **A setting has a scope, and where two scopes give a value the narrower
  one wins**: the work item, then the unit, then the repository, then the
  owner (owner, 2026-12-18).
- **A value of the wrong type, or at a scope that the setting may not have,
  is an error that names the setting and the scope.** The value is checked
  before any lookup, and no wider scope is asked in its place.
- **Each scope has its place.** The owner's settings are in their
  settings file
  ([0007](0007-one-server-per-owner-is-started-by-the-owner.md)), the
  repository's in `.katai/config.yaml` of its main worktree, the unit's in
  `brief.md`, and the work item's in the header of its plan.
- **The settings file of a repository is YAML** (owner, 2026-12-20 for the
  folder and the worktree, 2026-12-24 for the name and the form):

  ```yaml
  # .katai/config.yaml in the main worktree
  base_branch: main
  merge_style: squash
  pull_request_reviewer: octocat
  ```

  - It holds every setting of the repository, also those that are free text,
    such as the reviewer. The table in the stages document lists the keys.
    They stand in no section, because the file holds one kind of thing.
  - A linked worktree reads the file of the main worktree, whatever branch
    that worktree is on, because a repository has one set of settings.
  - The settings belong to the path of the main worktree, so two clones of
    one repository each have their own: "I could have two checkouts of the
    same repo with different [katai] settings" (owner, 2026-12-25).
  - The file follows the rules that record
    [0007](0007-one-server-per-owner-is-started-by-the-owner.md) gives for the
    owner's file. An unknown key (owner, 2026-12-24) or an invalid value
    refuses the whole file, with an error that names the file and the line. A
    missing file, or a key without a value, gives no value.
  - The local note is prose for the agent, and the program looks nothing up
    in it.

- **`setup` hides the folder `.katai/` from git in the exclude file of the
  clone**, `.git/info/exclude`. Nothing of katai then shows in `git status` or
  reaches a repository that others share. Of the folder of that name in the
  first katai, which held its notes, the owner said: "exclude works best, but
  can ask the user to use .gitignore instead" (owner, 2026-11-30). The session
  that wrote this rule took that over for the settings file, and chose that
  `setup` asks nothing about it. The message of `setup` says what it did, and
  that a line in `.gitignore` or a checked-in settings file is there for the
  asking. Where the repository
  ignores the folder already, `setup` adds nothing. Where a file of the folder
  is checked in, it hides only the lock files, `.katai/*.lock`.
- **A file is read again at each lookup**, so an edit by hand holds at once
  (owner, 2026-12-24).
- **One command sets every setting**, `katai settings set <key>=<value>...`,
  and a session does not edit the file: "We need commands to edit the yaml
  file, but the agent edits the AGENTS.md itself" (owner, 2026-12-25). Each
  key belongs to one file: no setting may stand in both the owner's file and
  that of a repository.
  - A key is the path of the setting in its file, with a dot between the
    levels. A setting of the repository has one level, as `merge_style`, and
    a model has several, as `models.claude-code.judge.model`. A stage looks the
    same model up as `judge_model`, for the agent that runs it. One call takes
    several pairs, so that a model and its effort are written together
    (owner, 2026-12-25). One call may name settings of the owner and of the
    repository (owner, 2026-12-29).
  - The command finds every mistake before it writes a value, whether the mistake
    is in the call or in one of the two files. Where it finds one, it writes
    nothing: "the benefit of batching writes is that they're atomic, together"
    (owner, 2026-12-25). To do so, katai works out the new text of both files
    before it writes one. The command reports a mistake in the call before it
    looks for a server or a repository.
  - The two files are then written one after the other, the owner's first. Where
    the system refuses the second write, as for a full disk or a folder without
    the permission to write, the first file keeps its new values. The owner accepts this for the
    full disk: "the full disk exception is exceptional enough to not be an
    issue, it's mostly about 'expected' exceptions, like invalid config options
    provided etc that all-or-nothing is important" (owner, 2026-12-29). The
    session that planned the command counts a missing permission as the same
    kind of failure. katai takes nothing back, because that would be one more
    write on a system that just refused one. The same call can be sent again
    once the cause is gone.
  - A call that names a model without an effort removes the effort of that role
    from the file, and prints that it did (owner, 2026-12-29). The effort was
    chosen for another model. This also holds where the file already has the
    model that the call names, so the result of a call that names a model does
    not depend on what the file held.
  - A call that names only an effort keeps the model of the file, and is refused
    where the file has none.
  - A call that names only models runs in every folder. The command looks for a
    repository only where the call names a setting of one.
  - The command writes the owner's settings file that its own options name,
    because a step reads the models from the file that the options of the step
    name.
  - The command takes no key of the section `server`. A setting is a value that
    the stages read, and no stage reads these keys.
  - It replaces the value that is there and prints the old one beside the
    new one (owner, 2026-12-25). A change from a page is refused where the
    file no longer has the value that the page showed
    ([0007](0007-one-server-per-owner-is-started-by-the-owner.md)). The command
    has no such check. The owner just gave the new value, or the agent found it for
    a setting that had none. Where the value of an agent replaced one that another
    session recorded meanwhile, the session tells the owner both and asks which one
    holds.
  - The file is changed under its lock and written whole
    ([0025](0025-a-file-is-written-whole-and-changed-under-a-lock.md)), and
    keeps its comments and each line that did not change.
  - The command goes through the server, as every other command does. The
    sandbox of an agent can keep a command from writing outside its folder,
    such as from a linked worktree into the main worktree. The half of the
    command that runs in the session finds the main worktree, because the
    server runs no `git`
    ([0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)).
- **Each stage declares the typed settings that it reads.** A typed
  setting has a type for its value, such as a branch or one of a list of
  words, which the table of the stages document gives. `start` checks
  those that are settled at `setup`, and runs the stage `setup` first where
  one of them is missing at every scope.
- **A setting that a step finds it needs in the middle of a stage is settled
  at that step**, with the shared template `missing-setting`. The agent takes a
  value that it is confident of and tells the owner, and otherwise asks the owner
  ([0032](0032-the-agent-answers-what-it-can-and-asks-the-owner-the-rest.md)).
  `start` does not check such a setting. The step prints this template in place
  of its own text, because its own text can hold the value. The step's only
  transition then leads back to the step. Once the setting is recorded, that call
  prints the step with its own text.
- **The answer to a missing setting is kept for the repository**, also where
  it names the skill that does a step in katai's place, such as the merge
  (owner, 2026-12-25, "Always the repository"), so no later unit asks again.
  A model is kept in the owner's file. A question about one unit, such as its base branch or which of two
  skills the owner's words name, is no missing setting, and its answer holds
  for that unit.
- **The merge style, who checks a pull request, where the tickets are and
  whether a met milestone is closed are settings of the repository.** No
  step asks for one of them per work item.
- **The base is a setting of the repository** that a unit or a work item
  may give a value of its own, and every stage that needs it reads it.
- **A unit merges into one branch, its base** (owner, 2026-12-24). A
  cherry-pick to another branch is an instruction of the owner to the agent,
  which katai neither keeps nor checks.
- **The model of each role of a subagent, with its optional effort, is a
  setting of the owner**, and only `setup` asks for it (owner, 2026-12-27).
- **Who outside the repository uses its public code is no setting.** Where it
  matters, the repository's own instruction files for agents say it (owner,
  2026-12-27).
- **No setting says which rule wins where a rule of the repository and one of
  katai's standards differ.** The repository's rule always does: "If a
  project's explicit rules conflict with katai's default rules, the project
  rules win" (owner, 2026-12-27). A rule of the repository is one that a
  document of the repository states for those who change it, such as an
  instruction file, the README of a folder or a contributing guide. The
  session that wrote this down chose it, because the owner's words are "a
  project's explicit rules", and a repository may keep its rules in a
  contributing guide. What the code of a repository merely
  does is no rule, unless a default itself says that the project's convention
  holds. The instructions that the owner gave their agent for every
  repository stand between the two: they win over a default of katai, and a
  rule of the repository wins over them. The owner did not decide this place.
  The session that wrote it down chose it, because a rule of the repository
  also binds the others who work there. The local note of a repository stands
  where the owner's own instructions stand, because it binds only the owner's
  sessions. It wins over a default and gives way to a rule of the repository.
  Where the note and those instructions differ, the note holds, because it
  was written for the one repository, as the narrowest scope wins for a
  setting. The session that wrote this down chose that place and that order
  too.
- The table of the settings, with the type, the scopes, where each is
  settled and who reads it, is in the stages document
  ([stages.md](../stages.md), "Settings").

## Rejected alternatives

- **A value asked at the step that needs it and kept nowhere**, as the
  first katai asked for the merge style, the CI and the milestone.
  Rejected by the owner with the design of the stages (owner, 2026-12-18):
  the same question came back in each work item and in each unit.
- **A question whether the answer to a missing setting is for this unit or for
  all.** Rejected by the owner (owner, 2026-12-25): naming a skill in the
  words that start a unit already covers a single unit, and the question would
  be one more thing to answer.
- **One rule for a missing setting and for a question about one unit.**
  Rejected by the session that planned the text: the base that the owner names
  for one unit would become the base of every later one.
- **A step that goes on in the same text once the owner answered.** Rejected
  by the session that planned the text: the program wrote the text before the
  answer, so the text cannot hold the value, such as the name of a skill. To
  run the session's last command again for a new text does not work either:
  where that command was the `start` that made the unit, it would make a
  second unit.
- **The local note as the one home of a repository's values**, read by the
  seed only, with the plans carrying its facts to the later stages.
  Rejected by the owner with the design (owner, 2026-12-18): the base was
  asked 7 times and answered the same way each time.
- **The settings of a repository in the data folder**, beside the local note
  in the folder that katai keeps there for each repository. Rejected by the
  owner (owner, 2026-12-20). A file in the worktree can be checked in, so
  that everyone who clones the repository has its settings, and it is easy to
  find and edit, because it lies beside the code that it is about.
- **`.katai/settings.yaml`, or a file in JSON.** Rejected by the owner (owner,
  2026-12-24). The first would be a second name for a settings file of katai,
  and JSON holds no comments.
- **The settings of a repository kept by its identity on its host.** Rejected
  by the owner (owner, 2026-12-25): two clones of one repository would share
  one set.
- **An edit of the settings file by the session.** Rejected by the owner
  (owner, 2026-12-25): katai would find a mistake only at the next read of
  the file.
- **A command of its own for the models**, `katai models set`, beside
  `katai settings set` for the repository. Rejected by the owner (owner,
  2026-12-25): two commands would both check and write a setting.
- **One key and one value per call**, as git has it. Rejected by the owner
  (owner, 2026-12-25): a model and its effort would take two writes.
- **The right values of a call written and the wrong ones reported.**
  Rejected by the owner (owner, 2026-12-25): the session would have to find
  out which half was written.
- **A refusal of a call that names settings of both files.** Rejected by the
  owner: "Write both files, one after the other" (owner, 2026-12-29).
- **The old effort kept beside a new model.** Rejected by the owner (owner,
  2026-12-29): the file would hold a pair that nobody chose.
- **A refusal of a call that names a model and no effort, where the file has an
  effort for that role.** Rejected by the owner (owner, 2026-12-29): only an edit
  by hand could then remove an effort.
- **A route of the server per file.** Rejected by the session that planned the
  command: it would send two requests, and a mistake in the second would come
  after the first write.
- **The settings file that the server read at its start as the one to write.**
  Rejected by the session that planned the command. The option `--config` of a
  command can name another file than the server read. The model would then land in
  a file that the steps with that option do not read, and the command would
  report success.
- **A refusal where the setting already has a value**, with an option to go on
  all the same. Rejected by the owner (owner, 2026-12-25). Where two sessions
  ask for one missing setting and get different answers, the later answer
  wins and nothing is refused.
- **A refusal only where an agent chose the new value and one stands already.**
  Rejected by the session that planned record
  [0032](0032-the-agent-answers-what-it-can-and-asks-the-owner-the-rest.md): the
  command would have to be told who chose the value, for two sessions that
  settle one setting within seconds of each other.
- **A command that writes the settings file itself.** It would need no running
  server. Rejected by the session that planned the command: the write fails
  in the sandbox of an agent that allows no write outside its folder.
- **The model of a role asked by the first seed.** Rejected by the owner
  with the design (owner, 2026-12-18): it is a fact about them.
- **The model of a role asked by the installer too.** The first stage would
  start without that question. Rejected by the owner (owner, 2026-12-27):
  `setup` already asks for every other setting that a stage needs at its start.
- **A question per conflict between a rule of the repository and one of
  katai's**, with the answers kept in a setting of the repository. Rejected by
  the owner (owner, 2026-12-27): a rule of katai is a default, so there is
  nothing to ask.
- **A setting `public_api_consumers`, which says who outside the repository
  uses each public piece of the code.** Rejected by the owner (owner,
  2026-12-27): it "adds very little value", because what matters about how a
  codebase is used "can be assumed to be in the project's own agent docs
  somewhere".
- **A setting that lists the release lines, which are further branches such
  as `3.14.x`.** Every work item would be merged into each of them, or a rule per
  line would say which ones do. Rejected by the owner (owner, 2026-12-24): a
  cherry-pick is outside the scope of katai for now. The owner gives up the
  decision of 2026-12-20 that katai also backports a pull request that was
  merged outside the stages.
- **An invalid value that is passed over for a wider scope.** Rejected by the
  session that wrote this record: a stage would run on a value that the owner
  did not mean.
- **A check of the value in the lookup.** Rejected by the session that wrote
  this record: an invalid value would show only for the settings that a stage
  happens to read, and the place that hands the value in still knows the file
  and the line.
- **Only an instruction file states a rule of the repository.** Rejected by
  the session that wrote this record: the rules of a repository that has no
  such file would lose against a default.
- **Any text of the repository states a rule, a comment in the code
  included.** Rejected by the session that wrote this record: a session
  would have to search every file for rules.

## Consequences

- An answer to a missing setting that the owner meant for one unit holds for
  the later ones too, until it is set again.
- A missing setting costs the session one more call, and each step that can
  ask for one declares the transition back to itself.
- No command takes a key out of a file or adds a paragraph to a text, and a
  wrong setting is taken out by hand. The first stage that needs one of these two
  commands adds it. The effort of a role is an exception already, because a new
  model without an effort removes it.
- A call that sets the same model again without an effort drops an effort that
  somebody set after the first call. The output names it.
- After a second write that the system refused, the error names the file that
  failed and does not say that the other one was written.
- A call for both files is refused where the two paths lead to one file, as
  where the environment variable `KATAI_CONFIG`, which names the owner's settings
  file, names that of a repository. No such call
  could succeed, because a file with keys of both kinds is a mistake for either
  reader.
- A path to the owner's settings file that is no UTF-8 text fails every call of
  the command, because the request carries the path as text.
- A set of a setting that holds prose replaces the whole text. The command
  prints the old value, so a session can put a lost part back. It prints the
  value in quotes with escapes, so the session writes a line feed where `\n`
  stands. Where the answer of the command never arrives, the old text is lost.
- A key whose level holds a dot itself would need quotes. No setting of katai
  has such a level.
- A command that ran into the time limit of its request reports a failure,
  and the server may still write its values.
- A set writes no event, so nobody can see later which session set a value.
  Nothing reads such an event, and an edit by hand would have none.
- The command changes only a file that reads without an error. A file with an
  unknown key or an invalid value is repaired by hand first, also where the
  call would replace that value.
- An owner who wants to check in the settings file of a repository whose folder
  `setup` hid has to say so, or to add it with `git add --force`.
- A comment on a line of its own between a key and its value goes with the
  old value.
- After a set, only the account that runs the server can read the file on Linux
  and macOS, as every file that katai writes. Another account that shares
  the worktree cannot.
- An edit of the file on a branch holds once the main worktree has it.
- An editor that writes a settings file in place, and not by a rename, can be
  read half-way. That lookup misses values or fails, and the next one reads
  the whole file.
- An older katai refuses a file that has a key of a newer one.
- A repository made with `git init --separate-git-dir` has its git folder
  outside the main worktree, as at `/store/.git`. Asked from a linked
  worktree, git then takes `/store` for the main worktree
  ([0023](0023-a-repository-is-known-by-the-folder-of-its-main-worktree.md)),
  so a session in that worktree does not find the settings of the main
  worktree. A set from there writes `/store/.katai/config.yaml`, and that
  worktree finds this file from then on, while the main worktree does not.
- The local note stays where record
  [0014](0014-the-new-katai-is-built-beside-the-old-one.md) has it, in the
  repository's folder of the data folder.
- A stage reads only the settings that it declared, and those include the
  ones that a step of it settles. A setting that is not settled at `setup` is
  settled at the step that needs it, so the owner can meet such a question in
  the middle of a stage.
- Release lines may come back as a feature of their own: "This could be
  considered in the future" (owner, 2026-12-24).
- Where a default says that the project's convention holds, a session has to
  tell a convention, which the project follows throughout, from a few cases
  that happen to agree.
