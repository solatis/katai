The repository has no CI. Run the build, lint and tests that the instruction
files name for the touched area on the pushed head of {{work_item}}, and keep
their result for the build-stage message. A work item without CI ends only
when these local checks passed on its reviewed head, so they run again on a
head that a redirect or the remarks of an approval changed.
