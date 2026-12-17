# 0021. A stage hands its session over to a fresh one

Date: 2026-12-03

## Context

The seed reads widely before it writes its report: the context load, the
scouts' answers, the challenge round. Since
[0020](0020-the-seed-hands-its-unit-to-the-plan-stage.md) the plan stage
runs in the same session, so it carries all of that, although its frame
says that the conversation is no source of state and the report is its
whole input. The owner asked how katai could use a context handover between
the seed and the plan stage, for token efficiency, as the first use of a
handover in katai (owner, 2026-12-03).

The handover plugin for Claude Code,
[solatis/claude-code-handover](https://github.com/solatis/claude-code-handover),
gives a session the tool `mcp__handover__handover`. It takes a text,
replaces the conversation with nothing, and submits the text as the next
prompt. The call must be the only and last action of a response, and the
tool works only in the main conversation. A swap that fails leaves the text
in the prompt box. A `claude -p` run is not supported (owner, 2026-12-03).

## Decision

A stage hands its session over to a fresh one where its work is done and the
next stage reads its input from disk. The seed, the plan stage, the build and
the postmortem stage each end with a step `handover`, which opens the next
stage in a fresh session where the session has the handover tool (owner,
2026-12-03):

- the seed, after its report, hands the unit to the plan stage;
- the plan stage, after the approval of its plans, hands the unit to the
  build;
- the build, after the build-stage message, its report to the owner, of a unit
  whose plans all read `Status: reviewed` and whose heads are all green, hands
  the unit to the postmortem stage;
- the postmortem stage, when the unit's postmortem ends, hands the unit to
  the merge, which hands nothing over
  ([0024](0024-the-postmortem-is-a-stage-of-its-own.md)).

- The installer, for Claude Code, checks the plugin, offers to install it,
  and records its tool in the manifest, or none
  ([0017](0017-katai-is-installed-by-its-own-installer.md)). It also writes
  the permission rules of the skills' `allowed-tools` lines into the
  settings, because after a handover no skill is open and its
  `allowed-tools` approve nothing (owner, 2026-12-03).
- `handover_tools.py` of kt-standards reads the recorded tools, and the step
  script of each stage that hands over prints its step `handover` with the
  handover's template only where a tool is recorded. The session checks its own
  tools: where it has the tool it hands over, and else it goes on in the same
  session. A script cannot see the session's tools, and a plugin may be
  disabled after the install, so the session's tool list decides (owner,
  2026-12-03).
- A manifest of another shape stops the stage that reads it, at once and
  before its work. It means a broken install, which is repaired before a
  stage hands over, so it shows at the start and not after a whole build
  (owner, 2026-12-03). The Stop names the manifest's path, and the stage cuts
  its reason at the length of a stop line, which the short path of an
  install fits.
- The session writes the handover itself, because the step script cannot know
  all that this session holds. The step names what the handover must hold,
  with the values that the step script has: for the seed, the unit, the
  checkout, the report's path, the unit's folder, the work items of the
  report and the leftovers; for the plan stage, the unit, the checkout, the
  unit's folder and the message that the plan stage writes after the
  approval; for the build, the unit, the checkout, the unit's folder and the
  build-stage message, the build's report to the owner on each pull request
  of its run; for the
  postmortem stage, the unit, the checkout, the unit's folder and the line for
  the owner that its step `after`, the step after the postmortem ends, writes
  on how the unit's postmortem ended. It suggests what may help, such as what
  the owner was already told and where (owner, 2026-12-03).
- The handover ends with a block that the step prints and the session copies
  word for word. It tells the next turn that it must show the owner the
  message and run the next stage's script for the unit before anything
  else, by the path that the written permission rules approve (owner,
  2026-12-03).
- A fact that the next stage needs goes into its state on disk first, never
  only into the handover: the seed report for the plan stage, the plans for
  the build and the merge, and for the postmortem the unit's record in the
  unit's folder, which the build writes with `Status: waiting`. A stage that
  the owner types
  later reads only that state (owner, 2026-12-03).
- The stage's message to the owner goes into the handover, and the next turn
  shows it, because the swap removes this session's reply from view (owner,
  2026-12-03).
- `install.py`, `README.md` and the decision records name the plugin and its
  repository, and no stage text does (owner, 2026-12-03).

## Rejected alternatives

- Reading a manifest of another shape as one that records no tool, so that
  the session goes on without a handover. Rejected by the owner: the broken
  install would show only after the stage's work (owner, 2026-12-03).
- Wording per agent that the installer writes into a stage text. The plugin
  is not the agent, and record 0016 rejected a text rendered per agent
  (owner, 2026-12-03).
- Leaving the mapping to the owner's own configuration, with katai naming
  only the verb. The owner preferred that katai detect the plugin and feed
  the stage the tool's name, so that a user without such a rule gets the
  handover too (owner, 2026-12-03).
- A handover text that the step script writes whole. It cannot know what of
  the session is relevant (owner, 2026-12-03).
- A closing instruction in the session's own words. The call of the plan
  stage is the one instruction whose loss breaks the chain.
- The seed's reply sent to the owner's review channel before the swap. The
  handover holds it in one place, and a failed swap keeps it in the prompt
  box.
- A step script that runs `claude plugin list` at each handover. A stage
  script would then name a coding agent, and the session's tool list still
  decides.
- Looser `allowed-tools` lines instead of written rules. They approve and
  restrict nothing, and they hold only while their skill is open.

## Consequences

- The plan stage starts from the report and the handover, without the
  seed's exploration in its context.
- The seed's message to the owner reaches the owner only from the next turn,
  and a swap that fails leaves it in the handover in the prompt box, which
  the owner sends.
- The handover's quality rests on the session that writes it, apart from
  its closing block. A fact that the report lacks is lost to a plan stage in
  a cleared session, whatever the handover held, which the rule that such a
  fact goes into the report first answers.
- Only Claude Code has a handover tool that katai knows, and Codex and pi go
  on in the same session.
- The written permission rules approve katai's scripts in every Claude Code
  session.
- Each stage that hands over has a step `handover` of its own, and the
  installer needs no change for it, because the rules come from every
  skill's `allowed-tools` lines.
