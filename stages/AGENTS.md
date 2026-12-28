# stages/

The texts that the stages print, one folder per stage, as templates that
cargo compiles into the binary.

| File             | What                                                                                                                                                                                                                                                                                                                                                                                                                                  | When to open                                                           |
| ---------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------- |
| `.gitattributes` | Keeps a checkout from rewriting the line ends of the texts                                                                                                                                                                                                                                                                                                                                                                            | Adding a text that is no `.md` file                                    |
| `seed/`          | The texts of the seed                                                                                                                                                                                                                                                                                                                                                                                                                 | Changing a text of the seed                                            |
| `setup/`         | The texts of `setup`                                                                                                                                                                                                                                                                                                                                                                                                                  | Changing a text of `setup`                                             |
| `shared/`        | What every stage shares: the introduction to a run, the notice on the session that held the unit before, the sets of rules, the text that asks for a missing setting, the text that asks the session for the state of a pull request, the texts of the step `handover`, and the texts of a refused and of a wrong call. `delegate`, the template by which a step gives its work to a skill, comes with the first stage that prints it | Changing a text that more than one stage prints                        |
| `test/`          | The texts of the test stage. Its `README.md` says what a template of any stage may hold                                                                                                                                                                                                                                                                                                                                               | Writing or changing a stage text of any stage, testing the step engine |

The folder of each of the six stages, and `codebase-analysis/` for the
codebase analysis, comes with its stage. A folder holds those of these files
that its stage prints:

| File                            | What                                                                                                                        |
| ------------------------------- | --------------------------------------------------------------------------------------------------------------------------- |
| `<stage>/frame.md`              | The stage's own part of the introduction to a run. The codebase analysis, which keeps no run, prints it with its first step |
| `<stage>/steps/<template>.md`   | A text of a step                                                                                                            |
| `<stage>/tasks/<task>.md`       | What a step gives a subagent to do                                                                                          |
| `<stage>/refusals/<refusal>.md` | A refusal of the stage at `start`                                                                                           |

- `cargo test -p katai --locked --bins stage_templates` checks that no file
  below this folder holds a template block other than a loop.
