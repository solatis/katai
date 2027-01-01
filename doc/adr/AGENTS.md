# doc/adr/

Decision records of katai: one file per decision, saying what was decided,
why, what lost and what it costs. A record describes the decision as it
stands today. When a decision changes, its record is rewritten in place,
as if the new decision had always been the one (owner, 2026-12-09). The
part Decision then says only what holds now, and tells nothing of an
earlier form of the record. An earlier form stands once, under Rejected
alternatives, with who rejected it and why. How a record changed over
time is in the commits.

Temporary: `documents.md` and `knowledge.md` of `skills/katai-standards/`
hold the rules on rewriting a record in place and on who chose what it holds,
for every repository. They stand here too until the sessions that work on
katai load the standards, which starts with the switch
([0014](0014-the-new-katai-is-built-beside-the-old-one.md)).

When the decision of a record changes, search the repository for the
record's number, and hold each instruction that you find against the
record and the code. A search for `0017` finds the links and the paths of
the record's file, and a search for `ADR-17` finds the comments of the code
that cite it. Search for the words of the decision too, because an
instruction may repeat it without naming the record, as the root
`AGENTS.md` does in places. A README repeats what to do and its exceptions,
so an instruction that was not updated tells a reader the old rule.

Records are numbered in the order the decisions were first made on this
branch, and the number is how a text or a comment cites one. A record that
was split out of an older one is the exception. It takes the next free
number and keeps the date of its decision, and the older record keeps its
own number. A split points each link and each comment that cites the older
record at the record that now holds what is cited.

Each record has the same parts: `Date`, then Context, Decision, Rejected
alternatives and Consequences. A part with nothing recorded says so.

- Context says what was there before and what the owner asked for, in the
  owner's words where they exist, with their date.
- Decision says what katai does, in the present. A sentence such as
  "this record first held" does not belong there. A pick that the owner
  made carries
  "(owner, <date>)". A pick without that mark was made by the session that
  wrote the record.
- Rejected alternatives names each option that lost with its reason, and
  says who rejected it. Where an alternative was the owner's own direction,
  the record says what the owner gives up.
- Consequences says what the decision costs, what it leaves for later with
  the evidence that brings it back, and what is a question for the owner.

A claim about a coding agent says whether it was run or read
([0003](0003-katai-serves-two-agents-and-adapts-to-each.md)).

The records of the first katai are on its branch `main`.
[0016](0016-the-records-of-the-first-katai.md) lists each with what became
of it.

| Record                                                                                                         | Decision                                                                                                                                                                |
| -------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [0001](0001-katai-is-one-program-with-a-web-view.md)                                                           | katai is one program that runs the steps, keeps the state and serves a web view                                                                                         |
| [0002](0002-the-program-is-written-in-rust.md)                                                                 | The program is written in Rust, on axum and askama                                                                                                                      |
| [0003](0003-katai-serves-two-agents-and-adapts-to-each.md)                                                     | katai serves Claude Code and Codex, and adapts to what each can do                                                                                                      |
| [0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)                                            | A session talks to the program by the command `katai`, and any session posts a message with general commands                                                            |
| [0005](0005-the-state-is-one-event-log-per-unit.md)                                                            | The state is one event log per unit, and there is no database                                                                                                           |
| [0006](0006-katai-identifies-each-session-and-reaches-it.md)                                                   | katai identifies each session by its agent's own id and follows its life                                                                                                |
| [0007](0007-one-server-per-owner-is-started-by-the-owner.md)                                                   | One server per owner is started by the owner, and listens where the settings say                                                                                        |
| [0008](0008-a-document-is-markdown-with-marked-parts.md)                                                       | A document is Markdown with marked parts, a reply is typed, and a comment keeps its place                                                                               |
| [0009](0009-pages-are-rendered-on-the-server.md)                                                               | Pages are rendered on the server, follow the events by a stream, and a stage picks a layout                                                                             |
| [0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)          | A stage's definition is a typed state machine in the program, and a defect of katai's own code ends in a panic                                                          |
| [0011](0011-the-web-shows-what-waits-and-where-each-unit-stands.md)                                            | The web shows what waits for the owner and where each unit stands, and the trail is the unit's events first                                                             |
| [0012](0012-katai-installs-itself-into-each-agent-from-its-binary.md)                                          | katai installs itself into each agent from its binary                                                                                                                   |
| [0013](0013-ci-builds-tests-and-releases-the-binary.md)                                                        | CI builds, tests and releases the binary, and a package per operating system brings it to an owner                                                                      |
| [0014](0014-the-new-katai-is-built-beside-the-old-one.md)                                                      | The new katai is built beside the old one, and replaces it once it runs a unit from seed to merge                                                                       |
| [0015](0015-whoever-reaches-the-server-is-trusted.md)                                                          | Whoever reaches the server is trusted in this iteration                                                                                                                 |
| [0016](0016-the-records-of-the-first-katai.md)                                                                 | The records of the first katai are inspiration, and each subject that still applies gets a record written from scratch                                                  |
| [0017](0017-the-servers-concurrency-is-tasks-with-mailboxes.md)                                                | The server's concurrency is tasks with mailboxes: each log has a writer task and a projection task that owns its read model, and a read is a typed query                |
| [0018](0018-the-stages-run-the-checks-that-a-measurement-kept.md)                                              | The stages run the checks that a measurement kept, and every finding of a check is closed with a trace                                                                  |
| [0019](0019-a-setting-has-a-scope.md)                                                                          | A setting has a scope, and the narrowest scope that gives a value wins                                                                                                  |
| [0020](0020-a-pull-request-gets-one-review.md)                                                                 | A pull request gets one review with one approval, and its first part says how the change works                                                                          |
| [0021](0021-a-folder-has-an-index-and-a-readme.md)                                                             | In every repository, a folder's `AGENTS.md` is an index, and the `README.md` beside it holds its rules and reasons                                                      |
| [0022](0022-a-unit-is-held-by-one-session.md)                                                                  | A unit is held by one session, and a post or the start of a stage takes it                                                                                              |
| [0023](0023-a-repository-is-known-by-the-folder-of-its-main-worktree.md)                                       | A repository is known by the folder of its main worktree                                                                                                                |
| [0024](0024-a-units-folder-holds-its-artifacts-and-every-version-of-them.md)                                   | A unit's folder holds its artifacts and every version of them                                                                                                           |
| [0025](0025-a-file-is-written-whole-and-changed-under-a-lock.md)                                               | A file is written whole and changed under a lock                                                                                                                        |
| [0026](0026-a-run-is-found-by-its-unit-and-its-status-is-in-the-events.md)                                     | A run is found by its unit, and its status is in the events                                                                                                             |
| [0027](0027-a-stage-text-is-a-template-without-conditions.md)                                                  | A stage text is a template without conditions                                                                                                                           |
| [0028](0028-the-names-of-the-first-katai-and-what-replaced-them.md)                                            | The names of the first katai, and what replaced them                                                                                                                    |
| [0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md)                                       | A reply is delivered at least once, by the adapter of the session's agent                                                                                               |
| [0030](0030-a-unit-cleans-up-what-it-finds-wrong-near-its-work.md)                                             | A unit cleans up the small defects that it finds near its work, a larger one gets a ticket, and the owner confirms each in a review                                     |
| [0031](0031-katai-reads-what-it-decides-on-and-the-agent-reads-the-rest.md)                                    | katai reads what it decides on, and the agent reads the rest                                                                                                            |
| [0032](0032-the-agent-answers-what-it-can-and-asks-the-owner-the-rest.md)                                      | The agent answers what it is confident of and reports it, and asks the owner the rest                                                                                   |
| [0033](0033-a-plan-chooses-its-names-last-and-says-what-each-new-type-stored-value-setting-and-test-is-for.md) | The names of all plans are chosen together after the checks, and a plan says for each new type, stored value or setting and for each test what would be lost without it |
| [0034](0034-the-standards-are-defaults-and-each-rule-has-a-title.md)                                           | The standards are defaults, and each rule has a title                                                                                                                   |
| [0035](0035-a-new-type-stored-value-or-setting-needs-a-ground-and-a-test-is-worth-its-failure.md)              | A new type, stored value or setting needs a ground, and a test is worth its failure                                                                                     |
| [0036](0036-a-comment-says-what-the-code-does-not-show.md)                                                     | A comment says what the code does not show, and the rules on comments go by place                                                                                       |
| [0037](0037-knowledge-stands-once-close-to-what-it-concerns.md)                                                | Knowledge stands once, close to what it concerns, and a document reads as if it had always been so                                                                      |
| [0038](0038-a-rule-of-katai-changes-on-two-cases-or-the-owners-request.md)                                     | A rule of katai changes on two cases or on the owner's request, and any session that the owner starts may take up a lesson                                              |
| [0039](0039-a-reader-is-a-subagent-with-one-stance.md)                                                         | A reader is a subagent with one stance, which has a shell and changes no file                                                                                           |
| [0040](0040-the-work-items-of-a-unit-form-one-stack.md)                                                        | The pull requests of a unit always form one stack, and one that is not ready holds back only those that need it                                                         |
| [0041](0041-each-work-item-has-a-worktree-of-its-own.md)                                                       | Each work item has a worktree of its own, one agent works in it, and the session plans what runs side by side                                                           |
| [0042](0042-katai-runs-the-routine-git-actions.md)                                                             | katai runs the routine git actions of a unit, and a command that uses the network says so and waits                                                                     |
| [0043](0043-a-glossary-defines-the-words-that-can-be-got-wrong.md)                                             | A glossary defines the words that can be got wrong, and for a thing of git katai uses git's word                                                                        |
