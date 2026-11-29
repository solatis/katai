# In flight and leftovers

`SKILL.md` beside this file is the katai workflow, and this section belongs
to it. `/kt:start` and `/kt:start-next` read it.

Read the state as it is, and do not explain it as a failure. A merged issue
leaves its commits on the base, or one squashed commit; its branch may be
gone, its GitHub issue is closed, and its plan is deleted.
That is the workflow working.

- In flight: a plan in the plans folder names the issue or its item, or an
  open pull request of the owner comes from a branch of this repository.
- Leftover: tracked changes; a base behind origin after the fetch; a local
  branch whose pull request merged or closed, as the `branch: merged` and
  `branch: closed` lines list them; a plan whose item is closed
  (`gh issue view <n> --json state` for a GitHub issue, else through the
  skill that covers the tracker). Untracked files are never a leftover. An
  open pull request of a `rules-` branch belongs to a rule change and is no
  leftover.
- A local branch with no pull request and no plan is neither: it is no
  candidate for anything.

Report each kind as one line with its count and its names, and name a
branch that another worktree holds together with that worktree, which its
`[worktree <path>]` names. The seed puts each such line under Open
questions and goes on. In the later stages, the stage's entry check says
what a leftover means. No stage deletes a leftover; the owner decides.

The stage of an issue in flight comes from its plan, its branch and its pull
request. Where the printed lines do not show a plan's branch or pull
request, read it with
`gh pr list --head <branch> --state all --json number,state,headRefOid`.
The review state comes from the plan's `Status:` and from the owner's review
channel ("Asking and reviews").

| The plans folder, the tree and GitHub show                            | Stage                     | Next                                                        |
| --------------------------------------------------------------------- | ------------------------- | ----------------------------------------------------------- |
| a seed report, and no plan names its unit                             | plan waits                | `/kt:plan`                                                  |
| plan `Status: draft`                                                  | plan, review not approved | `/kt:plan`, which resumes at the review                     |
| plan `Status: approved`, no branch                                    | build waits               | `/kt:build <item>`                                          |
| a branch with commits, no pull request                                | build, partly landed      | the owner decides; `/kt:build` stops for that issue         |
| pull request open, its checks not passed or its head not approved     | build, checks and review  | `/kt:build <item>`, which resumes at the checks and reviews |
| pull request open, its checks passed, the review of its head approved | merge waits               | `/kt:merge <item>`, after the owner reads the diff          |
| pull request merged, plan still present                               | merged outside the stages | `/kt:merge <item>`, which runs what is left                 |
| an open pull request of the owner that no plan names                  | outside the stages        | the owner decides                                           |

`<item>` is the item on the plan's `Item:` line, without the word
`existing`, or the issue's slug where `Item:` says `none`.
