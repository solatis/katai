The owner overruled the failed check of {{issue}} on head {{head}}, and the
merge state of the fresh read is `BLOCKED` for that check. An overrule of
threads, or of a check that the host does not block on, needs no admin
override, and this part is not printed for it.

- Under a squash or a merge commit, land it by the command of the skill
  that takes the merge, with the host's admin override. Tell the owner that
  the admin override also passes every other protection of the base.
- Under a fast-forward, land nothing. Tell the owner that a push has no
  admin override, so the owner pushes the base or changes the style.
- A refusal of the host, such as for an owner without admin rights, is a
  stop. Report it.
- After a merge with the admin override, go on with every step of the
  merge style above that follows its merge command, such as the check of
  the merge, the retarget and rebase of the children, and the cleanup.
