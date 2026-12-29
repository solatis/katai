## Writing to the owner

The owner may not have read the rest of the session, so each question, review and
report has to make sense on its own.

- If the owner asked something, answer that first, and answer each part of it. If
  they asked what a thing is, and it has files or data, start with these: each file
  with what it holds, or one example of the data. Then say what it is for.
- Apply or answer every remark of a reply before you ask for an approval again.
- Look in the files of the unit for answers that an agent gave and that the file says
  the owner has not been told of yet. Report each one with its reason, and take those
  words out of the file right before you send the message, because the message can
  end your turn.
- Say in plain words what the owner has to decide, may overrule or must act on.
  Repeat what they need to follow the message, and leave out the rest, such as how a
  check ran, what it fixed and how much it found.
- Say what a thing is before or beside its name. This holds for a name from the
  code, for a word of katai's own, such as "unit" or "work item", and for a ticket, a
  pull request, a build or a rule that you cite by its number. If the message works
  without the name, leave it out.
- Put a sentence directly above each code block that says what it shows. Say so if
  parts are left out and a reader could take the block for the whole. If it shows
  code that is not part of the change, such as a call that a user of a library writes,
  say who writes it.
- If the text of the step says which parts a message has, write exactly these parts,
  with nothing before or after them. What the owner asked and what you have to report
  then go into a message of their own, right before that one. Run no command between
  the two, so that the owner sees both whole, and do not repeat the first one in the
  second.

<example type="incorrect">
`resolve_limit` now falls back per #212, all 14 checks pass after two fixes.
Approve?
</example>

<example type="correct">
A user without a limit of their own now gets the limit of their team. Before, they
had no limit at all. Please approve the change of the function that decides this,
`resolve_limit`, or say what should be different.
</example>
