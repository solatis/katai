# The rules of the skills

- Give each rule of a rule file a short title and no number. A repository
  cites the title where it departs from the rule, and a number changes its
  meaning when a rule is added before it. Before you change a title, search
  the instruction files of this repository for it, and change each citation
  in the same commit. Otherwise a departure cites a rule that no file holds.
  Nobody can search the repositories of others, so change a title only where
  it is false. The root `AGENTS.md` restates one rule without its title, in
  its sentence on tests with real files. Read that sentence when you change
  the rule "A behavior is tested through what its caller uses" of
  `katai-standards/tests.md`. Alternatives and costs:
  [0034](../doc/adr/0034-the-standards-are-defaults-and-each-rule-has-a-title.md).
- Write an example as a pair from a general domain, such as orders, invoices
  or uploads. One half keeps the rule and the other breaks it. Where a rule
  can be overdone, show that direction too. Name nothing of katai in an
  example, no coding agent and no outside skill. A session that reads an
  example from katai's own code copies it into work that has nothing to do
  with katai. Where a pair takes too much room, one sentence sketches the two
  situations.
- Name in `katai-standards/SKILL.md` only the rule files that exist. A
  session opens what that file names, and a file that is only planned is not
  there to open.
