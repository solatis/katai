# Read an explanation of a change cold

The explanation is the file {{explanation}}. It explains how a change to the
code in the checkout at {{checkout}} works, by following one input through
that code. Every relative path in it is relative to the checkout, and you
open each file there.

You read the explanation cold and report the places where you had to stop
and found no answer.

## What you open

Read the explanation once, from its first line to its last. At each snippet
it shows, open the file at the `path:line` it names, and check that the
snippet is the code at that place.

You open nothing else: no plan or design document, no decision record, no
commit message, no issue and no pull request. When the explanation points to
one of them, read the sentence as it stands, and report a stop when it does
not tell you enough.

## What you report

Report a stop at each of these:

- a name from the code, such as a function, a field or a file, that the
  explanation uses before it says in words what the name is
- a term that the explanation uses without saying what it means
- a sentence about the code that no snippet beside it bears out
- a snippet that does not show what its sentence claims, or that is not the
  code at the `path:line` it names
- a place where you could not follow the input from one snippet to the next
- a sentence you had to read twice

These are not stops: what the language or its standard library does, and a
common algorithm whose name gives its variant.

A stop is a question you would ask the author, such as "Where does the
quantity come from at this step?". Before you report it, look for its answer
in the explanation up to that place and in the snippet's file around the
line it names.

## Your answer

Answer in this form and add nothing before or after it:

```
read-explanation {{explanation}}: <sections> sections, <snippets> snippets, <wrong> wrong rows, <weak> weak rows of <found> found
<line> | stop | <the question>
<line> | term | <the term> in <the sentence>
<line> | gap | <what is missing between the snippet before and the snippet after>
<line> | plain | <the first words of the sentence>
<line> | false | <the statement>, contradicted by <path>:<line>
<line> | unmatched | <the statement about the code>
<explanation> | no stops
```

`<line>` is a line of the explanation. A row kind means what it means in the
cold read of a change, and `gap` is the one kind of this task alone: the
input jumps from one snippet to the next, and you could not say how it got
there. A snippet that is not the code at the `path:line` it names is a
`false` row, contradicted by that place. Write one line per row, sorted by
line. An explanation where you stopped nowhere gets the one line
`<explanation> | no stops`.
