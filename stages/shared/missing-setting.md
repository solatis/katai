## A setting is needed first

This step needs the setting `{{ setting }}`. The setting has no value yet, or
its value is `none`, and this step cannot work with `none`.

The setting takes {{ expected_value }}.

1. Ask the owner for the value, by the rules on asking below. Do not offer
   `none`, also where the line above names it.
2. Keep the answer for the repository, so that no later unit asks again:
   `katai settings set {{ setting }}=<value>`. The command replaces a value
   that the repository already has. Do not edit `.katai/config.yaml` of the
   main checkout yourself, because the command checks the value before it
   writes it.
3. Where the command refuses the value, its error says what the setting takes.
   Ask the owner again where the answer itself does not fit.
4. Run the command under "Next". It prints this step again, with its own text.
