Put every open design choice of the unit to the owner now, before anything is written.
The plans come after this step, and they carry the approach that the owner wants.

1. Find the choices. Go through the work items of the unit, and look for the choices
   that the code of each one rests on. A choice needs a question if one of these holds:
   - You made the choice yourself, and neither the owner nor a document of the
     repository settles it.
   - Two sources disagree about it, or a source disagrees with the code.
   - It is expensive to undo once code exists, such as the format of a message between
     programs, a name that a user outside the repository reads, a key of a
     configuration, the layout of files on disk, or a new dependency.
   - A solution with fewer concepts exists, and no source says why it was not taken.

   Do not ask about a choice that the owner already made, that a fact of the code
   settles, that belongs to work after this unit, that is only about wording, or whose
   answer changes nothing that this unit builds.

2. Add these two questions, if they apply:
   - If the unit repairs a failure whose cause is still unknown, ask whether the unit
     first makes the failure visible, for example with a line in a log, or waits for
     more evidence. Never present a guess as the cause.
   - If the unit may belong on another branch than the base branch of the repository,
     ask which branch it is based on. The answer holds for this unit alone.

3. Ask the questions, with one choice in each. If well-known software of the same kind
   has solved the same problem, make its way one of the options.
4. Keep each answer in your context, with its date and as the owner's decision. A later
   step writes them into the brief, so do not write them into a file now, and do not
   pass them to katai, because no command takes one.
   - If the owner leaves a choice to you, keep your recommendation, marked as your
     proposal.
   - If the owner says how a later step or stage is to run, such as which review to
     leave out, write those words into `brief.md` at once, as the introduction to the
     run says. Create the file if the unit has none yet.

If an answer changes what a work item is, take the entry for a new direction under
"Next". Take the entry for settled choices once no choice is open, also if there was
none to ask about.
