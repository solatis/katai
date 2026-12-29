Settle every open design choice of the unit now, before you write the brief. The
plans come after this step and build on these choices.

1. Find the choices. Go through the work items of the unit, and list each choice that
   the code of a work item will rest on. Look for these in particular:
   - a choice that you made yourself and that neither the owner nor a document of the
     repository settles
   - a choice on which two sources disagree, or a source and the code
   - a choice that is expensive to undo once code exists, such as the format of a
     message between programs, a name that a user outside the repository reads, a key
     of a configuration, the layout of files on disk, or a new dependency
   - a simpler solution that nobody gave a reason against

   Leave out a choice that the owner already made, that a fact of the code settles,
   that belongs to work after this unit, that is only about wording, or whose answer
   changes nothing that this unit builds.

2. Check two special cases:
   - If the unit repairs a failure whose cause is still unknown, there is a choice
     between two ways to start: make the failure visible first, for example with a
     line in a log, or wait for more evidence. Never present a guess as the cause.
   - If the unit may belong on another branch than the base branch of the repository,
     its base is a choice too. The answer holds for this unit alone.

3. Settle each choice by the rules on answering and asking below: answer the ones that
   you are confident of, and ask the owner about the rest. Put one choice into each
   question. If well-known software of the same kind has solved the problem, make its
   way one of the options.
4. Write the owner one message with your questions and, below them, each choice that
   you settled yourself, with its reason. If you settled a choice and have no
   question, write the message all the same and go on without waiting for a reply. If
   there was no choice at all, write no message.
5. Keep each answer in your context, with its date and with who gave it: the owner or
   you. A later step writes them into the brief, so do not write them into a file now.
   No command of katai takes them either, so do not look for one.
   - If the owner leaves a choice to you, keep your recommendation, marked as your
     proposal.
   - If the owner says how a later step or stage is to run, such as which review to
     leave out, write those words into `brief.md` at once, and create the file if it
     does not exist. The introduction to the run says why.

If an answer changes what a work item is, take the entry for a new direction under
"Next". Take the entry for settled choices once no choice is open, also if there was
none to begin with.
