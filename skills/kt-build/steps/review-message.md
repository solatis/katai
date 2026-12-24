Show the pull request's pushed head for review, as one message: a body, and
with it a walk through the diff, `git diff {{base}}...{{branch}}`, which shows
only what this pull request adds over its base.

The body holds these, in this order:

- The pull request's URL and the head's SHA, because an approval covers that
  head.
- Where an earlier review of this pull request was shown, what changed since.
  Where the owner replied to it, also each kind of remark in the reply, such
  as remarks on names or remarks on a missing reason, with the rule sentence
  you had followed at the places of those remarks, or that no rule covers
  them. The postmortem reads these lines.
- The section "How it works", with the text of
  `{{unit_folder}}/{{work_item}}-how-it-works.md`.
- Each deviation from the plan, with the reason the code forced it and the
  chapter it lands in.
- Each comment of another reviewer, with the owner's answer and the commit
  that applied it.
- A section "Not acted on", which holds what the checks
  left for the owner to overrule, as "What the review shows" in
  `{{standards}}/checks.md` lists it, from the six files of the checks in
  {{checks_folder}}, `{{work_item}}-build-attack.md`,
  `{{work_item}}-audit-code.md`, `{{work_item}}-audit-tests.md`,
  `{{work_item}}-read-1.md`, `{{work_item}}-read-2.md` and
  `{{work_item}}-audit.md`, and from a run of the step check of `checks.md`,
  step 1, at the pushed head. A declined finding whose line in its check's
  file reads `owner, <date>` is shown as settled by the owner, with the
  date, and not as one to overrule. A file that does not exist is named as
  missing, and its check as not run. With nothing to show, the section is
  left out. What a check fixed, its counts and its last lines stay in its
  file, because the owner reads the review and not the files.

The walk is cut into chapters. Each chapter's overview is in this order,
and a label with nothing under it is left out:

- One or two sentences: what changed.
- "You decided:" one line per owner decision the chapter rests on, the
  decision and the date, no argument.
- "Proposed by the build:" one line per proposal the chapter rests on: the
  choice, what it gains and what it costs, "instead of <alternative>, because
  <reason>", and the line that carries it as `path:line` at the pushed head,
  because the overview takes no remarks and the owner finds a name only by
  its place. Every proposal row of the plan appears under this label in
  exactly one chapter.
- "Read closely:" one to three lines, each naming a spot as `path:line` at
  the pushed head and what the comment or test there should carry, so the
  owner's eye lands where the comments and the tests are judged; the cue
  aims, it does not judge.

An overview holds one decision per sentence, the decision before its reason.

Then end your turn. The owner's answer starts the next turn.
