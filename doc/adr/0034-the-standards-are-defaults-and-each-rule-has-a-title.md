# 0034. The standards are defaults, and each rule has a title

Date: 2026-12-30

## Context

The first katai kept its standards in one skill, with one rule file per
subject and numbered rules. Where a sentence of a repository conflicted with
a rule and did not name it, the session asked the owner once.

A number changes its meaning when a rule is added or removed before it. A
ticket of this repository cited a rule by a number that the instruction file
no longer held.

The owner decided that the repository wins: "If a project's explicit rules
conflict with katai's default rules, the project rules win" (owner,
2026-12-27). Record [0019](0019-a-setting-has-a-scope.md) holds that
decision, what counts as a rule of the repository and where the owner's own
instructions stand.

## Decision

- **The standards are the skill `katai-standards`**: `SKILL.md`, and one
  rule file per subject beside it: `names.md`, `code.md`, `tests.md`,
  `comments.md`, `documents.md` and `knowledge.md`. `SKILL.md` says which file
  to open before which work, and names only the files that exist.
- **A rule file is a default.** `SKILL.md` says to a session what record
  [0019](0019-a-setting-has-a-scope.md) decides. The repository's rule
  holds, also where it does not mention the default, and the session does
  not ask.
- **Each rule has a short title and no number.** A sentence of a repository
  that names the default it departs from cites it by the title. A rule of
  the repository that names no default holds all the same.
- **A change is held to the rule files in the lines that it adds or
  rewrites**, in every repository. A defect that was there before becomes a
  cleanup or a ticket
  ([0030](0030-a-unit-cleans-up-what-it-finds-wrong-near-its-work.md)).
- **The examples of a rule file come from a general domain**, such as orders
  or invoices, and name nothing of katai. Most are a pair below the rule:
  one situation that keeps the rule and one that breaks it. Where a pair
  takes too much room, a sentence of the rule sketches the situations.
- **The standards are a skill that a model may load by itself**, because a
  session outside the stages has no step that names the rule files.
- **The rule file on names holds for every name, also a local one** (owner,
  2026-12-30). A name says what the places that use it do not already say.
  Where a name seems to need one more word, its thing stands in the wrong
  place or does two jobs. The thing is then moved or split before it gets a
  longer name. Both rules are the owner's (owner, 2026-12-30). Record
  [0033](0033-a-plan-chooses-its-names-last-and-says-what-each-new-type-stored-value-setting-and-test-is-for.md)
  holds which word wins and how a plan chooses its names.
- **The instructions on changing a rule are no standard.** They stand in
  `skills/README.md`, "Changing a rule", and are not installed
  ([0038](0038-a-rule-of-katai-changes-on-two-cases-or-the-owners-request.md)).
- **No test checks that a cited title exists.** Whoever changes a title
  searches the places that "Changing a rule" names. A citation keeps
  its title on one line, because a search by lines finds no title that
  breaks at a line end.

## Rejected alternatives

Each was rejected by the session that wrote this record, except where the
entry names the owner.

- **The rule on the field's term only for a name that crosses the system**,
  with a local name held to the other rules alone, as the first katai had it
  by the owner's decision of 2026-12-17. Rejected by the owner (owner,
  2026-12-30). What the owner gives up: a local name was free of the search
  for the field's word.
- **A test that fails on a cited title which no rule file holds.** Rejected:
  the instruction to search covers it, and one stale citation in a review is
  the evidence that brings the test back.
- **Numbered rules**, as in the first katai. Rejected: a number in an
  instruction file goes stale, as the Context shows.
- **A departure that has to name the rule that it departs from**, with a
  question to the owner where it does not. Rejected by the owner's decision
  of record [0019](0019-a-setting-has-a-scope.md). What the owner gives up:
  a reader no longer sees from the sentence that it was written against a
  default.
- **One file with every rule.** Rejected: a session would load the rules on
  tests to choose a name.
- **The standards in the owner's own configuration and not in katai.**
  Rejected: a rule that names kinds of things and no product works unchanged
  for a stranger.

## Consequences

- A title that changes has to be searched for in the instruction files of
  each repository that cites it, and katai can search only its own.
- A rule of a repository that is older than a default wins all the same.
- The files are longer than the first katai's, and a session that writes a
  test opens three of them.
- Every session of an agent that has katai installed carries the description of
  the skill `katai-standards` in its context, because a model may load that skill
  in both agents
  ([0012](0012-katai-installs-itself-into-each-agent-from-its-binary.md)).
- A subagent checks work against the rule files. Record
  [0039](0039-a-reader-is-a-subagent-with-one-stance.md) describes it. No step
  starts it yet.
