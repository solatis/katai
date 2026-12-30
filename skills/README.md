# The rules of the skills

- Give each rule of a rule file a short title and no number. A repository
  cites the title where it departs from the rule, and a number changes its
  meaning when a rule is added before it. A rule file cites another rule by
  its title too. Before you change a title, search the rule files and the
  instruction files of this repository for it, and change each citation in
  the same commit. Otherwise a departure cites a rule that no file holds.
  Keep a cited title on one line, because a search by lines finds no title
  that breaks at a line end. Nobody can search the repositories of others,
  so change a title only where it is false. Two sentences restate a rule
  without its title, so read each when you change its rule. The root
  `AGENTS.md` does so in its sentence on tests with real files, for the rule
  "A behavior is tested through what its caller uses" of
  `katai-standards/tests.md`. `doc/stages.md` does so at the read `names` of
  the plan's checks, for the order of the three sources in the rule
  "How a name is chosen" of `katai-standards/names.md`. Alternatives and
  costs:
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
