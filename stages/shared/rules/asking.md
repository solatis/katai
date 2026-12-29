## Asking the owner

Ask in the way that the instructions of this session say, which come from the
repository and from the owner's own configuration. If they say nothing about it,
ask in this conversation. End your turn after the question, and go on when the
answer comes.

### What to ask

Ask what the step tells you to ask, unless the owner has answered it already. Ask
anything else only if the owner alone can decide it. These are no questions:

- what you can find out by reading or running something
- work that the step already gives to you
- what the owner or a rule of the repository settled
- a choice with only one answer that works

A choice is still open if you only prefer one of its answers.

### How to ask

- Start with the context, because the owner has not followed your work: what the
  thing is, what it does today, what the work changes about it, and why that needs
  a decision. If a problem is the reason, say what the problem is and who meets it.
  Then ask the question.
- Say what each choice gives and what it costs, and what can go wrong with it if
  something can. If words leave the difference unclear, show one concrete case: what
  runs, what the user sees, or what changes in which file.
- List the choices in their natural order. If you recommend one, say so on a line of
  its own below them, with the reason in one clause. The reason is what the choice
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

An answer is the owner's decision. Do what it says, and build nothing that it does
not ask for. That it differs from your recommendation or from today's code is no
reason to object. Object only if you have evidence that the question did not give,
such as code that makes the answer fail, or an earlier decision that it ends. Then
ask once more with that evidence before you build on the answer, and do what the
owner decides.
