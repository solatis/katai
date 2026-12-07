## Hand the session over

A handover replaces this conversation with a text that you write, and the next
turn starts from that text alone, in a fresh session of the same owner. The
install of katai recorded the tool that does it. Each entry of this list names
one tool in backticks and its agent in brackets: {{handover_tools}}. The entry
of the agent you run in names your tool. Where that tool is among your tools,
write the handover and call the tool with it, as the only and last call of
your response. Write no message to the owner before the call, because the
handover carries the message. The call replaces the conversation, so the
owner would not see that message, and the next turn shows it to the owner
instead.

The handover holds:

- the unit's slug, `{{unit}}`, and the checkout, {{checkout}};
- the path of the unit's folder, {{unit_folder}};
- the message for the owner.

It may also hold what this session knows and the plans do not need: what the
owner was already told or asked, and where, such as a thread of the owner's
review channel, so that the merge asks nothing twice and reports in the same
place. It may hold what the owner said about how to work that no instruction
file holds. Of the facts that the merge needs, it holds only the unit, the
checkout and the unit's folder, because the merge reads every other fact from
the plans and from GitHub.

It ends with this block, word for word. The block names the merge's script by
its path without `..`, because the next turn opens no skill, and the
permission rules that the install wrote approve that path.

```
NEXT -- you MUST do this now, before anything else:
1. Show the owner the line on the postmortem of `{{unit}}` that this
   handover holds above.
2. Run this command. It opens the merge stage (kt-merge) for the unit
   `{{unit}}`:
   python3 "{{resolved_merge_script}}" open --unit {{unit}}
3. Follow what it prints. From there the merge stage's frame holds. Do not
   merge, edit or ask anything before you have run this command.
```

Correct: the handover names the unit, the checkout and the unit's folder,
gives the line that the record of the unit lists two lessons, says that the
reviews were approved in a thread of the owner's review channel, and ends
with the block.

Incorrect: the handover ends with "continue with the merge", and the next
turn reads the pull requests before it runs the merge stage.

Where the tool is not among your tools, go on in this session as the next
section says.
