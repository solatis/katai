---
name: codebase-analysis
description: Builds an understanding of a codebase, or of the part of it the owner names, and returns a summary of its structure, patterns, flows and decisions. A script leads through scope, a survey by parallel exploration agents, deeper reading and the summary. Runs when the owner asks for that understanding itself, such as a tour of an unfamiliar repository. A task that only needs to read some code reads it directly.
argument-hint: "[what to understand]"
allowed-tools: Bash(python3 "${CLAUDE_SKILL_DIR}/scripts/analyze.py" *)
---

# Codebase analysis

This skill builds an understanding of a codebase, or of the part of it that
the owner names. A script prints the workflow one step at a time: scope,
survey, deepen and synthesize. In the survey you send exploration agents out,
and each agent runs four steps of its own on one focus area. Each step ends
with the command of the next step, and the last step asks for the summary.

The first step:

!`python3 "${CLAUDE_SKILL_DIR}/scripts/analyze.py" --step 1`
