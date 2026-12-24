Before the first commit of the session, read the guide of the standards,
`{{standards}}/SKILL.md`, and the rule files beside it that the build's
commits are held to: `comments.md`, `prose.md`, `narrative.md`,
`narrative-languages.md`, `placement.md`, `names.md`, `code.md` and
`tests.md`. The commits carry code, tests, comments and documents, and the
audits hold them to each of these files. Read each file on its own, because
one command that prints them all is cut short and has to be read again.

Land the Commits section of {{plan}} in order, one small commit each, with
the plan's subjects. Every other commit of the build takes the form that
those subjects show. Each commit passes what "Branches and commits" in the
frame asks of a commit under the merge style, {{merge_style}}, with the
commands of the plan's `Commit checks:` line, {{commit_checks}}.

The build lands the plan's table of pieces and its sketches, and the Commits
section is the way there. A deviation the code forces is said in the
review of its pull request, never made silently. A piece that the new code would
take over or repeat, and that the table has no row for, is a deviation too.
Ask the owner before the commit that would copy or bypass it, with the row
you would add.

Before the first change in a directory, open each `AGENTS.md` from the root
down to it, and each file, such as a `README.md`, whose "When to open" cell
fits the change. Open them yourself, because not every agent loads the
`AGENTS.md` of a subdirectory. An instruction there that the plan contradicts
is a question to the owner before the commit. A commit that adds, renames or
removes a file updates its row in the `AGENTS.md` of its directory, where that
file exists and the change may write to it.

Every commit carries its comments and document rows as the plan's Design and
Knowledge sections specify them: the executor composes the wording, in the
shape the comment rules prescribe, and every claim the specification lists
is present once, in the same commit as the code. A claim is written as a
claim, without the plan's evidence brackets. A bracket that names the owner
and a date is evidence too, and it reaches no comment. A bracket that names a
decision record becomes the record's number where the comment needs the
pointer. A claim the code contradicts is not written; it is reported in the
review of its pull request with both versions. Where a commit changes code that
already has comments, the blocks it touches are rewritten whole from the
code as it then is, as rule 13 of `comments.md` says, and never patched with
another clause. Where the repository is `shared`, that holds for the owner's
own blocks: a block another author wrote, as `git blame` shows, keeps its
wording, and a finding in it is listed in the review's "Not acted on" and
left.
The sentences the plan's Knowledge section lands in the root instruction file
go in a `docs` commit of their own. That orientation holds what any person or
coding assistant needs to work in the code, and no workflow fact goes into a
tracked file. Where the repository is `shared`, that commit adds sentences
and changes none that another author wrote.

The plan's claims are the least the code carries. A line that turns out to
make the reader stop, and that the plan did not foresee, gets its note in the
same commit as the code, as rule 7 of `comments.md` gives it. A function that
comes into being during the build is commented under the same rules as a
sketched one, although the plan has no sketch of it. Each of these comments
is written from evidence you can name. A reason you would have to invent is
asked of the owner before the commit that needs it, never written as a guess
and never left out silently.

The tests of a commit are those of the plan's Tests part, each of the kind
its entry names. A test the code forces that the plan did not sketch follows
`tests.md`, and it is named in the review of its pull request with its kind. A fake
of a subsystem that no Rationale row names is asked of the owner before the
commit that needs it.

A service the build starts for local tests, such as a database container,
carries a name that ties it to this build, such as `{{work_item}}-<what>`. The
build removes it (`docker rm -f <name>` for a container) once every work
item's build is over. A build that stops early leaves its services running
and names them in its report.

Correct: the note at a guard needs to say why the client drops an empty
batch. You do not know, so you ask, and the answer becomes the note.

Incorrect: the comment says "the client drops an empty batch for safety",
because that sounded right. Or: the plan lands the rejection of the
per-request signature in a decision record, the pull request is opened
without that record, and the reason stays only in the plan, which no reader
of the code opens. Or: every walkthrough item names an alternative the plan
rejected, and the code reads like the planning session. Or: the build lands
the note claims the plan sketched for two guards of a parser, and the
closures and tuple patterns of its helpers stay bare, because the plan did
not name them. The claims are the least the code carries. Or: in a shared
repository the change adds one line inside a colleague's walkthrough, and
you rewrite the whole walkthrough in your pull request.
