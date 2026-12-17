The owner's answer on "How it works" of {{work_item}} is one of these.

- An approval, also one that carries remarks. Apply each remark on the text
  in `{{unit_folder}}/{{work_item}}-how-it-works.md`. Apply each remark on the
  code in further small commits on {{branch}}, run the step check of
  `{{standards}}/checks.md`, step 1, until it reports 0 findings, push, start
  CI for the head and restack, before the guided review is shown. The
  approval marks nothing in the plan, and the guided review of the pull
  request follows.
- A reply that asks for changes to the text of "How it works": you rewrite the
  places that the reply reaches, and the step `how-it-works` shows it again.
- A reply that asks for changes to the code: the redirect, after which the
  pull request's CI runs and "How it works" is shown again.
- The owner writes that a rule changes now.

Some lines of "How it works" tell a proposal of the plan. When the owner
approves such a line on its own, the proposal is settled, in the same way
as when the owner approves a line under "Proposed by the build:" in the
guide: its row in the plan's Rationale reads `owner, <date>` and quotes the
line. This holds in an approval and in a reply that asks for changes.
