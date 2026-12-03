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

The block at its end opens the postmortem of the first handed unit,
`{{unit}}`, and the postmortem's step `after` leads to the others by their
handed files.

It may also hold what this session knows and no file holds: where the owner's
review channel keeps the reviews of the handed units, such as the thread of
each, which saves the postmortem's reader a search, and what the owner was
already told. The postmortem needs no fact beyond the units, the checkout and
the lessons folder. It reads every other fact from the lessons folder, from
GitHub and from the owner's review channel.

It ends with this block, word for word. The block names the postmortem's
script by its path without `..`. The next turn opens no skill, so no
`allowed-tools` line approves its commands. The install wrote one permission
rule into the agent's settings for each pattern of each skill's
`allowed-tools` line, with the path resolved, and those rules approve the
path in that form.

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

Where the tool is not among your tools, go on in this session as the section
"Go on in this session" below says. The step prints that section after this
one in every case.
