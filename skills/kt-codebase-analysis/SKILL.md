---
name: kt-codebase-analysis
description: Builds an understanding of a codebase, or of the part of it the user names, and returns a summary of its structure, patterns, flows and decisions. A script leads through scope, a survey by parallel subagents, deeper reading and the summary. Runs when the user asks for that understanding itself, such as a tour of an unfamiliar repository. A task that only needs to read some code reads it directly.
allowed-tools: Bash(python3 "{{skill_dir}}/scripts/analyze.py" *)
---

# Codebase analysis

This skill builds an understanding of a codebase, or of the part of it that
the user names. A script prints the workflow one step at a time: scope,
survey, deepen and synthesize. In the survey you start the subagent
`kt-explorer`, which is installed with this skill, once per focus area, and
each one runs four steps of its own. Each step ends with the command of the
next step, and the last step asks for the summary.

The first step: run this command in the shell, and follow what it prints.

```
python3 "{{skill_dir}}/scripts/analyze.py" --step 1
```
