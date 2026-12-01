The pull requests of this run, in landing order, each after the pull request
its base branch belongs to, with the entry check of each:

{{pulls}}

A pull request is ready when all of these hold, and the line of one that is
not says which failed:

- Its plan is in the plans folder, and its pull request is open. A pull
  request with no plan is not this stage's to merge.
- Its head SHA on GitHub is the local branch's head, so the code that lands
  is the code that was pushed and reviewed.
- With CI, every check on that head passed. A check still running or failed
  stops it, and so does no check at all, because nothing ran.
- GitHub would accept the merge, as the pull request's merge state and review
  decision show; they carry the repository's required reviews and checks.
  The review decision is `APPROVED`, or `none` where the repository requires
  no review. The merge state is `CLEAN` or `HAS_HOOKS`, or `BEHIND` under a
  fast-forward, whose step rebases. A state that stayed `UNKNOWN` after the
  read asked GitHub twice stops it.
- The step check of the standards reports 0 findings over its range. A
  finding, or a pull request whose check did not run, stops it.
- Its base is the base branch, or the branch of a pull request that lands
  before it in this run.

The plan's `Reviewer:` is no gate: it names who was asked to review, and
GitHub's review decision carries what the repository requires. A failure
stops that pull request and every one stacked on it: say which and why, and
the owner decides. The others proceed.

These are the pull requests whose pushed head the owner approved in the
build's review, read back from the owner's review channel. Where the channel
cannot show an approval, such as this conversation in a cleared session, ask
the owner which of them to merge before the first one lands. Other people's
unresolved review threads are listed to the owner with their pull request,
and the merge goes on.
