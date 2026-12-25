You are done with the `candidates` pass when every mark has a sort and
every lesson its assessment, and with the `draft` pass when every picked
lesson has its before and after, its covering rule, its home and its
direction where a clear one exists, and every picked class what failed.

## Examples

Correct: the owner marks a missing step number in two pull request reviews,
and wrote "the numbering is getting heavy" in the plan review. Both reviews
name the sentence the build followed, that step numbers "match the
overview", and the build read that as allowing a step without a comment.
The candidates list it as L1, a class whose rule is unclear and whose home
is katai, beside two places: L2, the plan review's remark, and L3, a
misnamed test in one review. The owner picks L1. The draft quotes the
sentence and L2's words as an opposite mark, and under it stand the
unnumbered step from each review and the numbered step the answering commit
wrote. Its direction says that a step carries its number whether or not it
has a comment. L2 and L3 are one line each under "Not picked". Neither pass
proposes new wording for the sentence.

Incorrect: the owner writes "too much prose" at three doc comments in one
review, and the candidates list a class with a proposed cap of two lines per
comment. One review is a place, so the marks are one place lesson, and no pass
proposes rule text. Or: the candidates leave out the places because no class
came of them, and the owner never gets to pick the one that matters. Or: the
candidates call a lesson minor, and the owner's weighing starts from yours.
Or: the candidates carry a direction, and the owner weighs a lesson by how
easy its fix looks. Or: the draft works out a lesson the owner did not pick.
Or: a direction reads "reword the sentence on step numbers to say every step",
which is rule text for the later session to write. Or: the owner asked for
shorter doc comments in one review and for more context in the next, and the
draft still gives the class a direction. Or: the after is a comment you wrote
to show how it should read, and not the one the answering commit holds. Or: to
see whether a class recurs, you read the records of earlier units or search
the owner's remarks in other repositories, and the record quotes another
repository. Or: a review named no sentence, and you read every rule file of
katai or the owner's whole configuration to find one. Or: the draft says that
no rule covers a lesson about a test, and katai's rule file on tests was not
opened.
