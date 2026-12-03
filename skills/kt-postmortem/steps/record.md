Write the record of {{unit}}, {{record_file}}, replacing a record from an
earlier run of this unit. Where that file exists and its first line is not
`Unit: {{unit}}`, it is the file of another unit: the handed file or the
candidates of a unit `x` has the name of the record of a unit `x-handed` or
`x-candidates`. Write nothing then, tell the owner that the two units' files
share that name, and end your turn, because the owner decides how to keep them
apart. The record holds:

- Where the owner picked lessons, the draft as the reader returned it.
- Where the owner picked no lesson, the header lines of the candidates,
  `Picked: none`, and the lessons as one line each under "Not picked".

Then delete these files, in this order:

1. {{candidates_file}};
2. `{{unit}}-asked.md` in {{lessons_folder}}, where it exists. Its entries
   are among the candidates' lessons, so the record carries them, picked or
   not;
3. the task file, {{task_file}};
4. last, {{handed_file}}, because the unit no longer waits for its
   postmortem.

A session cut off before the last delete leaves the unit waiting, and
`kt-postmortem {{unit}}` then runs its postmortem again.

Incorrect: you rewrite a direction of the draft before you write the record,
so the record holds a sentence that neither the owner nor the reader wrote.
Or: the owner leaves lesson L2 unpicked, and the record drops it entirely,
so the later improvement session cannot see the same place recur in later
units. Or: the record names a class whose home is katai, and you edit
katai's skills from this repository, or ask the owner whether to change the
rule now.
