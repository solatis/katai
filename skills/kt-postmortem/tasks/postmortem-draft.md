### The `draft` pass

Read `candidates.md` in the unit's folder: your candidates, then
`## Owner's answer` with the numbers the owner picked and the owner's words.
Where the file or its answer is missing, answer `no draft: no answer of the
owner in candidates.md` and nothing else.

Take the sort, the numbers and the two summary lines from your candidates,
and sort nothing again. Read again only what the draft needs: the marks,
for their dates, and for each picked lesson its before and after and the
sentence that covers it, which "What you read" says where to look for. Take
what failed and the home from that sentence, also where your candidates say
otherwise, unless the owner's words name them. Work each picked lesson out in
full. Where the owner's words correct an assessment, the owner's version
stands, and yours follows it as `Earlier assessment:`. Answer in this form:

````
Unit: <unit>
Repository: <host>/<owner>/<repo>, <own | shared>
Work items: <slug> (<ticket>, branch <branch>, #<n> at <head sha>); ...
Seeded: <the `Seeded:` line of the seed report>
Plans approved: <the `Plans approved:` line of the seed report>
Reviewed: <the `Date:` line of the waiting record>
Recorded: <YYYY-MM-DD>
Review channel: <the reference of each review conversation of the unit>; ...
Marks: <n> in <m> reviews: <k> decisions, <p> places, <c> in classes
Picked: <L1, L3, ...> of <n> lessons
Went right: <one sentence>
Went wrong: <one sentence>

## L<n>. Class: <the kind of defect, in a few words>

- Assessment: <one sentence>
- Owner: "<the owner's words on this lesson>"
- Marks: "<the owner's words>" (<date>, <review>, <kind of place>); ...
- Covering rule: "<the sentence>" (<file>, <section>), in full or for the part <which>; or none in <each file read>
- What failed: <one of the four>, because <how you can tell>
- Opposite marks: "<the owner's words>" (<date>, <review>); ...
- Home: <katai | this repository | the owner's own configuration>, because <reason>
- Open rule work: <the pull request>
- Asked: "<the owner's words>" (<date>)
- Direction: <one sentence: what the work would do instead>

Before (<review>, <file or passage>):

```<language>
<the excerpt>
```

After (<sha or next review>):

```<language>
<the excerpt>
```

## L<n>. Place: <what was wrong, in a few words>

- Assessment: <one sentence>
- Owner: "<the owner's words on this lesson>"
- Mark: "<the owner's words>" (<date>, <review>, <kind of place>)
- Covering rule: as for a class, and "named by the review" where it was
- Home: as for a class
- Fixed in: <sha>
- Direction: <one sentence: what the work would do instead>

Before (...) and After (...), as for a class.

## Not picked

- L<n>. <the heading>: "<the owner's words on the mark>" (<date>)

## Decisions

- "<the owner's words>" (<date>, <review>)
````

The header lines take their values as "The header lines" above says.

The lessons the owner did not pick keep one line each under "Not picked",
with no before and after, so that a later reading can see the same place
recur. The record quotes the owner's words and the repository's names as
they are, because it stays on this machine. It quotes nothing of another
unit or another repository. Whoever later turns it into a change to katai
states the change in general words.
