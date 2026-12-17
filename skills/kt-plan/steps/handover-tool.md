## Hand the session over

A handover replaces this conversation with a text that you write, and the
next turn starts from that text alone, in a fresh session of the same owner.
The install of katai recorded the tool that does it, one entry per agent
in the form `<tool>` (<agent>): {{handover_tools}}. The entry of the agent
you run in names your tool. Where that tool is among your tools, write the
handover and call the tool with it, as the only and last call of your
response. Write no message to the owner before the call. The call replaces
the conversation, so the owner would not see that message, and the next
turn shows the owner the message instead.

The handover holds:

- the unit's slug, `{{unit}}`, and the checkout, {{checkout}};
- the path of the unit's folder, {{unit_folder}};
- the plan-stage message;
- two or three sentences on what the unit is, from the Outcome section of
  the plans.

It may also hold what this session knows and the plans do not need: what the
owner was already told or asked, and where, such as a thread of the owner's
review channel, so that the build asks nothing twice and shows its reviews in
the same place. It may hold what the owner said about how to work that no
instruction file holds. It holds no fact that the build needs beyond where to
find it, the unit, the checkout and the unit's folder, because the build reads
every such fact from the plans.

It ends with this block, word for word:

```
NEXT -- you MUST do this now, before anything else:
1. Show the owner the plan-stage message that this handover holds above.
2. Run this command. It opens the build stage (kt-build) for the unit
   `{{unit}}`:
   python3 "{{resolved_build_script}}" open --unit {{unit}}
3. Follow what it prints. From there the build stage's frame holds. Do not
   build, edit or ask anything before you have run this command.
```

Correct: the handover names the unit, the checkout and the unit's folder,
gives the plan-stage message with two work items, says in two sentences that
the unit makes uploads retry, says that the plans were approved in a thread
of the owner's review channel, and ends with the block.

Incorrect: the owner named a reviewer in the review of the plans, the
handover carries that login, and no plan's `Reviewer:` line does, so a build
in a cleared session opens the pull request without a reviewer. Or: the
handover ends with "continue with the build", and the next turn reads the
plans and the code before it runs the build stage.

Where the tool is not among your tools, go on in this session as the next
section says.
