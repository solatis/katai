# 0043. A glossary defines the words that can be got wrong

Date: 2027-01-01

## Context

The code and the documents had two words for several things: a worktree was also
a checkout, a finding was also a row, a run was started and begun, and a pull
request was merged and landed. The overview defined the words that an owner needs
and the stages document those of the stages, and no document said which of two
words to use. The owner asked for a document that tracks the
standard terms.

## Decision

- **`doc/glossary.md` defines the words of katai**, each once. No other document
  defines such a word again. One whose reader needs the meaning links to the
  glossary.
- **A word goes in where two things hold** (owner, 2027-01-01: "Words that can be
  got wrong"). Someone who knows the field could get it wrong, because katai means
  something narrower or picked it among several words that fit. And it is used in
  more than one place, such as two modules, or code and a document.
- **For a thing of git, katai uses git's word with git's meaning.** The same holds
  for the words of the code host, of Rust and of its libraries. The glossary lists
  such a word only where there is a choice.
- **An entry says where the word holds**, such as "checks" or "everywhere". This
  keeps a finding of a check apart from a diagnostic of the linter. It also has one
  sentence on what the word means, an example, and the words that are not used for
  it.
- **A change that brings in or replaces such a word edits the glossary in the same
  commit.**

## Rejected alternatives

Each was rejected by the owner, who picked the rule above instead (owner,
2027-01-01).

- **Only katai's own concepts**, such as a unit and a stage. A choice between two
  common words, such as "start" and not "begin", would drift again.
- **Every word that names a type.** The glossary would have hundreds of entries
  that repeat the doc comments.

## Consequences

- Whoever adds a word has to judge whether it belongs in the glossary. No program
  checks it.
- The words that only the stages need stay in [the stages
  document](../stages.md), which describes them together with what the stages do
  with them.
