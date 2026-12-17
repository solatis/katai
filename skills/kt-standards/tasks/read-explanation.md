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
commit message, no ticket and no pull request. When the explanation points to
one of them, read the sentence as it stands, and report a stop when it does
not tell you enough.

## What you report

Report a row at each of these, of the kind that its item names:

- `term`: a name from the code, such as a function, a field or a file, that
  the explanation uses before it says in words what the name is, or a term
  that it uses without saying what it means
- `unmatched`: a sentence about the code that no snippet beside it bears
  out, or a snippet that does not show what its sentence claims
- `false`: a statement that the code contradicts, or a snippet that is not
  the code at the `path:line` it names, contradicted by that place
- `gap`: a place where the input jumps from one snippet to the next, and you
  could not say how it got there
- `plain`: a sentence you had to read twice
- `stop`: any other question you had to stop at and found no answer to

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

`<sections>` counts the headed sections of the explanation, and `<snippets>`
the snippets of code it shows. `<line>` is a line of the explanation. Write
one line per row, sorted by line. An explanation where you stopped nowhere
gets the one line `<explanation> | no stops`.
