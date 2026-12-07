More than one unit has a record, `postmortem.md` in its folder, that reads
`Status: waiting`, which marks it as waiting for its postmortem:

{{units}}

Ask the owner which unit to run the postmortem for, and then run the command
below with that unit's slug in place of `<unit>`. The other units keep
waiting, and `kt-postmortem <unit>` opens the postmortem of each.
