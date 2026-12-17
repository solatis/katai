The step script printed above the text of the step `closing`, with the
closing lines of what this run landed so far. It read GitHub again before it
printed this step, so a pull request that waited may be ready or stopped by
now. The pull requests that waited, each with what it waits on and the watch
that reports it, or with what it is now:

{{waiting}}

- First post the closing lines of what this run landed so far, as one
  message. The run opens again after a report and then no longer knows
  which work items it landed, so the closing lines of the new run do not
  list them.
- Start one watch per pull request that has none running, by the command of
  the skill that its line names. A pull request stacked on one that waits
  needs no watch of its own. Without background commands, watch one pull
  request at a time, each up to its checkpoint, the time after which the
  skill's watch command ends by itself.
- Where a watch, the watcher of a pull request, reports a change, run the
  command of "a watcher reported",
  which opens the merge again for the same pull requests that the owner
  picked, the same unit and the same overrules. Where a line shows a pull
  request ready or stopped now, run that command at once.
- A watch that fails, reports that no check appeared after the time its
  skill gives CI to start, or reports that the pull request closed, stops
  the wait for that pull request. Tell the owner its reason.
- The wait has no time limit. A wait that outlives this session is lost, and
  the owner resumes it by typing `kt-merge`. Say so in the message that
  starts the wait.
