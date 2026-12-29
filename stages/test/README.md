# The rules of a stage text

The test stage stands for no real stage. The step engine
(`crates/katai/src/steps.rs`) reads a stage's definition and answers each
call of a step. Its tests run on these texts, so keep one of each form: one
without a value, one with a value and one with a loop. The step `Inspect` has
no text on purpose, because a test checks that a call of a step without a text
is refused. The rules below hold for the texts of every stage.

- A template holds only values, loops and comments, and no filter or call.
  The stage's definition picks a template per case, and prepares a joined
  list or another derived value. A test
  (`crates/katai/src/steps/tests/stage_templates.rs`) fails for a block other
  than a loop. It does not find a filter, a call or a loop with a condition
  in its tag, so look for these in review. The test reads every file below
  `stages/`, so quote no other block in a README or an `AGENTS.md` there.
  Alternatives and costs:
  [0027](../../doc/adr/0027-a-stage-text-is-a-template-without-conditions.md).
- Write a list in the form of `steps/list.md`: `{% for i in items %}` on the
  line below its lead-in, and `{%- endfor %}` on the line after the entry.
  The `-` removes the line end before `endfor`, which would leave an empty
  line after each entry.
- Write a condition with "if" and a time with "when". Keep "where" for a
  place. In "Where the unit has a plan, read it", a session can take "where"
  for the place of the plan, and has to read the sentence twice. The documents
  in `doc/` do not follow this rule.
- Number steps that have an order, and use a list for rules that have none. In
  a paragraph of several rules, a session misses the later ones more easily.
- Put a text that the session passes on, and an example, between two tags on
  lines of their own, such as `<example>` and `</example>`. In a pair of
  examples, mark the wrong one with `type="incorrect"` and the right one with
  `type="correct"`. Do not mark such a text by its indentation alone, which is
  easy to miss. Use no fenced block either, because the text can hold one
  itself.
- Add an example where a rule is hard to state, such as what a good question
  is. Show the wrong form beside the right one. Every session reads the
  example, so add none that only repeats the rule.
- End a refusal that every stage shares with what the session does next, such
  as "Tell the owner". Otherwise the session knows why the call failed and not
  how to go on. In a stage's own refusal, give only the reason. Where the
  unit waits for another stage, have the code of the stage add the text of
  `format_current_stage` (`crates/katai/src/steps.rs`) below the reason. It
  names that stage and says what the session does next.
