---
name: katai-standards
description: The defaults of katai for names, code, tests, comments, documents and where knowledge is written down, one rule file per subject. Load it before you give a thing a name, design or write code, list or write tests, write or change a comment or a document, write down a rule, a reason or a decision, or add, rename or remove a file in a folder that has an index.
---

# The standards

A standard is a rule file in this folder, and each file holds the rules of
one subject. Open the file of a subject before you do work of that subject.

| File           | Open it                                                                                                                                                                                                                        |
| -------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `names.md`     | before you give a thing a name, in code or in a plan                                                                                                                                                                           |
| `code.md`      | before you design or write code                                                                                                                                                                                                |
| `tests.md`     | before you list or write tests                                                                                                                                                                                                 |
| `comments.md`  | before you write or change a comment, also in a script or a configuration file                                                                                                                                                 |
| `documents.md` | before you write or change a document of the repository                                                                                                                                                                        |
| `knowledge.md` | before you write down a rule, a reason, a decision or the meaning of a word, before you add or move a document, and before you add, rename or remove a file in a folder that has an index of its files, such as an `AGENTS.md` |

## The rules are defaults

Each rule of these files is a default. Where two rules differ, the one that
stands higher in this list holds:

1. A rule that the repository states in writing.
2. The local note.
3. An instruction that the owner gave their agent for every repository.
4. The default of these files.

A rule of the repository holds also where it does not mention the default.
Follow the repository's rule, and do not ask which of the two holds.

A repository states a rule in writing where one of its documents says the
rule to those who change the repository. Such a document is, for example, an
instruction file for coding agents, the README of a folder or a contributing
guide. A comment in the code states no rule.

The local note is the file in which katai keeps the owner's answers on how
they work in one repository, and the introduction to a run names its path.
It stands above an instruction for every repository, because it was written
for this repository.

What the code of a repository merely does is no rule, however often the code
does it. The one exception is a default that itself says that the project's
convention holds, or that names a tool without choosing one. The code then
shows which convention or tool the project has, and the rule that asks for it
is still the default.

Each rule has a title, so that a repository can name the default that it
departs from. A departure cites the title, as
`the rule "<title>" of <file> of the standards`.

## What a change is held to

A change is held to the rule files in the lines that it adds or rewrites, in
every repository. Some rules ask for more than those lines, and that is part
of the change too. The code that the new lines replace is deleted, and a
rename is made in every place that uses the name.

A defect that was there before the change, such as a false comment, a poor
name or code that nothing reaches, is repaired in a commit of its own, apart
from the commits of the change. Such a repair is a cleanup. Where the repair
is too large for one such commit, it becomes a ticket. Code or a test that
works does not become a defect only because it is older than a rule, or
because you would have built it in another way.

Some rules name a kind of tool or a form without choosing one, such as a
library that draws the inputs of a test, or the place where a language keeps
its tests. Take the one that the files of the repository already use.
