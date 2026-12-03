## Hand the session over

A handover replaces this conversation with a text that you write, and the next
turn starts from that text alone, in a fresh session of the same owner. The
install of katai recorded the tool that does it. Each entry of this list names
one tool in backticks and its agent in brackets: {{handover_tools}}. The entry
of the agent you run in names your tool. Where that tool is among your tools,
write the handover and call the tool with it, as the only and last call of
your response. Write no message to the owner before the call, and do not post
the build-stage message that the step `message` wrote, because the handover
carries it. The call replaces the conversation, so the owner would not see
that message, and the next turn shows the owner the build-stage message
instead.

The handover holds:

- the unit's slug, `{{unit}}`, and the checkout, {{checkout}};
- the path of the plans folder, {{plans_folder}}, and the path of the lessons
  folder, {{lessons_folder}};
- the build-stage message;
- where the owner's review channel keeps the reviews of the unit, such as a
  thread, because the postmortem reads the owner's remarks there;
- two or three sentences on what the unit is, from the Outcome section of
  the plans.

It may also hold what this session knows and the plans do not need: what the
owner was already told or asked, so that the postmortem and the merge ask
nothing twice and report in the same place. It may hold what the owner said
about how to work that no instruction file holds. Of the facts that the
postmortem and the merge need, it holds only the unit, the checkout, the
folders and where the reviews are. The postmortem reads every other fact from
the lessons folder and the owner's review channel, and the merge from the
plans and from GitHub.

It ends with this block, word for word. The block names the postmortem's
script by its path without `..`, because the next turn opens no skill, and the
permission rules that the install wrote approve that path.

```
NEXT -- you MUST do this now, before anything else:
1. Show the owner the build-stage message that this handover holds above.
2. Run this command. It opens the postmortem stage (kt-postmortem) for the
   unit `{{unit}}`:
   python3 "{{resolved_postmortem_script}}" open --unit {{unit}}
3. Follow what it prints. From there the postmortem stage's frame holds. Do
   not merge, edit or ask anything before you have run this command.
```

Correct: the handover names the unit, the checkout, the plans folder and the
lessons folder, gives the build-stage message with two pull requests, says in
two sentences that the unit makes uploads retry, says that the reviews were
approved in a thread of the owner's review channel, and ends with the block.

Incorrect: the owner named a release line for one issue in its review. The
handover carries the release line, but the plan's `Lands on:` line, which
lists the branches that the issue lands on, does not name it. A merge in a
cleared session then lands the issue on the base alone. Or: the handover ends
with "continue with the postmortem", and the next turn reads the owner's
remarks before it runs the postmortem stage.

Where the tool is not among your tools, go on in this session as the next
section says.
