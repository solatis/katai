# The rules of the skills

- Give each rule of a rule file a short title and no number. A repository
  cites the title where it departs from the rule, and a number changes its
  meaning when a rule is added before it. A rule file cites another rule by
  its title too. Keep a cited title on one line, because a search by lines
  finds no title that breaks at a line end. Alternatives and costs:
  [0034](../doc/adr/0034-the-standards-are-defaults-and-each-rule-has-a-title.md).
- Before you change a title, search the rule files and the instruction files
  of this repository for it, and change each citation in the same commit.
  Otherwise a departure cites a rule that no file holds. Nobody can search
  the repositories of others, so change a title only where it is false.
  Alternatives and costs:
  [0034](../doc/adr/0034-the-standards-are-defaults-and-each-rule-has-a-title.md).
- Before you change the words of a rule, search `doc/stages.md` for them.
  That document restates a rule without its title where a step applies it,
  and it otherwise says something else than the rule. Two such places are
  the step `names` of the stage `plan`, which gives the order of the three
  sources of the rule "How a name is chosen" of `katai-standards/names.md`,
  and the step `implement` of the stage `build`, which asks the owner about
  a fake as the rule "A test uses the real files and services" of
  `katai-standards/tests.md` does. The root `AGENTS.md` restates one rule
  without its title too, in its sentence on tests with real files. Read that
  sentence when you change the rule
  "A behavior is tested through what its caller uses" of
  `katai-standards/tests.md`. Alternatives and costs:
  [0034](../doc/adr/0034-the-standards-are-defaults-and-each-rule-has-a-title.md).
- Write an example as a pair from a general domain, such as orders, invoices
  or uploads. One half keeps the rule and the other breaks it. Where a rule
  can be overdone, show that direction too. Name nothing of katai in an
  example, no coding agent and no outside skill. A session that reads an
  example from katai's own code copies it into work that has nothing to do
  with katai. Where a pair takes too much room, one sentence sketches the two
  situations. Alternatives and costs:
  [0034](../doc/adr/0034-the-standards-are-defaults-and-each-rule-has-a-title.md).
- How a sentence reads stands in full in `katai-standards/documents.md` and
  in short in `katai-standards/comments.md`. Change both together. This
  departs from the rule "One home for a rule or a value" of `code.md` of the
  standards, because a session that writes only code does not open
  `documents.md`.
- Name in `katai-standards/SKILL.md` only the rule files that exist. A
  session opens what that file names, and a file that is only planned is not
  there to open. Alternatives and costs:
  [0034](../doc/adr/0034-the-standards-are-defaults-and-each-rule-has-a-title.md).
