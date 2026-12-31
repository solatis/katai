# skills/subagents/

The definitions of katai's subagents, from which an install writes a file in the
form of each agent. An agent knows each as `katai-<name>`.

| File               | What                                                                             | When to open                                                               |
| ------------------ | -------------------------------------------------------------------------------- | -------------------------------------------------------------------------- |
| `attacker.yaml`    | The subagent that looks for the case that breaks a claim                         | Changing how claims are attacked, or what a row on a claim holds           |
| `auditor.yaml`     | The subagent that holds one text against another, such as a change against rules | Changing when a line counts as a breach, or what a row on it holds         |
| `cold-reader.yaml` | The subagent that reads without context and says what it takes each thing for    | Changing what a reader without context may open, or what a row of it holds |
| `explorer.yaml`    | The subagent that maps one area of a codebase                                    | Changing how a fact on a codebase is found and reported                    |
