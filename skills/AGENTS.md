# skills/

This folder holds what `katai install`, which is planned, writes into a
coding agent, one folder per skill, and the instructions for whoever changes
it, which are not installed.

| File                           | What                                                                                                       | When to open                                                                                                                                          |
| ------------------------------ | ---------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| `README.md`                    | The rules for writing a rule file and for changing a rule                                                  | Adding a rule file, changing a rule or an existing stage text, also only its words, correcting a false sentence there, changing a title or an example |
| `.gitattributes`               | Keeps a checkout from rewriting the line ends of the files                                                 | Adding a file that is neither Markdown nor YAML                                                                                                       |
| `katai-start/`                 | The skill that the owner types to start a unit, and the file that keeps the model of Codex from opening it | Changing what a session does when the owner types `katai-start`                                                                                       |
| `katai-setup/`                 | The skill that the owner types to settle how katai works in a repository, and the same file beside it      | Changing what a session does when the owner types `katai-setup`                                                                                       |
| `katai-standards/SKILL.md`     | Which rule file to open before which work, which rule wins where a repository states another one           | Adding a rule file, changing which rule wins or what a change is held to                                                                              |
| `katai-standards/names.md`     | The rules on names                                                                                         | Changing a rule on names, or the title of one                                                                                                         |
| `katai-standards/code.md`      | The rules on code                                                                                          | Changing a rule on code, or the title of one                                                                                                          |
| `katai-standards/tests.md`     | The rules on tests                                                                                         | Changing a rule on tests, or the title of one                                                                                                         |
| `katai-standards/comments.md`  | The rules on comments                                                                                      | Changing a rule on comments, or the title of one                                                                                                      |
| `katai-standards/documents.md` | The rules on how a document is written                                                                     | Changing a rule on the sentences or the upkeep of a document, or the title of one                                                                     |
| `katai-standards/knowledge.md` | The rules on where knowledge is written down                                                               | Changing a rule on the place of knowledge, on an index or on a decision record, or the title of one                                                   |

The folders of the other things that the layout of the root `AGENTS.md`
lists for `skills/` come with their work items.
