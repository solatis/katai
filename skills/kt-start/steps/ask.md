## Ask

Ask the owner one question in which the owner may pick several choices, at
most four: the candidates in the order they were found. Each choice has a
label and a description, as Check and cut or Triage says. After the
choices, a line of its own names the set you recommend doing together, with
its reason. Candidates beyond the four choices are named in one line before
the question, each by its key and title, so that the owner can pick one in
words. Where work is in flight, one more line before the question names its
work items and says that `kt-start` reports where they stand.

The owner's pick is the unit. The candidates the pick leaves are listed in
the report's Candidates section, and no ticket is made for them. Where the
candidates were cut from goals, the context step already ran for them, and
the seed goes on with the shape of the pick. Where they are existing
tickets, the seed loads the context of the pick first, as `kt-start` does
for the tickets the owner names. The report's Candidates section is present,
because the candidates were found and offered.

An answer may correct the candidates instead of picking: it says where this
repository's candidates come from, or which tickets are never offered, such
as "only the tickets of the current release" or "the list is `TODO.md`, not
the tracker". Take the candidates again as the answer says, and ask again.
The answer is a value of the repository: the report's Where carries it as
`candidates: <the answer>, settled by owner, <date>`, and the seed writes
it into the local note with the values asked once, so that the next run
starts from it. Ask for no such sentence where the owner gave none.

Correct: the milestone's goal is "a command line tool that scripts can
drive". The tree has the tool's commands, and they print only text. You cut
four candidates: JSON output, 5 commits, independent; stable exit codes, 4
commits, stacking on JSON output because it reuses its error type; a config
file loader, 7 commits, independent; shell completion, 3 commits,
independent. You recommend JSON output and exit codes together, 9 commits,
one error type to review. The owner picks those two, and the report lists
the other two as candidates.

Incorrect: the whole goal offered as one choice of 23 commits; or four
choices that differ in commit granularity rather than in subject; or
descriptions that give a commit count and nothing about the code; or the
four candidates made into tickets before the owner chose.

Correct: the repository has no open milestone, and the listing prints seven
of the owner's unstarted tickets. One title names a flag, and `git log`
shows the commit that added it: that ticket is reported as landed and not
offered. You offer the first four of the other six by key and title, name
the last two in a line before the question and recommend the first. The
owner picks the second, and the seed loads the context of that one ticket.

Incorrect: the same seven tickets, and before asking you read the code and
the release notes of a dependency for each of them, to write seven commit
lists, of which the owner picks one.
