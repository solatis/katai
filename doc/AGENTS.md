# doc/

The documents of katai. Each holds one kind of knowledge and changes on one
occasion.

| Document          | What it holds                                                                                                                                                                                                                                                                                                                                                                  | When it changes                                                                                                                                                                |
| ----------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `overview.md`     | What katai is, what its words mean, such as a unit and a work item, and what the owner does and sees from the start of a unit to its merge. A reader who has never seen katai starts here.                                                                                                                                                                                     | When what the owner does or sees changes                                                                                                                                       |
| `architecture.md` | Which parts the program has and how they talk: the commands, the read model, the sessions, the server and its pages, the documents that a session posts, and what differs per agent.                                                                                                                                                                                           | In the same commit as a change that adds a part, removes one or changes how two of them talk                                                                                   |
| `stages.md`       | Which stages there are and in which order, what each stage takes in and hands on, what each step of a stage does, reads, writes and asks and by which transitions it can end, which shared rules each step prints, where each question to the owner is asked, and which settings the stages read, each with the scope at which it is kept, such as the repository or one unit. | In the same commit as a change that adds, removes or renames a stage or a step, or that changes a transition, the shared rules of a step, a question to the owner or a setting |
| `requirements.md` | One page of what the owner requires of katai, each line with the record that holds it                                                                                                                                                                                                                                                                                          | When the owner states a new requirement or ends one                                                                                                                            |
| `adr/`            | The decision records: one file per decision, with what was decided, why, what lost and what it costs                                                                                                                                                                                                                                                                           | When a decision is made or changes. `adr/AGENTS.md` says the form of a record and holds the index                                                                              |

A fact has one home among them. The overview, the architecture and the
stages document say how katai is. A record says why, and what was
rejected. Where the architecture needs a reason, it links the record and
does not repeat it.

`architecture.md` and `stages.md` describe the program that this branch is
building, including the parts that it has not built yet. The layout of the
root `AGENTS.md` marks a file or a folder that does not exist yet as planned,
and says when its row turns to here. It does not say what a crate still
lacks. The commands that exist are the cases of `Command` in
`crates/katai/src/main.rs`, and the routes that exist are those that
`crates/katai/src/server.rs` mounts.
