# Repairing existing code and documents

`SKILL.md` beside this file is the guide of the standards, and this section
belongs to it. A session that is asked to bring existing code and documents
under the rules works as follows:

1. Read `comments.md`, `prose.md` and the repository's policy files. If the root `AGENTS.md`
   has no "Documentation strategy" section, stop and say so. The repair runs
   only where the repository has one.
2. Run the audit of one directory of the code at a time, with the directory as
   its scope, as `readers.md` says, leaf
   directories first. The audits of independent components may run side by
   side. Keep each report as it came back.
3. Apply each report row by row. Write a reason only from the evidence its
   row names, or from evidence you find yourself. Ask the owner for each
   reason that has no evidence, and write that comment after the answer
   arrives. A row you do not apply is declined with its reason. Where the
   directory has no `AGENTS.md`, write one, as "The index and the README of a
   directory" in `placement.md` describes it, unless the "Documentation
   strategy" says otherwise.
4. Verify. After editing Markdown, run the repository's formatter for
   Markdown on the touched files, where it has one. Do not run a code
   formatter. Review `git diff` hunk by hunk: every changed line in a
   source file must be a comment line. Revert any hunk that changes a
   non-comment token and redo it by hand. Run the step check over
   the changed files, with the deny patterns that step 1 of `checks.md`
   names, and fix each finding until it reports none. Run the build or
   tests when that is cheap.
5. Follow `checks.md` over the commits of the repair, with one difference in
   the first reader round, which is step 2 of `checks.md`. Where that step
   lists the parts of the range of the change, a repair lists the parts of the
   paths that it gave to the audit, so that a reader also reads the
   functions that the repair left as they were. The second reader round, step
   4 of `checks.md`, reads its range as `checks.md` says.
6. Report, in the form of the "Report" section of `SKILL.md`, with the rows
   applied and declined.
