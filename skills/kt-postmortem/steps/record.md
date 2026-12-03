Write the record of {{unit}}, {{record_file}}, replacing a record from an
earlier run of this unit. Where that file exists and its first line is not
`Unit: {{unit}}`, it belongs to another unit, because the record of a unit
`x-handed` or `x-candidates` has the name of the handed file or of the
candidates of the unit `x`. Write nothing then, tell the owner that the two
units' files share that name, and end your turn, because the owner decides
how to keep them apart. The record holds:

- Where the owner picked lessons, the draft as the reader returned it in the
  step `draft` of this run. The lessons folder keeps no draft, so a session
  that resumes after a cleared one runs the step `draft` again first.
- Where the owner picked no lesson, the header lines of the candidates, the
  lines from `Unit:` to `Went wrong:` above the first lesson, then
  `Picked: none`, and the lessons as one line each under "Not picked".

Then delete these files, in this order:

1. {{handed_file}}, because the unit no longer waits for its postmortem;
2. {{candidates_file}};
3. `{{unit}}-asked.md` in {{lessons_folder}}, where it exists. Its entries
   are among the candidates' lessons, so the record carries them, picked or
   not;
4. the task file, {{task_file}}.

The record holds what the other files held, so the handed file goes first. A
session cut off before that delete leaves the unit waiting, and
`kt-postmortem {{unit}}` resumes from the candidates file, which still holds
the owner's answer. A session cut off after it leaves files that no step
reads again, and the owner may delete them.

Incorrect: you rewrite a direction of the draft before you write the record,
so the record holds a sentence that neither the owner nor the reader wrote.
Or: the owner leaves lesson L2 unpicked, and the record drops it entirely,
so the later improvement session cannot see the same place recur in later
units. Or: the record names a class whose home is katai, and you edit
katai's skills from this repository, or ask the owner whether to change the
rule now.
