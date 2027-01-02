# 0031. katai reads what it decides on, and the agent reads the rest

Date: 2026-12-28

## Context

A stage needs to know things that lie outside the worktree: whether a pull
request is merged, whether its checks passed, what a ticket asks for, and what
a reviewer wrote. An earlier design had one connection to GitHub for all of
them, through the command `gh`.

The owner set two limits to that design. "`git` is acceptable to require, but
`gh` is not standard" (owner, 2026-12-23). They also asked for code hosting and
tickets as two separate parts, because a repository can lie on one product and
have its tickets on another. The design has to fit GitHub and GitLab for the
code, and GitHub and Shortcut for the tickets (owner, 2026-12-23).

The question was then what katai gains where it understands a product itself,
and what that costs. A pull request has a few values that the program decides
on, and a wrong one costs a bad merge. A ticket is mostly text, which the agent
reads in any case, and teams use one tracker in different ways. The owner picked
"Pull requests, and guidance for tickets" (owner, 2026-12-28).

On how katai gets what it cannot read, the owner said: "This type of feedback
loop with the LLM agent is important: katai can ask the agent things, and then
ask the agent to invoke Katai commands" (owner, 2026-12-28).

## Decision

### The two parts

- **Code hosting and tickets are two parts**, and a repository combines them
  freely (owner, 2026-12-23).
- **katai reads the state of a pull request, and the agent reads every ticket**
  (owner, 2026-12-28). The agent also reads everything else on the host. It uses
  its own tool or skill for all of this.
- katai's documents, and the code that reads a code host or a tracker, may name
  such a product (owner, 2026-12-28). The root
  `AGENTS.md` says which names a stage text may hold.

### The state of a pull request

- **katai reads of a code host only what the program decides on**: whether a
  pull request is open, closed or merged, how the checks of its last commit
  stand, and which branch it targets. Of a merged one it also reads when it was
  merged and the commit of the merge. `katai work-item list` needs these two to
  say whether the code has reached the unit's base branch, and whether the clone
  has that merge yet. A session that hands the state in gives neither. To find the
  right pull request katai also reads when each was opened and whether it comes
  from a fork, and no step gets these two.
- **katai reads them through `gh`** where that is installed and has a login for
  the host of the repository's remote `origin`. In every other case katai asks
  the session (owner, 2026-12-23). How long katai waits for `gh` is in record
  [0002](0002-the-program-is-written-in-rust.md).
- **The state of a pull request has one type, whoever gave it.** katai keeps
  who gave it, and a step makes no difference between the two.
- **katai tries its own read first**, also where the session handed the state
  in. A wrong word of a session therefore never replaces a read that works.
- **A read has also failed where the pull request may be in a repository that
  katai did not look in**, as where `origin` is a fork and the pull request is
  usually opened on the repository that it was forked from. This adds to the rule
  on failed reads in record
  [0024](0024-a-units-folder-holds-its-artifacts-and-every-version-of-them.md).
  Where the session gave the state, katai keeps the reason of its own failed
  read beside it.
- **katai finds a pull request by its branch.** Of several, the open one counts,
  and without an open one the newest, because an older pull request can be
  opened again after a newer one was closed.
- **A pull request from a fork never counts in a read of katai**, because anyone can open one from a
  branch of the same name, and its state would pass for that of the unit. Where
  the branch has pull requests from the time of the unit and each is from a fork,
  katai asks the session. The session takes one from a fork only where the fork
  is the owner's.
- **A pull request that was opened before its unit began does not count**,
  whoever reads it (owner, 2026-12-28: "Ignore older pull requests"). A branch
  name can have been used before, and the merged pull request of that time would
  make new work look merged. The request to the session names the time at which
  the unit began, so that the session applies the same rule.
- **Checks count wherever they run** (owner, 2026-12-28: "Count what is
  reported"), as far as the host shows them or the session reports them. The
  head of a merged pull request counts as green whatever its checks say, because
  a merged pull request needs no repair. The head of an open pull request without
  a check counts as green too. A pull request that was closed without a merge does
  not count as green, whatever its checks say, because nothing of it can merge.
- **Where the host shows no check of an open pull request although the
  repository has a service that checks it, katai asks the session for the
  checks** (owner, 2026-12-28: "Ask the agent"). The setting `ci_provider` names
  such a service with the value `github` or `skill`. With `github` the first
  check can still be missing in the moment after a push, and with `skill` the
  checks can run where the host does not show them. A skill that the setting
  `ci_skill` names is such a service too, whatever `ci_provider` says (owner,
  2026-12-28: "Ask there too"), because a named skill takes the steps on the CI
  in every case. The session answers that
  there is no check only where none will come. katai takes only the checks from
  the answer, and the rest stays as katai read it.
- A GitLab merge request fits the same type. Its states `opened` and `locked`
  are open, its target branch is the base branch, and the status of its head
  pipeline gives the checks. This was read and not run.

### The request to the session

- **Where katai lacks the state of a pull request, the command prints a request
  to the session in place of the step** (owner, 2026-12-28). The request ends
  with the command that hands the state in, and that command prints the step.
  Nothing is recorded before that.
- **The command makes the request, and not the server.** The command reads the
  pull requests, so it knows first that one is missing. The server never sees
  the call that led to the request, so the run stays where it is. The command
  takes the answers out of the next call before it sends it, so the server
  compares that call with the last one as it does any other. It needs no rule of
  its own to tell whether the call repeats the last one.
- The request to the session is a template of its own,
  `missing-pull-request-state`, beside `missing-setting`. The template
  `missing-setting` has the session find a value or ask the owner. The server
  prints it, and the run records it.
  The request asks the session, the command prints it and nothing records it.
- **The option that hands the state in belongs to the command** and is no option
  of the step. The command takes it out of the call and puts the state into the
  repository state, which it sends to the server beside the call.
- Before the command reads, it asks the server for the work items of the unit and
  for the time at which the unit started, and reads the branches from the plans on
  the disk. That question changes nothing.
- **`katai work-item list` and `katai work-item start` print no request.** They go on,
  because they say the rest without the host. The list gives the reason in the entry of the
  work item. The task of a start repeats that entry, except where nothing was done on the
  branch yet and it needs no rebase.
- **Where the session cannot read the pull request either**, as in a sandbox
  without a network, the request tells it to ask the owner. The run waits for
  that answer, because a guess could let a merge go on.

### What the agent reads

- **The agent reads tickets** (owner, 2026-12-28), and also milestones, reviews
  and comments.
- **katai knows the skill that works with a tracker and not the tracker** (owner,
  2026-12-28: "Only the skill"). GitHub is the exception, because the setting
  `ticket_tracker` has a value `github`. How a team uses
  its tracker is already in that skill. A repository with its tickets in
  Shortcut has `skill` as its `ticket_tracker` and the name of the skill beside
  it.
- The agent hands katai the key of a ticket. katai learns of a new ticket only
  when work is chosen, or when the plan stage creates the ticket.
- The part on tickets is built with the seed, which is its first user (owner,
  2026-12-28). A work item has no field for the link of a ticket until then.
- The merge has a step `queue`, which lists the pull requests and says which are
  ready, and a step `merge-pull-request`, which merges one. At both the agent reads whether a
  reviewer asked for a change. It reports the answer by the command that it picks.

## Rejected alternatives

- One part "GitHub" for code and tickets, as the earlier design had it.
  Rejected by the owner (2026-12-23), because the two can lie on different
  products.
- `gh` as a requirement. Rejected by the owner (2026-12-23): it is not standard.
- A session that reads everything. Rejected by the owner (2026-12-23), who has
  katai read what it can.
- A reader of katai's own over HTTP, with a token of the owner. Rejected by the
  owner (2026-12-23).
- A reader for tickets too. Rejected by the owner (2026-12-28): it needs a reader
  per tracker, and settings for how each team uses it.
- Guidance for pull requests as for tickets. Rejected by the owner (2026-12-28):
  katai would have no check of its own before a merge.
- A value of `ticket_tracker` per tracker, such as `shortcut`, with guidance of
  katai's own. Rejected by the owner (2026-12-28): katai would keep such guidance
  for each tracker.
- A step whose own text asks for the state, and that reports it at its end.
  Rejected by the owner (2026-12-28), who picked a request before the step.
- Every head counted as green where the checks are not on GitHub. Rejected by the
  owner (2026-12-28): a check that fails after the review stays unnoticed.
- A pull request found by its branch alone, with the limit written down. Rejected
  by the owner (2026-12-28): a branch name that was used before would make new
  work look merged.
- A read of reviews and comments by katai. Rejected by the session that planned
  this: the agent has to read their text in any case.
- A head without a check counted as green also where `ci_provider` names a
  service. Rejected by the owner (2026-12-28): in the moment after a push the
  merge stage could merge a commit before any check ran.
- No request where a skill is named and `ci_provider` has another word than
  `github` or `skill`. Rejected by the owner (2026-12-28): a failed check of that
  skill could go unnoticed before a merge.
- A head without a check never counted as green where `ci_provider` names a
  service. Rejected by the owner (2026-12-28): a pull request that starts no
  check, such as one that changes only documents in some repositories, would be
  stuck.
- A request for the checks wherever a head has none. Rejected by the session that
  planned this: the session of a repository without a service for its checks
  would be asked at each step for nothing.
- A request for the checks also where the host shows a check. Rejected by the
  same session: most services report to the host, and the
  session would look up what katai has read.
- A request that the server prints as the text of the step, as it does for a
  missing setting. Rejected by the same session: the server writes an event to the
  log of the unit when a session gets a new step. This event would say that the
  session got a step that it did not get, and a call with an answer in it would
  have to count as a repeat of the call without one.
- One template for the request and for a missing setting. Rejected by the same
  session: a template holds no condition, and the two share no sentence.
- A stage text per product. Rejected by the same session: every text would have
  copies.

## Consequences

- There are two ways to get the state of a pull request, and both need a test.
- Where katai lacks the state of a pull request, the session makes one more call
  before it gets the step.
- Where katai's own read fails, it runs and fails again in the call that brings
  the answers. Each of the two reads takes as long as `gh` does.
- A call that the run would refuse can lead to a request first. The session then
  reads the refusal only after it answered.
- A call uses only the answers in its own options. Where a `start` leads to
  `setup`, the session calls `start` again after `setup`, and katai then asks for
  the same pull requests a second time.
- katai believes the session on a pull request that it cannot read.
- The merge rests on what the agent reports about a reviewer's request for a
  change.
- katai does not notice that a ticket was closed or changed until an agent
  looks.
- katai cannot say which tracker holds the tickets where a skill works with
  them.
- Where `ci_provider` or `ci_skill` names a service and a pull request starts no check, the
  session is asked for the checks at each step that reads the pull request.
- A reviewed work item whose pull request was closed without a merge keeps the
  unit waiting for the build until the lessons are recorded. The build has to
  open the pull request again or ask the owner.
- Where the host shows some checks, katai takes them for all. A failed check of
  a service that reports nothing to the host then goes unnoticed.
- Work that had a pull request before its unit began needs a new one. Where the
  old one is still open, the owner has to close it first, because GitHub allows
  one open pull request per branch and target. katai says that there is none and
  does not name the old one.
- Where the clock of the owner's machine runs ahead of GitHub's, katai does not
  see a pull request that is opened in the first moments of a unit.
- An owner whose `origin` is a fork is asked through the session at each read,
  and so is one who pushes to a fork. Once an owner works like this, katai should
  also read the repository that the fork was made from.
- katai waits for `gh`, as record
  [0002](0002-the-program-is-written-in-rust.md) says.
- Sessions that lose time or make mistakes with tickets would bring a reader for
  tickets back.
- A repository on GitLab whose owner uses katai would bring a reader for GitLab.
  Only then does the code get an interface over the hosts.
