---
name: plan
description: Open the plan stage of a unit -- create the tracker items that do not exist yet, write one plan per issue in the plans folder, write down the values asked once, and show all plans for one review. Invoked by the owner after the seed report; the invocation is the gate.
disable-model-invocation: true
argument-hint: "[unit slug, only when the plans folder holds more than one unit at this stage]"
allowed-tools: Bash(python3 "${CLAUDE_PLUGIN_ROOT}/scripts/repo_state.py")
---

!`python3 "${CLAUDE_PLUGIN_ROOT}/scripts/repo_state.py"`

# /kt:plan -- the plan stage

Load `kt:workflow` through the Skill tool first, and read its
`${CLAUDE_SKILL_DIR}/../workflow/branches-and-steps.md` and
`${CLAUDE_SKILL_DIR}/../workflow/names-and-facts.md`. This stage opens on
this invocation and only this invocation. It creates tracker items, writes
plans in the plans folder and writes down the values the owner answers
here. It changes no tracked file, creates no branch and makes no commit.

The argument, when the owner gave one, names the unit:

<unit>
$ARGUMENTS
</unit>

## Entry check

The script's output above, the plans folder it names and GitHub are the
state, read as `kt:workflow`, "What the stage printed", says. The
conversation is no source of state, so the stage runs the same in a cleared
session, from any checkout and from a linked worktree.

- A stop line of the script: stop and say what it printed.
- The unit is the one whose seed report or draft plans the script lists.
  With more than one unit at this stage, the argument names it; without an
  argument, ask the owner which.
- The seed report, `<unit>-seed.md` in the plans folder, is read whole. Its
  sections are the inputs here, and its Existing pieces section stands in
  for the seed conversation this session may not have had.
- Draft plans of the unit (`plan:` lines with its `Unit:` and
  `Status: draft`): the plans are written, and the stage resumes at the
  review. Read the owner's answer from the owner's review channel. An answer
  goes to step 7. A review that waits unanswered ends your turn. With no
  review sent, go to step 6.
- A plan with `Status: approved` for an issue of the unit is through this
  stage: say so and leave it out.
- No seed report and no draft plan of the unit: stop and say so.

## Step by step

1. Create the tracker item of every issue that has none, one at a time, in
   landing order.

   This is the tracker step of `kt:workflow`, "Handing a step to a skill".
   The skill that takes it gets, in words, the issue's title word for word
   from the seed report, its slug, the issue's paragraph, and the item of
   the issue it stacks on. Where no skill takes it, the tracker evidence
   decides, as `kt:workflow`, "The tracker", reads it:
   - GitHub issues: create the issue.

     ```
     gh issue create -t "<title>" -b "<paragraph>" [-m "<milestone title>"]
     ```

     The body is one paragraph in plain words: what the issue delivers and
     why, from the seed report's Brief and Issues sections, plus one line
     `Depends on #<n>` for a stacked issue. `-m` names the milestone the
     seed report says the unit serves.

   - Another tracker: make the item the way the instruction files or the
     seed report's Where say items are made here, a value asked once.
     Where neither says, or where the tracker evidence reads `unknown`, ask
     the owner how the item is made, because a GitHub issue there is a
     stray item, and write the answer as step 4 says.
   - No tracker: make no item. The plan is the item.

   An issue the seed report marks `existing` keeps its item, and this step
   makes nothing for it. An issue a redirect adds gets its item here too,
   with the title its plan gives. Note each item made. A branch name or a
   pull request title of the seed report that holds the item's key as a
   placeholder gets the key now, as `kt:workflow`, "Names", says.

2. Load `kt:standards` through the Skill tool, and read the rule files
   that its "What a stage reads" names for the plan stage. Then read the
   repository's rules for comments, code and tests at the places the seed
   report's Where names, and hold them against those files. A sentence
   there that conflicts with a rule file and does not name the rule, where
   a commit of the unit would meet the conflict, is a question to the
   owner, asked once, now: which rule wins there, and where the answer is
   kept. Propose the place where the repository already keeps its rules
   for the subject, and a sentence in the form of "Where a repository
   departs from a rule" in `kt:standards`. katai fixes no place, so the
   owner rules on the place in each case. Step 4 writes the answer.
3. Read `${CLAUDE_SKILL_DIR}/plan-shape.md`, and write one plan per
   issue, `<slug>-plan.md` in the folder of the `plans:` line, in that
   shape, with `Status: draft`. Create the folder when it is missing. The
   header lines are those of `kt:workflow`, "Plans", in its order:
   - `Item:` the item step 1 made; `existing` and the item, for an item the
     unit did not make; or `none`, where the plan is the item.
   - `Unit:`, `Branch:`, `Base:` and `PR title:` as the seed report fixed
     them.
   - `Lands on:` the base, then each release line that takes this issue: a
     line that the instruction files, the seed report's answers or a
     covering skill say takes every merge, and a line that takes a merge
     only when named, where the owner named it for this issue.
   - `Reviewer:` the person who is asked to review: the one the instruction
     files name, else the one the skill that covers pull requests names,
     else the seed report's answer, else the login the `approvals:` line
     counts most often. With none of these, or with the answer "nobody",
     the line is absent.
   - `Merge style:`, `Commit checks:` and `PR body:` the seed report's
     lines for the merge style, the checks each commit runs and the pull
     request body, without their sources. `PR body:` is absent where the
     body is empty. These lines are how the build and merge stages learn
     the facts of the local note, which only the seed reads.
   - `Invoked:` and `Steps:` the seed report's `invoked:` and `steps:`
     lines, without their sources.

4. Write each answer the owner gives in this stage to a value asked once,
   such as how items are made, into the local note as `kt:workflow`, "Where
   a fact goes", says, such as "`release-2.x` takes no merges." The seed
   wrote the answers of its challenge round already. An answer to a
   conflict with a rule of the standards, from step 2, goes where the owner
   ruled: into the local note at once, or, for a tracked file, as a
   Knowledge row of the unit's first plan, which a `docs` commit of the
   build lands.

   Where the seed report's first list of Proposed commits opens with the
   `chore` commit that adds `.katai/` to `.gitignore`, the unit's first plan
   carries it as its first commit. Its Knowledge row names the owner's
   answer in the local note as its evidence. The commit adds the line
   alone, so no sentence of the workflow reaches the tracked file.

   Where the seed report has an Orientation section, the unit's first plan
   lands it in the root instruction file through a `docs` commit, with one
   Knowledge row per fact and a Rationale row marked `proposal`, so that
   the owner can drop the commit at the review. The `docs` commit comes
   before the plan's other commits, and after the `.gitignore` commit where
   the plan has one.

   In the owner's own repository with no documentation structure, which is
   no root `AGENTS.md` or one whose headings on the `root AGENTS.md:` line
   hold no "Documentation strategy", and where no plan in the plans folder
   proposes one yet, the unit's first plan proposes the base structure: a
   root `AGENTS.md` with its "Documentation strategy", as the first `docs`
   commit of its Commits and a Rationale row marked `proposal`. The owner
   approves it with the plan, and the orientation lands in that file, in
   the same commit.

5. Check the plans. A why you cannot verify, or a function you cannot place
   under the comment rules, is a question to the owner, asked now; the
   answer goes into the plan. What the owner leaves unanswered is an open
   question of the plan-stage message.

   Read each plan as the executor would: for each commit, can each comment
   be composed from its specification alone, with every claim traceable to
   its evidence, and can each of its choices be defended from the Rationale
   alone? Each "no" is a gap in the Design, Rationale or Knowledge section,
   filled now. Then read the plans side by side: a decision two plans rest
   on is a row in both, worded the same; a stacked plan's `Base:` names the
   other plan's branch, and its commits assume only what the other plan's
   commits deliver.

   Run the step check on each plan, from the scripts folder whose absolute
   path the loaded `kt:standards` shows:

   ```
   python3 <standards scripts>/check_steps.py --plan <plans folder>/<slug>-plan.md
   ```

   Fix every finding in the sketches, the table of pieces and the Tests
   part, and run the check again until its last line reports 0 findings. A
   finding on a `kept beside` row is fixed by its ground or by another
   verdict.

   Then attack each plan, before the audits, because a finding of the
   attacker changes the design that they would check. The step check runs
   first, so that the attacker reads every ground the plan gives:

   ```
   kt:attack-plan <plans folder>/<slug>-plan.md
   ```

   The call holds the plan's path and no other word. Save the answer
   verbatim as `<slug>-plan-attack.md` in the plans folder. Close each
   finding in one of three ways: a change to the plan, a question to the
   owner, or a decline with the `path:line` in the tree that refutes the
   case. A row of the plan refutes no finding, because the plan's author
   wrote it, except an owner row in the owner's words that it quotes. A
   finding about an existing piece closes as rule 15 and the section "The
   pieces a change meets" of `code.md` say, and a piece that the plan keeps
   beside the new code after a finding goes to step 6 with the attacker's
   case. Append one line per finding to the file,
   `<plan line> | changed`, `<plan line> | question` or
   `<plan line> | declined: <reason>`. A decline without a line that
   refutes the case is no decline. The attack runs once per plan, and
   again after a redirect only when the redirect changes the Design, the
   Rationale or the Tests part. Run the step check again on each plan that
   the closures changed, and keep its last line of each plan for step 6.
   Then read every sketch whose style line says
   `bare`. Its `because:` line says why none of the function's lines makes
   the reader stop. When a sketch lacks that reason, write it if it holds
   for every line of the function. Otherwise sketch the notes or the
   walkthrough the function needs and change its style line.

   Then audit each plan against the standards for code and tests, one run
   per subject, before any code exists:

   ```
   kt:audit <plans folder>/<slug>-plan.md focus: code
   kt:audit <plans folder>/<slug>-plan.md focus: tests
   ```

   Each row is closed in one of three ways: a change to the plan, a
   Rationale row marked `proposal` that names the rule the plan departs
   from and why, so that the owner rules on it in step 6, or a decline with
   its reason. A row that a piece is left beside the new code is declined
   as rule 15 of `code.md` says. Keep the rows and how each was closed for step 6. The audits
   run once per plan and not again after a redirect, unless the redirect
   changes the Design or the Tests part.

6. Show all of the unit's draft plans for review in one message, in landing
   order, so that the owner sees a plan before the plan that stacks on it.
   Then end your turn.

   The body, per plan in landing order: one line saying what the issue
   delivers, one line with the last line of the plan's step check from step
   5, one line per finding of the plan's attack with how it was closed,
   except a finding that "Left beside the new code:" shows, one line per
   row of the plan's two audits that was declined, with the rule and the
   reason, then five labeled lists. "Left beside the new code:" and "Ends:"
   are built from the table that opens the plan's Design, and "Settled by
   you:" and "Proposed here:" from the plan's Rationale rows, every row in
   exactly one of them.
   - "Left beside the new code:" first. One line per `kept beside` row with
     its ground, per sharing put to the owner, per piece kept after a
     finding of the attack, with the attacker's case, and per rule, list
     of cases or order of calls that a sketch of the Design holds and that
     the tree or another sketch holds too. With none, it says
     "nothing" and gives the "Searched:" line and the number of pieces
     that the attacker listed.
   - "Ends:" one line per `ended`, `merged into`, `renamed to` or
     `moved to` row, with where its callers and tests go.
   - "Settled by you:" one line per owner row, the decision and the date,
     nothing else.
   - "Proposed here:" one line per proposal row, the decision, the
     alternative that lost and why, so the owner rules on it here and not
     at the code. A proposal row that adds a type, an interface or a memory
     layout also gets, under its line, a fenced block that shows a caller
     building one and reading a value from it in the language of the code,
     or a drawing of its bytes for a layout.
   - "Where:" one line each for `Item:`, `Lands on:`, `Reviewer:`, `Steps:`
     and the merge style, each with its source: a script line, an
     instruction file's `path:line`, or the covering skill.
     A wrong value meets the owner here, before any code. Below them, each
     sentence step 4 wrote, with where it went.

   A label with no rows is left out, except "Left beside the new code:".
   One decision per line, the decision before its reason. The approval
   settles the proposals as it settles the
   open questions.

7. The owner's answer is one of two.
   - An approval, also one that carries remarks ("Asking and reviews").
     Fold each remark into the plans it reaches, as the first of the three
     things in `kt:workflow`, "Lessons and rule changes", says. A remark
     that reopens the shape makes the answer a redirect, because the owner
     has not seen the tables that it changes. A remark about comments rewrites every sketch it
     concerns, as `plan-shape.md`, Design, says, and the step check of step
     5 runs again on the plans it changed. A
     remark that corrects a value which holds beyond this unit, such as the
     reviewer or a release line, also becomes a sentence as step 4 writes
     one, and so does a drop of the orientation commit, such as "The root
     `AGENTS.md` takes no orientation." The plans count as approved without
     a second review.
     Change each plan's `Status:` line from `draft` to `approved`, so that
     a cleared session reads them as approved, and delete the seed report.
     Then post the plan-stage message and wait. The build stage opens when
     the owner invokes `/kt:build`.
   - A reply that does not approve is a redirect, also when it only asks
     something back. Answer what it asks, and fold every point of it into
     the plans it reaches, as the remarks of an approval are folded. An
     issue it adds gets its item by step 1 and its
     plan by step 3. Run the step check of step 5 again on the plans it
     changed, and show all of the unit's plans for review again from step 6.
     Never start code on a plan the owner redirected.

The plan-stage message, posted on approval, goes to the conversation and is
exactly: one line per issue in landing order with its item (or "no item"),
its branch and its plan's path; one line naming who took the tracker step,
such as "tracker: <skill> <step>", "tracker: gh issue create" or "tracker:
none"; the owner's remarks quoted, if any, with how the plans now honor
them and the hits of each remark's search that the plans do not fix; the
sentences step 4 wrote, with where; the open questions the plans
recorded, each with the recommendation the approval has now settled; one
line saying the build waits for `/kt:build`.

Correct: the seed report names two issues, `cache-expiry` and
`cache-metrics`, which stacks on it. The repository's history shows GitHub
issues in use and no skill covers its tracker, so you create issue #41 with
the seed report's title, then issue #42 with `Depends on #41`. You load the
standards guide and its rule files, write both plans, check them, show both
in one review and end your turn. The owner approves with one remark about a
sketch; you rewrite that sketch, run the step check on that plan, set both
statuses to approved, delete the seed report, post the message and wait.

Incorrect: the owner approves the plans and you create the first branch
because the plans are approved. Or: you show each plan in its own review, so
the owner approves the metrics plan before seeing the cache plan it stacks
on. Or: the approval carries a remark, and you show the plans again and wait
for a second approval. Or: the owner's reply asks why a column is needed,
and you set the plans to approved because the reply sounds friendly. Or: you
shorten the item's title from the one the seed report fixed. Or: the history
shows another tracker's keys and no skill takes the step, and you create a
GitHub issue anyway. Or: the body says what each plan delivers and nothing
else, so the owner meets the planner's choices for the first time beside
the code.
