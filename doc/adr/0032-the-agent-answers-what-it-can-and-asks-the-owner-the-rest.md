# 0032. The agent answers what it can and asks the owner the rest

Date: 2026-12-29

## Context

The texts of the stages had the session ask the owner about each choice that no
source settles, and about each choice that is expensive to undo. The session
often knew the answer from the code, and the owner answered it all the same. A
setting without a value was a question to the owner too, also where the
repository showed the value.

The owner asked for another split: "a general rule in how agents interact with
katai. Agents are arbiters in a way, and can decide to ask the user for
clarifications or can just do the heavy lifting themselves. We assume the agent
is capable" (owner, 2026-12-29). On what the owner still
learns of it, the owner said: "It
should always report to the user the answers it gave, though." (owner,
2026-12-29).

## Decision

- **Where the work needs an answer, the agent first looks for it. It answers
  what it is confident of and asks the owner the rest** (owner, 2026-12-29). It
  recommends an answer where it has one.
- **An agent is confident where what it read or ran supports one answer and it
  could defend that answer to the owner.** A preference alone is no confidence.
  Without this meaning, the word would let a session decide by taste.
- **A confident agent also decides a choice that is expensive to undo**, such as
  a public name, a format or the layout of files: "No, it decides those too"
  (owner, 2026-12-29).
- **The agent always reports the answers that it gave** (owner, 2026-12-29),
  each with its reason, in its next message to the owner. Two kinds are reported
  at once:
  - A setting, before the command that records it. It holds for every later unit,
    and nothing else shows that an agent chose it. The text by which a step asks
    for a setting, `stages/shared/missing-setting.md`, says so.
  - An answer that goes into no file, such as how a conflict was resolved. A
    session that is cleared would lose it.

  Where the session goes on with a command after a report, it gives the whole
  report again in the last message of its turn. Claude Code shows the owner only a
  summary of a message that a command follows, without the reasons (run,
  [0003](0003-katai-serves-two-agents-and-adapts-to-each.md)). Where a step fixes
  the parts of its message, the report stands in a message of its own right before
  it. No command runs between the two, so the owner sees both whole and nothing is
  repeated.

  The seed's `clarify` writes a report also where no question is left, and does
  not wait for a reply to it.

- **An answer in a file of the unit says who gave it.** An answer of the agent is
  marked as the agent's decision and not as the owner's, because a later step may
  overrule the agent's choice and not the owner's. Where the owner has not
  been told of the answer yet, the file says that too. Whoever writes the next
  message to the owner reports it then, also in another session. A setting has no
  such mark, because its file has no place for who gave the value.
- **Five answers are the owner's alone**, however confident the agent is. In
  each of them the owner has decided already or has decided to be asked, or a report
  would come too late:
  - the approval of a review;
  - a deviation from what the owner decided or approved, such as a plan;
  - what happens to work that the session did not make and that is saved nowhere
    else, such as changes that someone left in the worktree. A report would come
    too late for it;
  - a choice that a setting says to ask about;
  - a choice that the text of a step gives to the owner, such as the pick of the
    lessons, which has no recommendation
    ([0014](0014-the-new-katai-is-built-beside-the-old-one.md)).
- **The agent asks before it deviates from an approved plan, also where it is
  confident** (owner, 2026-12-29, "Ask me first"). The owner said where the
  rule on confidence comes from: "The "confident" rule was mostly about the
  initial seed / setup phase. When there are non trivial deviations from the plan
  during implementation, it should be brought up with the user." So a complicated
  repair of a failed check is still a question of the build
  ([0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)).
- **A small deviation is made and reported without a question.** A deviation is
  small where it keeps the design of the plan: what the work item delivers, each
  decision of the plan, each contract and each test that the plan sketches, and
  each new name that others see stay as approved. Another order of two commits is
  an example. The merge draws the same line for a repair.
- **The rule holds for every stage and stands in the shared texts**: "In the
  shared texts too" (owner, 2026-12-29). It reaches a conflict in a rebase and the
  comment of another reviewer as well. Three questions of the build and the merge
  are choices that a step gives to the owner, and
  [stages.md](../stages.md) names them so:
  - a reason that nobody gave, which the build needs for a comment or a document;
  - a fake in a test that no row of the plan names;
  - a reviewer's request for changes that the agent would refuse. Only the owner
    overrules the stop of a pull request
    ([0020](0020-a-pull-request-gets-one-review.md)).
- **The rule stands in full in `stages/shared/rules/asking.md` and in short in
  `stages/shared/frame.md`**, the introduction to a run. Some steps, such as
  `draft` of the plan, print no rules on asking. A session at such a step has only
  the introduction, which it got at the start of the run.

## Rejected alternatives

- **A question to the owner about each choice that no source settles**, as the
  texts had it. Rejected by the owner (owner, 2026-12-29): a capable agent can
  answer many of them.
- **A question about every choice that is expensive to undo.** Rejected by the
  owner (owner, 2026-12-29).
- **A report only of the answers that are expensive to undo.** Rejected by the
  owner (owner, 2026-12-29), who wants to read all of them.
- **The rule in the seed alone.** Rejected by the owner (owner, 2026-12-29). The
  text of the seed would contradict the shared rules that are printed below it.
- **A question about every conflict and every comment of a reviewer**, because the
  rule was mostly about the seed and `setup`. Rejected by the session that
  planned the rule: a run would stop for a conflict that the code settles.
- **A deviation from an approved plan that a confident agent makes and reports.**
  Rejected by the owner (owner, 2026-12-29): an approved design would be found
  changed after the code is written.
- **A question about every deviation from a plan.** Rejected by the session that
  planned the rule: the owner asked for the ones that are not trivial. The word
  "trivial" alone would let each session draw a line of its own.
- **A message per answer.** Rejected by the same session: each one would interrupt
  the owner.
- **The handover note as the place of an answer that is not reported yet.**
  Rejected by the same session: only the step `handover` has a session write that
  note, so a session that is cleared before it leaves none.
- **A mark in the settings file for a value that an agent chose.** Rejected by the
  same session: it would be a new form of the file for one reader, the owner, who
  gets the report.

## Consequences

- An owner whose agent shows every message whole reads such a report twice.
- The owner reads some decisions only after they are taken. A wrong choice that
  is expensive to undo can be costly. The session does not wait after its report,
  so an owner who was away meets the choice again in the plan, whose review comes
  before any code.
- An answer that an agent gives in a step without a message reaches the owner
  some steps later.
- The step that writes the brief has to keep who settled each choice.
- A later session cannot tell whether the owner or an agent chose a setting, so
  it treats each value as the owner's.
- A session can take a deviation for small that the owner does not. The report
  and the review of the pull request show it.
- The rule stands in two texts, and a change of it edits both.
