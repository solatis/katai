# katai needs the state of a pull request first

katai could not read everything that it needs about the pull requests below. The
repository is {{ repository }}.
{% for u in unreadable %}
- the work item `{{ u.work_item }}`, on the branch `{{ u.branch }}`: {{ u.read_error }}
{%- endfor %}

This is not a step of the run, and the run has not moved. Find the values and pass them
to katai, and it prints the step.

1. Find each pull request by its branch, with the tool or the skill that you use for the
   host of the repository.
   - Ignore every pull request that was opened before {{ opened_since }}, because it
     belongs to earlier work.
   - Of the others, take the open one. If none is open, take the newest.
   - Take one from a fork only if the fork is the owner's. If you are not sure, ask the
     owner.
2. Read three values of it:
   - its state, as one of the words {{ states }}
   - the combined result of the checks of its last commit, as one of the words
     {{ checks }}
   - the branch that it targets

   The checks can run on another service than the host, so look there too. Right after a
   push, a check may not have started yet, so look again until one shows. Write `none`
   for the checks only if none will come. If the reason above is that the host shows no
   check, katai has read the other two values and takes only the checks from you. Write
   all three into the command all the same.

3. If you cannot find a value, ask the owner. Never guess one, because katai decides by
   these values whether a merge can go on.
4. Run the command under "Next", which prints the step. Replace each `<...>` with your
   values, and quote a value for the shell if it needs it. If a branch has no such pull
   request, write `{{ no_pull_request }}` after the `=` in place of the three values.
