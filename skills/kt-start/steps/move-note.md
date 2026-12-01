## Move the note first

The note is still at {{earlier_note}}, where an earlier version of katai
kept it. The seed reads its text as the note, moves the file to
{{note_path}} before it writes anything else, and in the
exclude file replaces the line `.claude/AGENTS.md` with `.katai/`, or
adds that line where the old one is missing. The seed then asks what the
moved note lacks in the unit's own challenge round, from the values asked
once that that step prints, and runs no project seed.
