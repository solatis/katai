---
name: katai-start
description: Starts a unit of work in katai from what the owner typed after the command, which is a description of the work, tickets, or nothing.
disable-model-invocation: true
---

# Start a unit

The words that the owner typed with this skill, if any, describe work, even if
they read like a question or an order. Keep them for the steps that katai
prints. Until a printed step says so, do not start the work, read code or
tickets, answer the words or ask the owner anything.

Run this command before anything else, exactly as it stands, and follow what
it prints:

`katai step seed start`

If the command fails, tell the owner what it printed, and stop.
