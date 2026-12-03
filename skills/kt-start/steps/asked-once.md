## The values asked once

The values of a repository that every unit rests on are asked once and
written into the local note, `<main checkout>/.katai/AGENTS.md`, which the
frame describes. The project seed puts them to the owner before the
repository's first unit. Only a unit raises two of them, and the project
seed does not ask those: who outside the repository uses its code, and a
step skill of the unit that differs from the note's. A unit's seed asks a
value of the list only where nothing else gives it: no instruction file, no
sentence of the local note, no skill whose description covers the value's
step and no plan in flight. The values that the step script read must also
leave it open. A `release candidates:` value, for example, names a branch
but does not say whether it takes merges. Where those values show
history's answer, it is the recommendation. The step skills depart from
the rule that a covering skill gives a value: their item below says when
they are asked. "Where the answers go" says where each answer is written,
so that no later unit asks it again.

- The base, where the instruction files name none. The recommendation is
  the branch the `base:` value names.
- The merge style, where neither the instruction files nor the skill the
  owner invoked name one. The choices are squash, fast-forward and merge
  commit, in that order. The `merge:` line counts the styles by which the
  merged pull requests landed, and the recommendation is the style it
  counts most, and there is none where it counts no pull request. A unit's
  seed asks it only where the `merge style:` value, which names the style
  that more than half of those pull requests show, reads `unknown`.
- The merge rule, the conditions under which a pull request lands, which
  the report's Where gives as its `merge when:` line. The rule always holds
  `host rule`, which the owner cannot drop, and the choices add any of
  `checks passed`, `approved`, `approved by reviewer` and
  `threads resolved`. `host rule` is what GitHub's protection of the base
  requires, by its classic protection rules and its rulesets.
  `checks passed` asks for every check on the head to pass. `approved` asks
  for an approval of the head by anyone. `approved by reviewer` asks for
  one by the reviewer that the plan's `Reviewer:` line names, from the
  reviewer value below. `threads resolved` asks that no review thread is
  open that a person other than the signed-in user started, bots left out.
  The question shows the `host rule:` value, the line of what the host
  already requires on the base. The recommendation is `host rule`, and
  `checks passed` where the `ci:` value shows CI. It holds `checks passed`
  also where the host requires checks, because the host requires only the
  checks that its rules name, or none by name, and `checks passed` asks for
  every check on the head.
- Each release candidate that the instruction files and the covering skills
  do not name. One question per candidate, with three choices in this
  order: "takes every merge", "only when named at the plan review" and
  "never". History's answer comes from the candidate's count and its last
  date in the `release candidates:` value.
- The checks each commit runs, where the instruction files name no command.
  The recommendation is what CI runs, as the files of the `ci:` value shows.
- The reviewer, where neither the instruction files nor the skill that
  covers pull requests names one and the `approvals:` value shows approvers.
  The recommendation is the most frequent approver, and "nobody" is a
  choice. Where the value shows no approver, there is no reviewer and nothing
  is asked.
- How items are made, where `item keys:` shows another tracker's keys and
  no skill covers that tracker. The choices are "the owner makes each item
  and gives its key at the plan stage" and "no item, the plan is the item",
  and the recommendation follows the counts in the `item keys:` value.
- The forms of names, where only the `recent:` values give them ("Names"). The choices are the form that history shows and
  the default form.
- The pull request body, where no source of the list in "Branches and
  commits" names one. The choices are an empty body
  and, where the repository has one, its pull-request template.
- Where `kt-start-next` finds candidates, where the instruction files do
  not say it. The choices are katai's default, which is the goals of the
  open milestone or else the open items of the tracker, and a source the
  owner names, such as a file.
- Whether `.katai/` goes into the tracked `.gitignore`, where the local
  note does not say it. The local exclude line
  hides `.katai/` from git in this clone only, and a line in the tracked
  `.gitignore` hides it in every clone. The choices are "keep the local
  exclude line" and "add `.katai/` to `.gitignore` in the next unit's first
  pull request".
- Which skill takes each step, one question per step whose candidates go
  beyond katai's default ("Handing a step to a skill"). A
  candidate is a skill whose description covers that step for what the
  repository uses, as the values the step script read show it. A skill whose
  description runs a whole way of working end to end is offered for no step,
  because the owner invokes such a skill by words for one unit. The question
  names each candidate as the skill listing names it, and "no skill" is a
  choice.
- A step skill of the unit that differs from the note's, because the owner
  invoked a skill that covers the step, or because the session's listing
  does not hold the note's skill. The question says what the note records,
  what this unit uses and why, and asks whether the note changes. The
  choices are "keep the note" and "record `<skill>` for this step". The
  unit's `steps:` line carries this unit's skill either way.
- Who outside the repository uses its code, where a row would end or keep
  a public piece and neither the instruction files nor the tree say. The
  choices are "nothing outside uses it", "these surfaces", each named, and
  "every public name".
- Any other value a later step needs that nothing gives.

In `kt-start-next`, the step that finds candidates may have asked the order of
the milestones already. That answer is carried into the report like the others
and is not asked again.
