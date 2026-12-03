The lines above are the closing lines of what this run landed so far. The
pull requests that wait, each with what it waits on and the watch that
reports it:

{{waiting}}

- First post the closing lines of what this run landed so far, as one
  message, because the run opens again after a report and starts its facts
  anew.
- Start one watch per pull request that has none running, by the command of
  the skill that its line names. A pull request stacked on one that waits
  needs no watch of its own. Without background commands, watch one pull
  request at a time, each up to its checkpoint.
- Where a watch reports a change, run the command of "a watcher reported",
  which opens the merge again with the same pick. Where a line shows a pull
  request ready or stopped now, run that command at once.
- A watch that fails, reports that no check appeared, or reports that the
  pull request closed, stops the wait for that pull request. Tell the owner
  its reason.
- The wait has no time limit. A wait that outlives this session is lost, and
  the owner resumes it by typing `kt-merge`. Say so in the message that
  starts the wait.
