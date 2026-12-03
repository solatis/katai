## Hand the session over

A handover replaces this conversation with a text that you write, and the next
turn starts from that text alone, in a fresh session of the same owner. The
install of katai recorded the tool that does it. Each entry of this list names
one tool in backticks and its agent in brackets: {{handover_tools}}. The entry
of the agent you run in names your tool. Where that tool is among your tools,
write the handover and call the tool with it, as the only and last call of
your response. Write no message to the owner before the call, and do not post
the closing lines, because the handover carries them. The call replaces the
conversation, so the owner would not see the closing lines, and the next turn
shows them to the owner instead.

The handover holds:

- the slugs of the handed units, {{units}}, and the checkout, {{checkout}};
- the path of the lessons folder;
- the closing lines.

It may also hold what this session knows and the lessons folder does not
need: where the owner's review channel keeps the reviews of the handed units,
such as the thread of each, so that the postmortem's reader finds the
owner's remarks, and what the owner was already told. Of the facts that the
postmortem needs, it holds only the units, the checkout and the lessons
folder, because the postmortem reads every other fact from the lessons folder
and from GitHub.

It ends with this block, word for word. The block names the postmortem's
script by its path without `..`, because the next turn opens no skill, and the
permission rules that the install wrote approve that path.

```
NEXT -- you MUST do this now, before anything else:
1. Show the owner, in one message, the closing lines that this handover
   holds above.
2. Run this command. It opens the postmortem stage (kt-postmortem) for the
   unit `{{unit}}`:
   python3 "{{resolved_postmortem_script}}" open --unit {{unit}}
3. Follow what it prints. From there the postmortem stage's frame holds. Do
   not read, edit or ask anything before you have run this command.
```

Correct: the handover names the unit `cache-expiry` and the checkout, gives
the lessons folder and the closing lines with two merged pull requests, says
that the build reviews were approved in a thread of the owner's review
channel, and ends with the block.

Incorrect: the handover ends with "continue with the postmortem", and the
next turn reads the reviews before it runs the postmortem stage. Or: you start
the postmortem's reader in this session before the handover.

Where the tool is not among your tools, go on in this session as the next
section says.
