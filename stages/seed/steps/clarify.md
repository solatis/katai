The plans are written after this step, and they carry the approach that the
owner wants. So put each open design choice of the unit to the owner now, while
nothing is written yet. Go through the work items of the unit, and look for
the choices that the code of each one rests on.

Ask about a choice where one of these holds:

- You made the choice yourself, and neither the owner nor a document of the
  repository settles it.
- Two sources disagree about it, or a source disagrees with the code.
- It is expensive to reverse once code exists. Examples are the format of a
  message between programs, a name that a user outside the repository reads, a
  key of a configuration, the layout of files on disk, and a new dependency.
- A solution with fewer concepts exists, and no source says why it was not
  taken.

These get no question:

- a choice that the owner already made
- a choice that a fact of the code settles
- a choice that belongs to work after this unit
- a choice between two wordings
- a question whose answer changes nothing that this unit builds

Put one choice into each question, and say of each option what it gives and
what it costs. Where well-known software of the same kind has solved the same
problem, make its way one of the options.

Ask these two as well, where they apply:

- Where the unit repairs a failure whose cause is still unknown, ask whether
  the unit first makes the failure visible, such as by a line in a log, or
  waits for more evidence. Never present a guess as the cause.
- Where the unit may belong on another branch than the base branch of the
  repository, ask which branch it is based on. The answer holds for this unit
  alone.

Keep each answer in your context, with its date and as the owner's decision.
You write the answers into the brief at the step that writes it, which follows
once every choice is settled. Until then, write them into no file, and pass
none of them to katai, because no command takes one. Where the owner also says
how a later step or stage is to run, such as which review to leave out, write
those words into `brief.md` at once, as the introduction to the run says, and
make the file where the unit has none yet. Where the owner leaves a choice to you, keep your recommendation and mark it as your
proposal.

Where an answer changes what a work item is, take the entry for a new direction
under "Next". Take the entry for settled choices once no choice is open, also
where there was none to ask about.
