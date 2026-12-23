# What the owner requires of katai

Each line is a requirement that the owner stated or picked, with the record
that holds it. A record in `adr/` says how katai meets it and what lost. A
change to katai is held against this page.

## What katai is

| #   | Requirement                                                                                                                                                                                       | Record                                                                                                    |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------- |
| 1   | katai owns how it asks the owner and how it shows a review. It depends on no outside tool for either.                                                                                             | [0001](adr/0001-katai-is-one-program-with-a-web-view.md)                                                  |
| 2   | One program runs the steps, keeps the state of every unit and serves the web view.                                                                                                                | [0001](adr/0001-katai-is-one-program-with-a-web-view.md)                                                  |
| 3   | The texts of the stages are written from the design of the stages. What the owner sees or answers in the first katai stays, unless a decision record drops it.                                    | [0010](adr/0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md) |
| 4   | Any session posts a message for the owner by general-purpose commands, inside a stage or outside one, with no restriction. A message holds any mix of content, and there are no kinds of message. | [0004](adr/0004-a-session-talks-to-the-program-by-the-command-katai.md)                                   |
| 5   | A stage is free in how it presents a review.                                                                                                                                                      | [0009](adr/0009-pages-are-rendered-on-the-server.md)                                                      |

## Communication

| #   | Requirement                                                                                                                                                                                                                                                   | Record                                                                  |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------- |
| 6   | Communication is Markdown and simple. A session writes Markdown, prose is plain Markdown, and a typed part is a marked block.                                                                                                                                 | [0008](adr/0008-a-document-is-markdown-with-marked-parts.md)            |
| 7   | A closed browser tab ends nothing. A message stays open until the owner has answered or skipped each thing it asks.                                                                                                                                           | [0008](adr/0008-a-document-is-markdown-with-marked-parts.md)            |
| 8   | A session does not wait for an answer inside a tool call of MCP. Every command that a session runs returns at once.                                                                                                                                           | [0004](adr/0004-a-session-talks-to-the-program-by-the-command-katai.md) |
| 9   | After the owner replies on the web, the session goes on by itself where its agent can. A short text is pushed into the session, which names the reply and the command that prints it, and the same commands let a session explore units and messages by hand. | [0006](adr/0006-katai-identifies-each-session-and-reaches-it.md)        |

## Sessions and agents

| #   | Requirement                                                                                                                                                                                                                                                                                            | Record                                                                  |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------- |
| 10  | Several sessions run side by side. A unit is bound to one session at a time: the one that posted into it last, or that started a stage of it last. The owner can assign it to another on the web, and no command exists only to take one. No session posts into or holds a unit of another repository. | [0006](adr/0006-katai-identifies-each-session-and-reaches-it.md)        |
| 11  | katai identifies each active session of each agent and reaches it.                                                                                                                                                                                                                                     | [0006](adr/0006-katai-identifies-each-session-and-reaches-it.md)        |
| 12  | katai serves Claude Code and Codex.                                                                                                                                                                                                                                                                    | [0003](adr/0003-katai-serves-two-agents-and-adapts-to-each.md)          |
| 13  | katai adapts to the environment it runs in and creates no friction. It uses a capability where the agent has it, and goes without it where it has none. Simple things are simple, and complex things are possible.                                                                                     | [0003](adr/0003-katai-serves-two-agents-and-adapts-to-each.md)          |
| 14  | A claim about an agent that the design rests on is verified by a run.                                                                                                                                                                                                                                  | [0003](adr/0003-katai-serves-two-agents-and-adapts-to-each.md)          |
| 34  | The session names the unit of each call. No call finds, derives or guesses a unit that the session did not name. The owner tracks no number.                                                                                                                                                           | [0004](adr/0004-a-session-talks-to-the-program-by-the-command-katai.md) |

## The web view

| #   | Requirement                                                                                                                                                                                        | Record                                                                  |
| --- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------- |
| 15  | The owner reads and answers from another device. One server serves every session, and where it listens is the user's setting. katai prescribes no proxy and no service.                            | [0007](adr/0007-one-server-per-user-is-started-by-the-user.md)          |
| 16  | The web shows what waits for the owner and where each unit stands.                                                                                                                                 | [0011](adr/0011-the-web-shows-what-waits-and-where-each-unit-stands.md) |
| 17  | A live trail of a running stage is wanted. It is no requirement of the first version, and the design leaves room for it.                                                                           | [0011](adr/0011-the-web-shows-what-waits-and-where-each-unit-stands.md) |
| 18  | The pages work on a phone, a tablet and a desktop. Reading and answering work on a phone.                                                                                                          | [0009](adr/0009-pages-are-rendered-on-the-server.md)                    |
| 19  | A comment on a line may assume a larger screen.                                                                                                                                                    | [0009](adr/0009-pages-are-rendered-on-the-server.md)                    |
| 20  | This iteration has no authentication. Whoever can reach the server is trusted, and the server answers only under the names that it is set up with. The settings can be changed on the web as well. | [0015](adr/0015-whoever-reaches-the-server-is-trusted.md)               |

## How katai is built

| #   | Requirement                                                                                                                                                           | Record                                                              |
| --- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------- |
| 21  | The program is written in Rust.                                                                                                                                       | [0002](adr/0002-the-program-is-written-in-rust.md)                  |
| 22  | Pages are rendered by the server. A small amount of plain JavaScript does what only a browser can. No TypeScript.                                                     | [0009](adr/0009-pages-are-rendered-on-the-server.md)                |
| 23  | katai may hold any dependency it needs.                                                                                                                               | [0002](adr/0002-the-program-is-written-in-rust.md)                  |
| 35  | katai may require `git`, and it works without `gh`.                                                                                                                   | [0002](adr/0002-the-program-is-written-in-rust.md)                  |
| 36  | The writer of a log stays simple. It holds no check and no logic beyond what writing needs, and every check is done before a message is sent to it.                   | [0017](adr/0017-the-servers-concurrency-is-tasks-with-mailboxes.md) |
| 24  | katai has CI.                                                                                                                                                         | [0013](adr/0013-ci-builds-tests-and-releases-the-binary.md)         |
| 25  | The new katai is built beside the first one, on an orphan branch, and replaces it once it runs a unit from seed to merge.                                             | [0014](adr/0014-the-new-katai-is-built-beside-the-old-one.md)       |
| 26  | The first step of a stage that works end to end is the seed's step of questions, answered on the web.                                                                 | [0014](adr/0014-the-new-katai-is-built-beside-the-old-one.md)       |
| 27  | The work proceeds by milestones and issues in GitHub. A milestone is one part of the program, built bottom-up.                                                        | [0014](adr/0014-the-new-katai-is-built-beside-the-old-one.md)       |
| 33  | Parity with the first katai comes before the web view, and the switch happens at parity. Until the stages ask on the web, they ask the owner as the first katai does. | [0014](adr/0014-the-new-katai-is-built-beside-the-old-one.md)       |
| 28  | katai is public. Nothing in it names a company, a person, a private repository or a product for asking the user.                                                      | The root `AGENTS.md`                                                |
| 32  | katai runs on macOS, on Linux and on Windows, and a release holds a binary for each.                                                                                  | [0013](adr/0013-ci-builds-tests-and-releases-the-binary.md)         |

## From the first katai

The records of the first katai are inspiration for this branch and are not
copied. [0016](adr/0016-the-records-of-the-first-katai.md) lists each.
These three of their requirements are decided again by records of this
branch:

| #   | Requirement                                                                                                          | Record                                                                                                    |
| --- | -------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------- |
| 29  | A unit keeps every artifact, and each version of an artifact that stood at a step or at a post of a stage.           | [0005](adr/0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md)                    |
| 30  | No stage text names a coding agent, and no text exists per agent.                                                    | [0010](adr/0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md) |
| 31  | The installer lists the settings that an agent still needs and asks once, and an uninstall takes back what it wrote. | [0012](adr/0012-katai-installs-itself-into-each-agent-from-its-binary.md)                                 |
