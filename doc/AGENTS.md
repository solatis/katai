# doc/

The documents of katai. Each holds one kind of knowledge and changes on one
occasion.

| Document          | What it holds                                                                                                                                                                                                                                           | When it changes                                                                                                                                    |
| ----------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| `overview.md`     | What katai is, and what the owner does and sees from the start of a unit to its merge. A reader who has never seen katai starts here.                                                                                                                   | When what the owner does or sees changes                                                                                                           |
| `architecture.md` | Which parts the program has and how they talk: the commands, the state, the sessions, the server and its pages, the documents, and what differs per agent.                                                                                              | In the same commit as a change that adds a part, removes one or changes how two of them talk                                                       |
| `stages.md`       | Which stages there are and in which order, what each stage takes in and hands on, what each step of a stage does, reads, writes and asks and in which ways it can end, where each question to the owner is asked, and at which scope a setting is kept. | In the same commit as a change that adds, removes or renames a stage or a step, or that changes a transition, a question to the owner or a setting |
| `requirements.md` | One page of what the owner requires of katai, each line with the record that holds it                                                                                                                                                                   | When the owner states a new requirement or ends one                                                                                                |
| `adr/`            | The decision records: one file per decision, with what was decided, why, what lost and what it costs                                                                                                                                                    | When a decision is made or changes. `adr/AGENTS.md` says the form of a record and holds the index                                                  |

A fact has one home among them. The overview, the architecture and the
stages document say how katai is. A record says why, and what was
rejected. Where the architecture needs a reason, it links the record and
does not repeat it.

`architecture.md` describes the program as this branch intends it. The root
`AGENTS.md` says when a part's row in its layout turns from planned to
here.
