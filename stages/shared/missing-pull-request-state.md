# katai needs the state of a pull request first

katai could not read all that it needs of each pull request below. The
repository is {{ repository }}.
{% for u in unreadable %}
- the work item `{{ u.work_item }}`, on the branch `{{ u.branch }}`: {{ u.read_error }}
{%- endfor %}

This is no step of the run, and the run stays where it is. Find the values out
and hand them in, and katai prints the step.

1. Find each pull request by its branch, with the tool or the skill that you
   use for the host of the repository. Leave out each one that was opened
   before {{ opened_since }}, because it belongs to earlier work. Of the others
   take the open one, or the newest where none is open. Take one from a fork
   only where the fork is the owner's, and ask the owner where you are not sure.
2. Read three values of it:
   - its state, as one of the words {{ states }}
   - how the checks of its last commit stand together, as one of the words
     {{ checks }}
   - the branch that it targets

   The checks can run on another service than the host, so look there too.
   Right after a push a check may not have started yet. Write `none` for the
   checks only where none will come, and otherwise look again until one shows.
   Where the reason above is that the host shows no check, katai has read the
   other two values and takes only the checks from you. Write all three into the
   command all the same.

3. Where you cannot find a value out, ask the owner. Never guess one, because
   katai lets a merge go on by it.
4. Run the command under "Next". Put your values in the place of each `<...>`,
   without the `<` and the `>`, and quote a value for the shell where it needs
   it. For a branch without such a pull request, write `{{ no_pull_request }}`
   after the `=` in place of the three values. The command prints the step.
