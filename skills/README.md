# The rules for writing a skill, a subagent or a rule, and for changing a rule

## Writing a skill that the owner types

- Keep `disable-model-invocation: true` in `SKILL.md` and
  `allow_implicit_invocation: false` in `agents/openai.yaml` together. Each
  agent reads one of the two files for this. Where one of them is missing, the
  model of one agent can open the skill by itself, and a stage starts that the
  owner did not ask for. The test in `crates/katai/src/agent_files/tests.rs`
  compares the two with its list `typed_skills`, so add a new skill to that list.
  A skill that a model may load has neither. Alternatives and costs:
  [0012](../doc/adr/0012-katai-installs-itself-into-each-agent-from-its-binary.md).
- Add each file of a skill to `SKILL_FILES` in
  `crates/katai/src/agent_files.rs`, also a file of a skill that a model may
  load. Otherwise it is not installed. A test fails for a file that the list
  lacks.
- Let a skill that the owner types run one command, and say nothing in it about
  what the stage does. The stage prints that, and a second copy would go stale.

## Writing the text of a subagent

- Name no stage, no step and no coding agent in the text. An install writes the
  same text into each agent, and the task that a session gives the subagent names
  the work. A text that names a stage would be wrong for the next stage that
  starts the subagent. Alternatives and costs:
  [0039](../doc/adr/0039-a-reader-is-a-subagent-with-one-stance.md).
- Say in each text of a subagent that reads that it changes no file. It has a
  shell in every agent, so nothing else keeps it from changing one. Alternatives
  and costs:
  [0039](../doc/adr/0039-a-reader-is-a-subagent-with-one-stance.md).

## Writing a rule file

- Give each rule of a rule file a short title and no number. A repository
  cites the title where it departs from the rule, and a number changes its
  meaning when a rule is added before it. A rule file cites another rule by
  its title too. Keep a cited title on one line, because a search by lines
  finds no title that breaks at a line end. Alternatives and costs:
  [0034](../doc/adr/0034-the-standards-are-defaults-and-each-rule-has-a-title.md).
- Write an example as a pair from a general domain, such as orders, invoices
  or uploads. One half keeps the rule and the other breaks it. Where a rule
  can be overdone, show that direction too. Name nothing of katai in an
  example, no coding agent and no outside skill. A session that reads an
  example from katai's own code copies it into work that has nothing to do
  with katai. Where a pair takes too much room, one sentence sketches the two
  situations. Alternatives and costs:
  [0034](../doc/adr/0034-the-standards-are-defaults-and-each-rule-has-a-title.md).
- Name in `katai-standards/SKILL.md` only the rule files that exist. A
  session opens what that file names, and a file that is only planned is not
  there to open. Alternatives and costs:
  [0034](../doc/adr/0034-the-standards-are-defaults-and-each-rule-has-a-title.md).
- How a sentence reads stands in full in `katai-standards/documents.md` and
  in short in `katai-standards/comments.md`. Change both together. This
  departs from the rule "One home for a rule or a value" of `code.md` of the
  standards, because a session that writes only code does not open
  `documents.md`.

## Changing a rule

Read this before you change a rule of the standards or an existing stage text
of katai. Otherwise one remark of the owner becomes a rule, and the next remark
reverses it. This part holds for a session of a unit and for one that the
owner starts with words of their own. It holds also where the owner asks for
the change, because it shows them what the change costs.

Three changes need less:

- A new rule file or a new stage text is no change of a rule.
- A sentence that is false is corrected at first sight, where the rule asks
  for the same afterwards. Do only step 7 for it.
- A rule that is only put in other words, and asks for the same afterwards,
  needs steps 4, 6 and 7. Other words can change what a reader does, also
  where nobody meant them to.

Go through these steps in order.

1. **Two cases, or the owner's request.** Quote each remark with its date and
   the kind of place that it was about, such as above a function or in a
   test. The change reaches the rules for that kind of place alone. It needs
   one of these:
   - Remarks from two reviews on the same kind of place. Several marks in one
     review are one case, unless the owner's words say that the defect
     recurs.
   - The owner's request. A ticket that the owner approved is one.
   - Several written departures from one rule, or one departure that
     ordinary, good code needs. The change then makes the rule less strict
     and removes the departures that it no longer needs.

   Where none of the three holds, repair the place, change no rule, say that
   one remark is one case, and stop here.

2. **What failed.** Decide which of these it is:
   - No rule covers the case, a rule is unclear, or a rule asks for the wrong
     thing. The next steps change that rule.
   - A clear rule was not applied. Its text stays, and the next steps change
     the step that should have applied it, or the question that a step gives
     to a reading subagent.
3. **The opposite complaint.** Before you write a sentence, search for a
   remark that asks for the opposite, such as "this step should have asked me"
   where the cases say "do not ask me this". Use two or three wordings, and
   search:
   - The owner's replies to reviews, of katai's own repository and of each
     repository from which a case comes. They are on the owner's machine.
     Until the stages ask on the web, they lie where the session showed the
     reviews.
   - The lessons of the same repositories, on the owner's machine too.
   - The decision records.

   Quote what you find. Say why the new sentence does not bring that
   complaint back, or name the trade. Where you cannot read the replies, say
   that you searched only the records.

4. **The new sentence.** Show each sentence before and after, with its file.
   Write the new one about a kind of thing and its place, such as "a fact
   that a caller needs stands above the function". Give a number only with its
   reason. Take out each sentence that the new one contradicts or makes
   needless, and change no other.
5. **Its examples.** Write them as pairs, in both directions where the rule
   can be overdone. A rule file follows "Writing a rule file" above, and a
   stage text follows `stages/test/README.md`, which says how the text of any
   stage is written. Use none of the cases as an example, because a session
   then applies the rule only to what looks like that case.
6. **A replay.** Take saved cases, which are pieces from earlier reviews with
   the owner's verdict, some refused and some accepted. Write down what passes
   before the first run. Give the cases to fresh readers or writers that do
   not know the verdicts, once with the old text and once with the new one.
   Where no saved case exists, say so.
7. **The copies.** Search the rule files, the stage texts, the instruction
   files and `doc/` for the old words and for the old title, and change each
   place in the same commit. Change a title only where it is false, because
   nobody can search the repositories of others for it. These places are
   known to restate a rule without its title, and the search may find more:

   | The rule                                                                     | Where it is restated                                                                                                    |
   | ---------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------- |
   | which rule wins, of `SKILL.md`                                               | `doc/stages.md`, the bullets below the steps of the plan                                                                |
   | "How a name is chosen" of `names.md`                                         | `doc/stages.md`, the step `names` of the plan                                                                           |
   | "A test uses the real files and services" of `tests.md`                      | `doc/stages.md`, the step `implement` of the build                                                                      |
   | "A behavior is tested through what its caller uses" of `tests.md`            | the root `AGENTS.md`, the sentence on tests with real files                                                             |
   | "A comment states only what is known" of `comments.md`                       | `doc/stages.md`, the step `implement` of the build and the table of questions                                           |
   | how a sentence reads, of `documents.md`                                      | `comments.md`, "A comment is in plain words"                                                                            |
   | "A thing is described before its name is used" of `documents.md`             | `stages/shared/rules/owner-message.md`                                                                                  |
   | the places and the index, of `knowledge.md`                                  | the root `AGENTS.md`, "Where each kind of knowledge lives", and the steps of `doc/stages.md` that read or keep an index |
   | the form and the rewriting of a record, of `knowledge.md` and `documents.md` | `doc/adr/AGENTS.md`                                                                                                     |
   | when a session asks the owner, of `stages/shared/rules/asking.md`            | `stages/shared/frame.md`                                                                                                |

8. **The record.** Change the decision record of the rule in the same commit.
   Where the change brings back an alternative that the record rejects,
   answer the reason that sank it. The owner's words stand in a record as
   "owner, <date>". Name the code and the repository of a case in no commit.

Show the owner the results of the steps from 1 to 6 that you did, under
those titles. A session of a unit shows them with the review of its change,
and any other session shows them before it commits. Alternatives and costs:
[0038](../doc/adr/0038-a-rule-of-katai-changes-on-two-cases-or-the-owners-request.md).
