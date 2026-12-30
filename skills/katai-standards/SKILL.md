---
name: katai-standards
description: The defaults of katai for names, code and tests, one rule file per subject. Open the file of a subject before you do work of that subject.
---

# The standards

A standard is a rule file in this folder, and each file holds the rules of
one subject. Open the file of a subject before you do work of that subject.

| File       | Open it                                              |
| ---------- | ---------------------------------------------------- |
| `names.md` | before you give a thing a name, in code or in a plan |
| `code.md`  | before you design or write code                      |
| `tests.md` | before you list or write tests                       |

## The rules are defaults

Each rule of these files is a default. Where a rule that the repository
states in writing differs from a default, the repository's rule holds, also
where it does not mention the default. Follow the repository's rule, and do
not ask which of the two holds.

A repository states a rule in writing where one of its documents says the
rule to those who change the repository. Such a document is an instruction
file for coding agents, the README of a folder or a contributing guide. A
comment in the code states no rule.

An instruction that the owner gave their agent for every repository wins over
a default too, and it gives way to a rule of the repository. The note that
katai keeps for the repository stands in the same place. Where the note and
such an instruction differ, the note holds, because it was written for this
repository.

What the code of a repository merely does is no rule, however often the code
does it. The one exception is a default that itself says that the project's
convention holds.

Each rule has a title, so that a repository can name the default that it
departs from. A departure cites the title, as
`the rule "<title>" of <file> of the standards`.

## What a change is held to

A change is held to the rule files in the lines that it adds or rewrites, in
every repository. What a rule has follow from those lines elsewhere is part
of the change, such as the end of a piece that they replace, or a rename in
every place. A defect that was there before the change becomes a cleanup
of its own, or a ticket where it is larger. Code or a test that works is no
defect because it is older than a rule, or because you would have built it in
another way.

How a language or a project spells a rule, such as the library that draws the
inputs of a test, is read from the tree.
