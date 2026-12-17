"How it works" shows the owner how the code of {{work_item}}'s pull request
works and how the change landed in it, before the guided review walks its diff.
The owner has read the plan, and can read each function in the guide and
still not see how the change works as a whole. "How it works" shows the owner
how the change works as a whole.

The pull request of {{work_item}} as GitHub shows it now: {{pull}}.

Where `{{unit_folder}}/{{work_item}}-how-it-works.md` exists, an earlier call
wrote it. Read the owner's review channel first, and go by what it shows for
"How it works" of this pull request:

- An approval of the owner that is the latest message about "How it works"
  of this pull request, with no guided review after it, such as an approval
  given before the session was cleared: run the command of the owner's
  answer below.
- "How it works" waits for the owner's answer: end your turn.
- A reply that asks for changes, or code pushed since it was shown, as after
  a redirect of "How it works": keep the input that the text follows, and
  keep the file. Rewrite the places that the reply or the changed code
  reaches, and show it for review again. The cold read does not run again.
- The text was written and never shown, as where a session was cleared in
  between: where `{{checks_folder}}/{{work_item}}-how-it-works-read.md`
  exists, fix its rows in the text as the paragraphs below say and show it.
  Otherwise have it read cold first.
- None of these: write it as the paragraphs below say.

Pick one input from the repository's own domain that the new code takes,
such as a request, a file or a command line that the repository's users give
it. Take its values from the repository: its tests, its fixtures and its
documents. Do not invent an input from another domain. A change may have no
single input that passes all of it, such as a change to texts or a rename.
Then follow the one call or command the owner would run to see the change at
work, such as the command that prints a changed text. Where no input
passes the change at all, say so and walk the changed pieces in the order in
which the code runs them.

Follow the input from where it enters the code to where it ends, in the order
it passes. At each place, first say in plain words what happens to the input
there, with its values, and end that sentence with the `path:line` of the
snippet at the pushed head. Then show the snippet, a few lines from
`git show {{branch}}:<path>`, directly below the sentence.

Where the input meets a decision of the plan, {{plan}}, or a consequence that
the build found and the plan did not know, say it at that place, in one or
two sentences: what the code does there, and why. A decision that shapes no
code the input passes is not told here, because the guided review lists it.
A name from the code comes only after the words that say what it is. End with
a section "What the plan did not know": each consequence that the build
found, with its `path:line` and what it changed, or "none".

An example of the form: an importer of orders reads the line `3,widget,4.50`.
The text opens where that line enters, at the function that splits a line of
the file into its fields, with its snippet and `path:line`, and says what it
gives back for that line: the quantity 3, the item `widget` and the price
4.50. It goes on to where the price is checked against the catalogue, and
there it tells the decision that a price is compared in cents, because the
catalogue stores cents. It ends where the order is stored.

Write the text into `{{unit_folder}}/{{work_item}}-how-it-works.md`. Then have
it read cold. The worktree {{worktree}} holds {{branch}}, so the reader finds
each snippet in its files. In {{worktree}}, run
`python3 "{{standards}}/scripts/reader_task.py" read-explanation {{unit_folder}}/{{work_item}}-how-it-works.md --out {{checks_folder}}/{{work_item}}-how-it-works-read-task.md`,
start the reader as `{{standards}}/readers.md` says, and save its answer as
`{{checks_folder}}/{{work_item}}-how-it-works-read.md`. Fix each row of the
answer in the text, so that the place where the reader stopped answers its
question. The text is read once, and a fix is not read again.

Show the text for review. The message opens with the pull request's URL and
the head's SHA, because an approval covers that head. Where the owner replied
to an earlier version, the message then lists each kind of remark in the
reply, such as remarks on names or remarks on a missing reason. For each
kind, it names the rule sentence you had followed at the places of those
remarks, or says that no rule covers them. The postmortem reads these lines.
Then the message holds the text of the file.

Then end your turn. The owner's answer starts the next turn.
