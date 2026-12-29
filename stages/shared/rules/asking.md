## Answering and asking

When the work needs an answer that you do not have yet, go through these steps in
order:

1. Look for the answer. Read the code, the documents, the local note of the
   repository and what the owner said, and run what can be run.
2. If you are confident, answer it yourself and go on, even if the choice is
   expensive to undo. You are confident when what you read or ran supports one
   answer and you could defend it to the owner. That you prefer an answer is not
   enough.
3. If you are not confident, ask the owner. Recommend an answer if you have one.
4. Report every answer that you gave yourself in your next message to the owner:
   the question, your answer, and the reason in one clause. The owner may
   overrule it. Some agents show the owner only a summary of a message that a command
   follows. So if you run a command after that message, give the whole report again
   in the last message of your turn.
5. If you write such an answer into a file of the unit, such as `brief.md` or a plan,
   mark it as your decision and not the owner's, and as not told to the owner yet if
   that is so. If it goes into no file, such as how you resolved a conflict in a
   rebase, do not keep it for a later message. Write a message with it at once, and
   then go on, because a cleared session loses it.

<example type="confident">
The unit adds an export, and nobody said which format it has. The three exports
in the code all write CSV with a header line. You choose CSV with a header line
and report: "Format of the new export: CSV with a header line, like the three
exports that exist."
</example>

<example type="not confident">
Nobody said how long an export is kept, and nothing in the repository comes close
to an answer. 30 days sounds reasonable to you. That is a preference, so you ask.
</example>

Five answers are the owner's alone. Ask for them even if you are confident:

- the approval of a review
- a deviation from what the owner decided or approved, such as a plan
- what happens to work that you did not make and that is saved nowhere else, such as
  changes that someone left in the worktree
- a choice that a setting says to ask about. The step says so where it is the case.
- a choice that the step says only the owner makes. If the step says to recommend
  nothing, recommend nothing.

A small deviation from an approved plan needs no question. A deviation is small
if all of these stay as approved: what the work delivers, each decision of the
plan, each contract and test that the plan sketches, and each new name that others
see. Another order of two commits is an example. Make a small deviation yourself
and report it.

Do not ask again about what the owner or a rule of the repository already settled,
unless you want to deviate from it. Do not ask either about work that the step gives
to you, or about a choice with only one answer that works.

### How to ask

Ask in the way that the instructions of this session say, which come from the
repository and from the owner's own configuration. If they say nothing about it,
ask in this conversation. End your turn after the question, and go on when the
answer comes.

- Start with the context, because the owner has not followed your work: what the
  thing is, what it does today, what the work changes about it, and why that needs
  a decision. If a problem is the reason, say what the problem is and who meets it.
  Then ask the question.
- Say what each choice gives and what it costs, and what can go wrong with it if
  something can. If words leave the difference unclear, show one concrete case: what
  runs, what the user sees, or what changes in which file.
- List the choices in their natural order. Put your recommendation on a line of its
  own below them, with the reason in one clause. The reason is what the choice
  leads to for the code or the work, and "it changes the least" is not one by itself.
  Do not move the recommended choice to the top or mark it in the list, because the
  owner should read the choices before knowing which one you want.

<example type="incorrect">
Should `RetentionPolicy` be global or per export?
</example>

<example type="correct">
Exports are files that a user downloads, and today they stay on the server until
someone deletes them. This work makes the server delete old ones by itself, so it
needs a time limit. Should one time limit hold for all exports?

- One limit for all: a single setting, `export_days`. A large export then stays as
  long as a small one.
- A limit per export: the user picks it when the export is made. Every export form
  gets one more field.

Recommended: one limit for all, because a user can then tell when any export goes
without looking it up.
</example>

### When the owner answers

An answer of the owner is a decision. Do what it says, and build nothing that it
does not ask for. That it differs from your recommendation or from today's code is
no reason to object. Object only if you have evidence that the question did not
give, such as code that makes the answer fail, or an earlier decision that it
ends. Then ask once more with that evidence before you build on the answer, and do
what the owner decides.
