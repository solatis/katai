Make sure the builds of the base, {{base}}, and of each release line run. This
is the CI step, and the skill that the plan's `Steps:` line names for CI gets
the base and each release line with the commit pushed to it. Without such a
skill, the pushes start what the repository's CI runs on a push, and this
step starts nothing.
