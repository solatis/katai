# The rules of a stage text

The test stage stands for no real stage. The step engine
(`crates/katai/src/steps.rs`) reads a stage's definition and answers each
call of a step. Its tests run on these texts, so keep one of each form: one
without a value, one with a value and one with a loop. The step `Inspect` has no text on purpose, because a
test checks that a call of a step without a text is refused.

- A template holds only values, loops and comments, and no filter or call.
  The stage's definition picks a template per case, and prepares a joined
  list or another derived value. A test
  (`crates/katai/src/steps/tests/stage_templates.rs`) fails for a block other
  than a loop. It does not find a filter, a call or a loop with a condition
  in its tag, so look for these in review. The test reads every file below
  `stages/`, so quote no other block in a README or an `AGENTS.md` there.
  Alternatives and costs:
  [0010](../../doc/adr/0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md).
- Write a list in the form of `steps/list.md`: `{% for i in items %}` on the
  line below its lead-in, and `{%- endfor %}` on the line after the entry.
  The `-` removes the line end before `endfor`, which would leave an empty
  line after each entry.
