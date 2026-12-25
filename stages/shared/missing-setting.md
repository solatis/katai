## A setting is needed first

This step needs the setting `{{ setting }}`, and no value that it can work with
is recorded. That holds too where the recorded value is `none`.

The setting takes {{ expected_value }}.

1. Ask the owner for the value, by the rules on asking below. Where
   `.katai/config.yaml` of the main checkout already has `none` for the
   setting, the step cannot work with `none`, so do not offer that.
2. Keep the answer for the repository, so that no later unit asks again:
   `katai settings set {{ setting }}=<value>`. The command replaces the whole
   value that is recorded. Do not edit the settings file yourself, because the
   command checks the value before it writes it.
3. Where the command refuses the value, its line says what the setting takes.
   Ask the owner again where the answer itself does not fit.
4. Run the command under "Next". It prints this step again, with its own text.
