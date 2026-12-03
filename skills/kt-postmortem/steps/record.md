Write the record of {{unit}}, {{record_file}}, replacing a record from an
earlier run of this unit:

- Where the owner picked lessons, the draft as the reader returned it.
- Where the owner picked no lesson, the header lines of the candidates,
  `Picked: none`, and the lessons as one line each under "Not picked".

Then delete {{candidates_file}}, and `{{unit}}-asked.md` in {{lessons_folder}},
whose entries the candidates carry as lessons and the record therefore
carries, picked or not, the task file, {{task_file}}, and last
{{handed_file}}, because the unit no longer waits for its postmortem. A
session cut off before that last delete leaves the unit waiting, and
`kt-postmortem {{unit}}` then runs its postmortem again.

Incorrect: you rewrite a direction of the draft before you write the record,
so the record holds a sentence that neither the owner nor the reader wrote.
Or: the owner leaves lesson L2 unpicked, and the record drops it entirely,
so the later improvement session cannot see the same place recur in later
units. Or: the record names a class whose home is katai, and you edit
katai's skills from this repository, or ask the owner whether to change the
rule now.
