## Hand the session over

A handover replaces this conversation with a text that you write, and the
next turn starts from that text alone, in a fresh session of the same owner.
The install of katai recorded the tool that does it: {{handover_tools}}.
Where that tool is among your tools, write the handover and call the tool
with it, as the only and last call of your response. Write no message to the
owner before the call, because the call replaces it, and the next turn
gives the owner that message.

The handover holds:

- the unit's slug, `{{unit}}`, and the checkout, {{checkout}};
- the path of the seed report and of the unit's folder;
- the owner's message, with the report's path, the work items and the
  leftovers above;
- two or three sentences on what the unit is, from the report's Brief.

It may also hold what this session knows and the report does not need: what
the owner was already told or asked, and where, such as a thread of the
owner's review channel, so that the next turn does not ask again; and what
the owner said about how to work that no instruction file holds. It holds no
fact that the plans need, because that fact is in the report.

It ends with this block, word for word:

```
NEXT -- you MUST do this now, before anything else:
1. Show the owner, in one message, the report's path, the work items and the
   leftovers above.
2. Run this command. It opens the plan stage (kt-plan) for the unit
   `{{unit}}`:
   python3 "{{resolved_plan_script}}" open --unit {{unit}}
3. Follow what it prints. From there the plan stage's frame holds. Do not
   plan, edit or ask anything before you have run this command.
```

Correct: the handover names the unit, the report's path and the unit's
folder, gives the owner's message with two work items and one leftover, says
in two sentences that the unit makes uploads retry, says that the owner's
question on the retry limit went to the owner's review channel and was
answered, and ends with the block.

Incorrect: the handover holds the retry limit that the owner chose, and the
report does not, so a plan stage in a cleared session plans without it. Or:
the handover ends with "continue with planning", and the next turn reads the
code again before it runs the plan stage.

Where the tool is not among your tools, go on in this session as the next
section says.
