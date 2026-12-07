Write the record of {{unit}}, {{record_file}}, in place of the record that
reads `Status: waiting`. The record opens with the line `Status: recorded`,
and below it holds:

- Where the owner picked lessons, the draft that {{draft_answer}} holds, as
  the reader returned it, with the header lines that the task of the draft
  pass asks for.
- Where the owner picked no lesson, the lines of the candidates above the
  first lesson, from `Unit:` to `Went wrong:`, then
  `Picked: none`, and the lessons as one line each under "Not picked".

Delete no file. {{candidates_file}}, `asked.md` in {{unit_folder}} and the
tasks of the two passes stay in the unit's folder, for an analysis of the
unit's history that a later session may run.

The record's status says where the postmortem stands. A session cut off
before the write leaves the record at `Status: waiting`, and
`kt-postmortem {{unit}}` resumes from the candidates file, which still holds
the owner's answer.

Incorrect: you rewrite a direction of the draft before you write the record,
so the record holds a sentence that neither the owner nor the reader wrote.
Or: the owner leaves lesson L2 unpicked, and the record drops it entirely,
so the later improvement session cannot see the same place recur in later
units. Or: the record names a class whose home is katai, and you edit
katai's skills from this repository, or ask the owner whether to change the
rule now. Or: you delete the candidates file once the record is written, and
a later analysis no longer sees which lessons the owner left unpicked.
