Read the candidates of {{unit}} from {{candidates_file}}, where the step
`candidates` wrote them. A session that resumes at this step has not seen the
reader's answer.

Where the candidates hold no lesson, ask nothing: append the answer below
with `Picked: none` and the words "no candidate lessons", and go on as where
the owner picked none.

Else ask the owner which lessons of {{unit}} to capture, in one question where the
owner picks several, one choice per lesson: its number and heading as the
label, its assessment and its strongest mark as the description, while the
other marks stay in the candidates file. Below the choices, say
that the owner may correct an assessment in words. The question carries no
recommendation and nothing is picked in advance, because the owner's weighing
is what it collects. A lesson marked `Asked: yes` says so in its description.
The two summary lines and the decisions are listed in the question's context
and are not picked.

Append the answer to {{candidates_file}} under `## Owner's answer`: the date,
a line `Picked: <the numbers picked>`, or `Picked: none` where the owner picked
no lesson, and the owner's words as they came. Where the owner picked none,
the record step writes the record of no pick. `kt-postmortem {{unit}}` reads
that line to resume at the draft or at the record.
