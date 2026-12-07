The postmortem takes the unit from its record, {{record_file}}, which the
step `message` wrote with `Status: waiting`, and the owner's remarks from the
owner's review channel, the place where the owner answered the questions and
reviews of the unit.

The chain is the sequence of stages that open one another. Where it stops
before the postmortem's first step, as when a handover fails or the session
ends, `kt-start` with no argument names `kt-postmortem {{unit}}` for the
unit's reviewed plans, and that command opens the postmortem by the unit's
waiting record.
