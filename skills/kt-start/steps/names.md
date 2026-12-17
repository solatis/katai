## Names

Names are fixed once, in the seed report, and copied verbatim afterwards.
They are never retyped or reworded. A session without the seed report reads
them from the plan's header lines.

Their forms come from the repository. Read them from the `recent:` values,
which show the head branch and the title of the last merged pull requests,
from the owner's instructions, and from the skill that covers the tracker
where one does. A form the owner's instructions name wins over history. A
form that neither shows takes the default below. History does not change
the commit form, because the `recent:` values show no commit of a branch:
the commit form is the one the owner's instructions name, else the
default. Where the owner invoked a skill for the unit, its forms win over
all of these, also for commits, and the seed loads it to read them.

| Name           | Default form                                        | Example                                  |
| -------------- | --------------------------------------------------- | ---------------------------------------- |
| Unit slug      | kebab-case, 2 to 5 words                            | `upload-retries`                         |
| Work item slug | kebab-case, 2 to 5 words, unique among the branches | `upload-retries`                         |
| Ticket title   | imperative or noun phrase, capitalized, no period   | `Retry failed uploads`                   |
| Branch         | the work item's slug, no prefix                     | `upload-retries`                         |
| PR title       | `type(scope): subject`, one line                    | `feat(uploader): retry failed uploads`   |
| Commit         | `type(scope): subject`, one line, no body           | `feat(uploader): add a backoff schedule` |

- A unit of one work item takes the work item's slug as its own.
- Units and work items share one set of slugs while they are in flight,
  because the later stages choose a plan by its slug, and `kt-build <slug>`
  names either a unit or a work item. A new slug, of the unit or of a work
  item, is none of the slugs in flight: the units of the plans, of the seed
  reports and of the waiting records, the work items of each seed report, and
  the plans. The slugs in flight are: {{slugs_in_flight}}.
- A slug of a finished unit or plan may come back. The step `report` gives
  the new unit a folder of its own under the next number, so the earlier
  unit's files stay as they are.
- Where a form carries the ticket's key, such as a branch `ab-<n>/<slug>`
  and a title `AB-<n> - <title>`, and the ticket does not exist yet, the seed
  report leaves the key's place open, as `ab-<n>/upload-retries`. The plan
  stage fills it in when it makes the ticket, and nothing else of the name
  changes.
- An existing ticket keeps its own title. Its branch takes the work item's
  slug in the branch form, as `ab-123/upload-retries`, even where the ticket
  has branches of its own already.
- A branch name is free only where neither this clone nor origin has it:
  `git show-ref --heads <name>` and `git ls-remote --heads origin <name>`
  both print nothing. Where the key's place is still open, run both on the
  slug alone. They match the end of a branch name, so they find the slug
  under any key. A name that is taken gets another slug.

Correct: the `recent:` values show `#812 ab-4410/upload-timeout "AB-4410 -
Upload timeout"` and four more of that shape, and no instruction names a
form. The seed report names the branch `ab-<n>/upload-retries` and the PR
title `AB-<n> - Retry failed uploads`, and the plan stage puts the new
ticket's number in both.

Incorrect: the same history, and the seed report names the branch
`upload-retries` and the PR title `feat(uploader): retry failed uploads`,
because those are the defaults.
