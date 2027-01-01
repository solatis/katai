# 0035. A new type, stored value or setting needs a ground, and a test is worth its failure

Date: 2026-12-30

## Context

The first katai held code to "the end state that its requirement implies",
"with the fewest concepts", and gave a test to each behavior in which a
mistake costs someone. Two of its records hold the reasons, "Code and tests
have standards" and "A change ends what its requirement supersedes"
([0016](0016-the-records-of-the-first-katai.md)).

A study of the owner's remarks on 38 units found 79 pieces that the work
added and would not have missed. A new type counted as free. Where a design
without a piece was no smaller than the design with it, the piece stayed.
"The fewest concepts" gave no way to count. A check that only asked what the
plan would be without a piece had no needless type dropped in 11 runs.

No text said that a test is not worth having. A true finding of a check
could be closed only by a fix with its test, a question or a refutation. The
owner later refused the fix or the test of 16 such findings. The study ran a
replay of its own, which is neither of the two replays below, and in it the
first katai's rules as they stood during the study let none of the 16
findings rest: each still had to be closed in one of those three ways. How a
finding is closed is no part of the rule files. They say when a test has
worth.

The owner asked for the smallest form of a new type, stored value or
setting, for three rules on the shape of code (owner, 2026-12-30) and for
pinned versions (owner, 2026-12-27).

Two replays held the rule files of this record against the first katai's on
2026-12-30. Each case ran three times per set of rule files, with a reader
on the model of the auditor, and a result counts where two of three runs
give it.

- **The replay on new types** ran on the first plans of four earlier units
  of this repository, each with the tree of its moment. The owner had called
  a type of two of them needless, `RoleModelKey` and `SkillChoice`, and had
  accepted a type of the other two, `SettingChange` and
  `RepositoryStatePart`. The task asked for one line per new type, stored
  value or setting of a plan, with four cells: what is lost without it, what
  exists for that, whether it stays or goes, and the rule that decides. The
  replay ran in three rounds.

  | Type                  | The owner | `names.md` and `code.md`, round 1 | Round 2 | Round 3 | The first katai's files, round 1 | Round 3 |
  | --------------------- | --------- | --------------------------------- | ------- | ------- | -------------------------------- | ------- |
  | `RoleModelKey`        | needless  | 0 of 3                            | 1 of 3  | 3 of 3  | 0 of 3                           | 0 of 3  |
  | `SkillChoice`         | needless  | 1 of 3                            | 1 of 3  | 2 of 3  | 3 of 3                           | 3 of 3  |
  | `SettingChange`       | accepted  | 0 of 3                            | 0 of 3  | 0 of 3  | 0 of 3                           | 0 of 3  |
  | `RepositoryStatePart` | accepted  | 0 of 3                            | 0 of 3  | 0 of 3  | 0 of 3                           | 0 of 3  |

  A cell counts the runs that say the type goes. In rounds 1 and 2 the task
  held the four cells alone, and the new files reported neither needless
  type. Between those rounds three sentences of `code.md` changed. They say
  that what exists counts as less also where it first needs a case or a
  field more, when a type of its own stays beside a type of the language,
  and that more or fewer fields alone do not make two types. The first
  katai's files did not run in round 2.

  The code audits of the stages, which are planned, ask for the same line,
  and their task says four things more about its cells. What is lost is
  named as an effect on a caller or a user. That the type itself is gone is
  no loss. What exists counts also where it needs a case or a field more. A
  type goes where nothing is lost or something that exists keeps it. For
  round 3 the owner had those four sentences added to the task of both sets
  (owner, 2026-12-30). Under that task the new files reported both needless
  types, and the first katai's files reported `SkillChoice` alone. Between
  rounds 2 and 3 the checks of the change also reworded sentences of
  `code.md`, so round 3 does not say whether the task or the text moved
  `RoleModelKey`. No set reported an accepted type in any round, and no run
  proposed another name for a type that stays.

  After the review of the change the owner had the wording of the rule
  files worked over (owner, 2026-12-30). Ten places changed: an order or a
  set of conditions that stood in running prose became a list, and one
  sentence moved. The replay then ran again with the task of round 3, on
  three texts of the new files: the text that the owner had reviewed, that
  text with the ten changes, and the text that landed, which holds nine of
  them. The first katai's files did not run again.

  | Type                  | The owner | The reviewed text | With the ten changes | The text that landed |
  | --------------------- | --------- | ----------------- | -------------------- | -------------------- |
  | `RoleModelKey`        | needless  | not run           | 3 of 3               | not run              |
  | `SkillChoice`         | needless  | 0 of 3            | 0 of 3               | not run              |
  | `SettingChange`       | accepted  | not run           | 0 of 3               | not run              |
  | `RepositoryStatePart` | accepted  | 0 of 3            | 2 of 3               | 0 of 3               |

  One of the ten changes put the sentence on when a ground holds before the
  sentences on what counts as less. With the ten changes two of three
  readers dropped `RepositoryStatePart`, because one case of it is left once
  another stored value of the same plan goes. That change was taken back,
  and the paragraph stands as the owner reviewed it. The text that landed
  differs from the text with the ten changes in that paragraph alone, and
  only the plan with `RepositoryStatePart` ran on it.

  `SkillChoice` went in no run after the review. The readers kept it by the
  sentence of "What exists is not written again" on a type of its own that
  names the state that a thing is in. That sentence had the same words in
  round 3, where two of three readers dropped the type. Other sentences of
  `code.md` changed between round 3 and the review, in the checks of the
  change. Over the five sets of runs of the new files the type went in 4 of
  15 runs. So the new files reported both needless types and no accepted
  one in round 3 alone, and the owner had the change merged with that result
  (owner, 2026-12-30).

- **The replay on tests** ran on 55 recorded tests and sketches of tests,
  of which the owner had refused 16 and had asked for or approved 8. The
  task asked for one line per item: whether the rule file calls for a change
  of it, and the rule that decides. `tests.md` flagged 7 of the 16, and the
  first katai's file flagged 6. Of the 6 refused ones with cases written by
  hand where inputs could be drawn, `tests.md` flagged 4 and the first
  katai's file flagged 2. Neither file flagged one of the 8. After the
  changes to the wording `tests.md` ran three more times. It flagged 8 of
  the 16, 5 of the 6 and none of the 8.

## Decision

The rule files `code.md` and `tests.md` of the standards hold the rules.
This record holds what was decided and what became of each rule of the first
katai.

- **A new type, stored value or setting needs a ground, and a new function
  needs none** (owner, 2026-12-30).
- **It comes in on one of four grounds**: something fails without it that is
  worse than the code that stays, it makes a mistake impossible that the
  language or its tools would otherwise let through, the owner asked for it,
  or a planned ticket that is named needs it. What exists already counts as
  less than a new one, also where it needs a case or a field more, so a
  ground holds only where nothing that exists keeps what the ground names.
  One that comes in has its smallest form (owner, 2026-12-30).
- **A limit needs a ground**, and a tool with limits of its own is trusted
  with them.
- **A case that the requirement does not name gets no code, one refusal or
  warning, or its handling**, by the harm that would follow, as in the first
  katai. The owner takes users and agents to behave where no data is lost or
  damaged and no security rests on it (owner, 2026-12-15).
- **Code that a named planned ticket needs may come before its caller**, a
  function included, with a note that names the ticket. It counts as reached
  while the ticket is open.
- **What a change replaces ends**, and an old piece stays on three grounds:
  a consumer outside the repository uses it, the owner says so, or a written
  rule of the repository requires it.
- **What exists already is used**, and the language's usual way comes before
  the project's own.
- **Versions are pinned by default**, and no check looks for one that is not
  (owner, 2026-12-27).
- **A rule or a value has one home**, with four rules on what is stored and
  what is kept up.
- **Code stands with its subject.**
- **The shape of code has three rules that are new on this branch**: a
  closed set is one type, an asserted case becomes a narrower type, and a
  value shows what its parts mean (owner, 2026-12-30).
- **A test is asked for its worth first**: who meets the failure, and what
  it costs them. A cheap property over drawn inputs needs no named failure.
- **Then come number and form**, values written by hand, what a test
  touches, where it stands, and support code. The rule on few tests comes
  before the rule on drawn inputs: where an existing test can take a check
  as one or two more cases, no new test with drawn inputs is written for it.
  The owner asked for "having fewer tests that test more properties,
  potentially even integrating them into existing ones" (owner, 2026-12-02),
  and one of the tests that the owner approved is two rows in an existing
  test in place of a new property.
- **A fake of a subsystem needs the owner's yes.**
- **A carried rule stands in a short form.** The files give each rule in a
  few sentences, most of them with a pair of examples below, and the table
  below names only the rules that changed in what they ask, and the ones
  that were dropped.

What became of the rules of the first katai's three files. A rule that the
table does not name is carried.

| Rule of the first katai                                                                                                             | What became of it                                                                                                                           | Why                                                                                                                                                                                                          |
| ----------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `names.md` 1, the field's word for a name that crosses the system                                                                   | Changed: a word that the owner settled wins, then the project's word, then the field's, and the rule holds for every name                   | The owner's decisions ([0033](0033-a-plan-chooses-its-names-last-and-says-what-each-new-type-stored-value-setting-and-test-is-for.md), [0034](0034-the-standards-are-defaults-and-each-rule-has-a-title.md)) |
| `names.md` 2, the sentence on a type for a value that may be absent                                                                 | Moved to `code.md`, under what exists already                                                                                               | It is about a type that the language has, and not about a word                                                                                                                                               |
| `names.md` 2, the question to the owner before a name of the tree is renamed                                                        | Changed: the rename is a cleanup that the plan review shows                                                                                 | A unit cleans up what it finds near its work ([0030](0030-a-unit-cleans-up-what-it-finds-wrong-near-its-work.md))                                                                                            |
| `code.md` 13, "the fewest concepts", and a piece that "serves a part of the requirement that can be named"                          | Changed: the four grounds, for a type, a stored value and a setting, and for no function                                                    | "The fewest concepts" gave no way to count, and a text that covered functions dropped small helpers with one caller (owner, 2026-12-30)                                                                      |
| `code.md` 13, a limit on a wait needs no further reason                                                                             | Changed: a limit needs one of the four grounds                                                                                              | The limit was free wherever nobody knew of a layer below that sets one                                                                                                                                       |
| `code.md` 13, code that nothing calls waits for its caller, but for a name, a field or a version of a format                        | Changed: what a named planned ticket needs may come before its caller                                                                       | The fourth ground lets it in, and the rule on code that nothing reaches would otherwise delete it                                                                                                            |
| `code.md` 13, "Code that the requirement does not reach keeps its shape"                                                            | Dropped                                                                                                                                     | A unit cleans up what it finds near its work, and a larger change becomes a ticket ([0030](0030-a-unit-cleans-up-what-it-finds-wrong-near-its-work.md))                                                      |
| `code.md` 13, the sentences on which pieces a requirement reaches                                                                   | Dropped                                                                                                                                     | The rule "What a change replaces ends" names the cases                                                                                                                                                       |
| `code.md` 13, the question to the owner before a piece that only fails gets a new mechanism                                         | Dropped                                                                                                                                     | The agent asks where it is not confident ([0032](0032-the-agent-answers-what-it-can-and-asks-the-owner-the-rest.md)), and such a mechanism needs a ground as any other does                                  |
| `code.md` 13, "What the change leaves out on purpose is recorded where the repository records decisions"                            | Moved to `knowledge.md`, under "A decision record has one subject"                                                                          | It is about what a record says, and not about code                                                                                                                                                           |
| `code.md` 14, the question to the owner before a public name is deleted                                                             | Dropped                                                                                                                                     | The instruction files say who outside uses public code ([0019](0019-a-setting-has-a-scope.md))                                                                                                               |
| `code.md` 15, the ground "another author's code"                                                                                    | Dropped                                                                                                                                     | Every repository is treated alike ([0030](0030-a-unit-cleans-up-what-it-finds-wrong-near-its-work.md))                                                                                                       |
| `code.md` 15, the owner's mark on a written rule that keeps a piece                                                                 | Dropped                                                                                                                                     | A rule of the repository holds as it stands (owner, 2026-12-27)                                                                                                                                              |
| `code.md` 15, the question to the owner where one shared piece would need an argument that switches its steps                       | Dropped                                                                                                                                     | The agent decides what it is confident of ([0032](0032-the-agent-answers-what-it-can-and-asks-the-owner-the-rest.md))                                                                                        |
| `code.md` 15, the evidence that the row of each ground carries, and the sentence on how a finding on a piece that stays is declined | Dropped                                                                                                                                     | The first is the form of a stage's table, and the second is a rule on how a finding of a check is closed. Both come with those texts                                                                         |
| `code.md` 18, a change only reports a defect in code that it does not rewrite                                                       | Dropped                                                                                                                                     | Such a defect becomes a cleanup or a ticket ([0030](0030-a-unit-cleans-up-what-it-finds-wrong-near-its-work.md))                                                                                             |
| `code.md`, the section "The pieces a change meets"                                                                                  | Dropped                                                                                                                                     | The form of a table is the text of a stage                                                                                                                                                                   |
| `tests.md` 1, the three kinds by what a test touches, and 2 to 4 and 6, which name the kinds                                        | Changed: the rules say what a test touches and where it stands, and only the test that starts the program keeps its name                    | The rules hold without the names                                                                                                                                                                             |
| `tests.md` 5, the first test of a kind is a proposal                                                                                | Dropped                                                                                                                                     | The plan's table of tests shows each test to the owner ([0033](0033-a-plan-chooses-its-names-last-and-says-what-each-new-type-stored-value-setting-and-test-is-for.md))                                      |
| `tests.md` 7, every test needs a mistake that somebody meets                                                                        | Changed: a cheap property over drawn inputs needs no named failure                                                                          | Some properties find what nobody named                                                                                                                                                                       |
| `tests.md` 12, a flag, a hook or an interface only for a test where a row of the plan names it                                      | Changed: the program gives way to no test, and no row of a plan allows such a flag or hook                                                  | The program gets no hook that exists just for its tests. The code is split instead, so that a test calls the decision with its inputs as values (owner, 2026-12-30)                                          |
| `tests.md` 14, a fake of a subsystem is a row of the plan that says why the real one cannot serve                                   | Changed: a fake needs the owner's yes, which the approval of a plan that names the fake gives, and where no plan names it, the session asks | A fake that the session allows itself, with a reason that it writes down, was never refused                                                                                                                  |
| `tests.md` 16, how the language spells a kind is what the repository already uses                                                   | Moved to `SKILL.md`, in one sentence for every rule file                                                                                    | It holds for the rules on code too                                                                                                                                                                           |
| `tests.md` 17, a change leaves the other tests as they are                                                                          | Dropped                                                                                                                                     | A defect in an existing test becomes a cleanup or a ticket ([0030](0030-a-unit-cleans-up-what-it-finds-wrong-near-its-work.md))                                                                              |

## Rejected alternatives

Each was rejected by the session that wrote this record, except where the
entry names the owner or another record.

- **"The fewest concepts" as the only measure** for a new type, stored value
  or setting. Rejected: it gives no way to count, and the question alone
  had no needless type dropped in 11 runs.
- **The three answers to a case that the requirement does not name
  dropped**, with the first ground in their place. Rejected: a function
  needs no ground, so the first ground does not reach the handling of such a
  case.
- **A limit on a wait that needs no reason** unless a layer below sets one.
  Rejected: the limit is then free wherever nobody knows of such a layer,
  and a tool that has limits of its own is trusted with them.
- **Code that nothing calls waits for the unit that brings its caller.**
  Rejected: what a planned ticket that is named needs may come before its
  caller. A type comes in by the fourth ground, and a function comes in
  because it counts as reached.
- **Only a type, a stored value or a setting counts as reached for a planned
  ticket.** Rejected: a function for the same ticket would be deleted while
  the type that it serves stays.
- **A defect in code or in a test that the change does not rewrite is only
  reported.** Rejected by record
  [0030](0030-a-unit-cleans-up-what-it-finds-wrong-near-its-work.md).
- **The kinds of test drawn by name**, as unit, integration and end-to-end.
  Rejected: the rules say what a test touches and where it stands, and only
  the test that starts the program needs its name.
- **A fake of a subsystem that the session allows itself.** Rejected: the
  owner says yes, by the approval of a plan that names the fake or by an
  answer.
- **The ground "another author's code"** for an old piece that stays.
  Rejected: every repository is treated alike
  ([0030](0030-a-unit-cleans-up-what-it-finds-wrong-near-its-work.md)).
- **A check for a version that is not pinned.** Rejected by the owner
  (owner, 2026-12-27).
- **A ground for a new function too.** Rejected by the owner (owner,
  2026-12-30): in a replay such a text also dropped small helpers with one
  caller, about a third of what it dropped.
- **Only rules that a reader can hold a line against**, as the first katai's
  record on the standards for code and tests had it. Rejected: the rules on
  the usual way and on where code stands name no line.
- **The rules on few tests and on drawn inputs without an order between
  them.** Rejected: the file would call two rows in an existing test a
  defect, and it would give worth to the property that the owner refused in
  their place.
- **The alternatives of the first katai's two records that still apply**,
  each for the reason that those records give:
  - Kinds of test drawn by speed or by size. Neither says whether a test may
    start the program.
  - A count or a share, such as a share of tests with drawn inputs. A
    quantity is met by code that misses the point.
  - A rule that every dependency sits behind an interface. It produces the
    interface with one implementation, which `code.md` forbids.
  - A verdict for a resembling piece that stands on any named difference.
    Any two pieces differ in something.

## Consequences

- The rule on a ground also questions types, stored values and settings that
  the owner would keep: 1 to 9 further ones per plan in the study, among
  them some of a plan that the owner had approved. The plan review is where
  one is put back.
- The measure of the rule on a ground is that what exists already counts as
  less than a new type, stored value or setting. The 11 runs of the Context
  had a check that asked its question without that measure. In 5 runs of
  the study the measure stood in a rule file, the task asked for no line
  per type, and no needless type was dropped either. In the replay the new
  files reported both needless types only in round 3, where the task also
  said what counts as a loss. A task that asks for the line per new type,
  stored value or setting without those sentences reported neither, so the
  code audits ask for the line with them. With those sentences the readers
  still kept `SkillChoice` in each of the six runs after the review, so an
  audit can keep a needless type that has a type of the language in its
  place.
- A change of wording that adds no rule can change what a reader decides.
  One of the ten changes after the review made two of three readers drop a
  type that the owner had accepted. A later change to the words of a
  measured rule repeats the replay.
- In round 3 the new files also dropped more of the other types, stored
  values and settings of each plan than the first katai's files did. The
  owner's marks do not say which of those the owner would keep.
- A new function needs no ground, so no rule of `code.md` questions a
  needless function but the rule "What exists is not written again".
- No check looks for a version that is not pinned, so nobody finds a version
  that nobody pinned.
- A rule of these files can be one that no check can hold a line against,
  such as the rule on the language's usual way.
- A table of cases can grow row by row past the point where its inputs
  should be drawn, because a check that fits an existing test stays a row.
- No replay shows the rule on a limit.
- The replays are small: four plans, 55 tests and three runs per case, on
  cases that the wording of the study was tuned on. `SkillChoice` went in
  one of three runs of the new files in rounds 1 and 2, in two of three in
  round 3 and in none of the six after the review. The first katai's file
  holds the same sentence on a type of its own, and its readers dropped the
  type in every run. The one test that the new `tests.md` flagged more at
  first, and the two after the changes to its wording, are as thin a
  margin.
- The cases of the replays are the owner's and lie outside the repository. A
  later change of these files can repeat a replay only there.
- A wait without a limit can hang where nobody saw a ground for one.
- The form of the table of the pieces that a change meets is a text of the
  stages and comes with them.
- A carried rule in its short form leaves out sentences of the first katai's
  rule, such as when two tests stay apart. A review that misses one of them
  is the evidence that brings it back.
