## A setting is needed first

This step needs the setting `{{ setting }}`. The setting has no value yet, or its
value is `none`, and this step cannot work with `none`.

The setting takes {{ expected_value }}.

1. Look up the setting in the unit's `brief.md`, if there is one. A value there holds
   for this unit and wins over that of the repository. If it is `none`, ask the owner
   what this unit takes, correct `brief.md`, and go to point 4. If it is another
   value, go to point 4 at once. If `brief.md` does not give the setting, look it up in
   `.katai/config.yaml` of the main checkout.
   - If it is not there, find the value in the instructions, the files and the
     history of the repository. If you are confident of it, take it. Otherwise ask
     the owner. The rules on answering and asking are below.
   - If its value is `none`, ask the owner, because someone chose that value.
   - If it has another value, another session has set it since. Go to point 4.

   Do not take `none` or offer it to the owner, even if the line above names it.

2. If you took the value yourself, tell the owner now, before you record it: the
   setting, the value and the reason. Go on without waiting for a reply. The value
   holds for every later unit, and nothing else shows that you chose it.
3. Record the value for the repository, so that no later unit asks again:
   `katai settings set {{ setting }}=<value>`. Do not edit the file yourself,
   because the command checks the value before it writes it.
   - If the command refuses the value, its error says what the setting takes. If you
     took the value yourself, find one that fits. If the owner gave it, correct only
     its form, and ask again if the answer itself does not fit.
   - The command prints the value that it replaced. If you took your value yourself
     and it replaced one other than `none`, another session recorded that one in the
     meantime. Tell the owner both values and ask which one holds.
4. Run the command under "Next". It prints this step again, with its own text.
