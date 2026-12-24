Write "How it works" before you show the review. The owner has read the plan,
and can read each function in the diff and still not see how the change works
as a whole. "How it works" shows the owner how the code of {{work_item}}'s
pull request works and how the change landed in it.

Where `{{unit_folder}}/{{work_item}}-how-it-works.md` exists, an earlier call
wrote it:

- The review was shown: keep the input that the text follows, and keep the
  file. Rewrite the places that the owner's reply or the code changed since
  reaches, so that each snippet and `path:line` is that of the pushed head.
  The cold read does not run again.
- The review was never shown, as where a session was cleared in between:
  where `{{checks_folder}}/{{work_item}}-how-it-works-read.md` exists, fix its
  rows in the text as the paragraphs below say. Otherwise have the text read
  cold first.

Where the file does not exist, write it as the paragraphs below say.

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
code the input passes is not told here, because the chapters of the diff list
it. A name from the code comes only after the words that say what it is. End
with a section "What the plan did not know": each consequence that the build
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
