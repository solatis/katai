#!/usr/bin/env python3
"""Print one step of the codebase-analysis workflow per run.

The lead workflow has four steps: scope, survey, deepen and synthesize. In the
survey the lead, the session that runs the skill, sends subagents out, and
each subagent runs the explore workflow on one focus area: orient, map,
extract and report. Each printed step ends with the command of the next
step. That command names this script by its absolute path, so it runs from
any working directory. The step texts name no tool, because each coding
agent names its tools for reading, searching and finding files its own way.

    analyze.py --step N [--iteration I] [--confidence C]   a step of the lead
    analyze.py explore --step N                            a step of an agent

The explorers run in the role explore, one of the roles of katai's subagents.
The survey prints a line with each installed coding agent's model for that
role. `role_models.py` of kt-standards builds that line from katai's manifest
and the user's file of models. Where the survey cannot read those files, the
script exits 2 with one line `analyze: <reason>` on stderr. The script writes
no file. """

import argparse
import os
import sys

SKILL = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
# The skill beside this one has the same relative path in the clone and in an
# install (AGENTS.md, Layout), so `role_models` of kt-standards is imported
# from its scripts folder. The installer installs every skill of the clone,
# so kt-standards is always there.
sys.path.insert(0, os.path.join(os.path.dirname(SKILL), "kt-standards", "scripts"))
from role_models import RoleError, read_model_line  # noqa: E402

# The explorers find and read, so they run on the model of the explore role.
EXPLORER_ROLE = "explore"

# The deepen step asks for more reading in this many rounds. The round after
# the last one moves on to synthesize, whatever the confidence.
DEEPEN_ROUNDS = 3

CONFIDENCE_LEVELS = ("exploring", "low", "medium", "high", "certain")

TITLES = {"lead": "CODEBASE ANALYSIS", "explore": "CODEBASE EXPLORE"}

WORKFLOW_COMPLETE = (
    "WORKFLOW COMPLETE - Return the output from the step above. Do not summarize."
)

# ---------------------------------------------------------------------------
# The steps of the lead
# ---------------------------------------------------------------------------

SCOPE = (
    "PARSE user intent:\n"
    "  - What codebase(s) are we analyzing?\n"
    "  - What is the user trying to understand?\n"
    "  - Are there specific areas of interest mentioned?\n"
    "\n"
    "IDENTIFY focus areas:\n"
    "  - Architecture/structure understanding\n"
    "  - Specific component/feature deep-dive\n"
    "  - Technology stack assessment\n"
    "  - Integration patterns\n"
    "  - Data flows\n"
    "\n"
    "DEFINE goals (1-3 specific objectives):\n"
    "  - 'Understand how [system X] processes [Y]'\n"
    "  - 'Map dependencies between [A] and [B]'\n"
    "  - 'Document data flow from [input] to [output]'\n"
    "\n"
    "DO NOT seek user confirmation. Goals are internal guidance.\n"
    "\n"
    "ADVANCE: When goals defined, proceed to SURVEY."
)

SURVEY_FOCUS_AREAS = (
    "[Focus area 1: e.g., 'authentication and session management']",
    "[Focus area 2: e.g., 'database access patterns']",
    "[Focus area 3: e.g., 'API request routing']",
    "[Focus area N: based on scope and codebase structure]",
)

# The text names the subagent `kt-explorer` by its file, because one coding
# agent starts a subagent only by the name of its file (ADR-0016). The model
# line lists each installed coding agent's model for the explore role, and the
# session passes its own agent's model when it starts each explorer
# (ADR-0018).
SURVEY_DISPATCH = """\
START ONE SUBAGENT PER FOCUS AREA, IN PARALLEL
==============================================

PARALLEL EXECUTION (MANDATORY):
    Start ALL subagents before you wait for any of them.

    CORRECT:
        [start subagent 1, subagent 2, ... subagent N] -> [wait for all]

    WRONG:
        [start subagent 1] -> [wait] -> [start subagent 2]

    FORBIDDEN: Waiting for any subagent before starting the next.

For EACH entry under AGENTS below, start the subagent `kt-explorer`. Pass
it the model that this line gives for the coding agent you run in, and pass
no model where the line gives that coding agent the session's model:

    {explore_model}

Start it with:
  - Task: Shared context + agent's unique task + MANDATORY INVOKE BLOCK (copy exactly)

TASK CONSTRUCTION RULES:
  - The MANDATORY INVOKE BLOCK must appear VERBATIM in each task
  - DO NOT reduce it to just "Command: Y"
  - The subagent needs "FIRST ACTION REQUIRED" to execute the command

NOTE: Determine 2-5 focus areas from SCOPE analysis. Each agent's unique task \
is its focus area description. The focus area goes in the subagent's task text, \
NOT as a CLI arg. The explore steps of this script refer to 'your focus area' -- \
the subagent knows it from its task.

SHARED CONTEXT (include in every subagent's task):
Analysis goals from SCOPE step:
- User intent and what they want to understand
- Identified focus areas (architecture, components, flows, etc.)
- Defined objectives (1-3 specific goals)

AGENTS:
{agents}

After ALL subagents return, process their reports as below."""

SURVEY_AGENT = """\
--- Agent {index} ---
Unique Task: {task}

MANDATORY INVOKE BLOCK - Copy VERBATIM into the subagent's task:
================================================================================
FIRST ACTION REQUIRED: Run this command in the shell before any other response.
Do NOT skip. Do NOT produce analysis first. Execute this command IMMEDIATELY.

Command: {cmd}
================================================================================
CRITICAL: Copy the block above EXACTLY. Do not paraphrase or summarize.
The subagent needs "FIRST ACTION REQUIRED" to know it must run the command."""

SURVEY_GUIDANCE = (
    "DISPATCH GUIDANCE:\n"
    "\n"
    "Single codebase, focused scope:\n"
    "  - One subagent with specific focus\n"
    "\n"
    "Large/broad scope:\n"
    "  - Multiple parallel subagents by boundary\n"
    "  - Example: frontend agent + backend agent + data agent\n"
    "\n"
    "Multiple repositories:\n"
    "  - One subagent per repository\n"
    "\n"
    "Generate focus areas based on:\n"
    "  1. User's stated understanding goals (from SCOPE)\n"
    "  2. Codebase structure (from initial observation)\n"
    "  3. Coverage of different system aspects"
)

SURVEY_PROCESSING = (
    "WAIT for the subagents' reports.\n"
    "\n"
    "PROCESS findings:\n"
    "\n"
    "STRUCTURE:\n"
    "  - Directory organization\n"
    "  - File patterns\n"
    "  - Module boundaries\n"
    "\n"
    "PATTERNS:\n"
    "  - Architectural style (layered, microservices, monolithic)\n"
    "  - Code organization patterns\n"
    "  - Naming conventions\n"
    "\n"
    "FLOWS:\n"
    "  - Entry points\n"
    "  - Request/data flow paths\n"
    "  - Integration patterns\n"
    "\n"
    "DECISIONS:\n"
    "  - Technology choices\n"
    "  - Framework usage\n"
    "  - Dependencies\n"
    "\n"
    "ADVANCE: When exploration complete, proceed to DEEPEN."
)

DEEPEN = (
    "DEEPEN understanding through direct exploration.\n"
    "\n"
    "DO NOT start subagents. Read and search the files yourself.\n"
    "\n"
    "IDENTIFY areas needing deep understanding:\n"
    "\n"
    "Prioritize by:\n"
    "  - COMPLEXITY: Non-obvious behavior, intricate logic\n"
    "  - NOVELTY: Unfamiliar patterns, unique approaches\n"
    "  - CENTRALITY: Core to user's goals\n"
    "\n"
    "SELECT 1-3 targets for this iteration:\n"
    "  - Specific component/module\n"
    "  - Particular data flow\n"
    "  - Integration mechanism\n"
    "  - Implementation pattern\n"
    "\n"
    "EXPLORE each target:\n"
    "  - Read key files directly\n"
    "  - Trace execution paths\n"
    "  - Understand data transformations\n"
    "  - Map dependencies\n"
    "\n"
    "EXTRACT understanding:\n"
    "  - How does this component work?\n"
    "  - What are the key mechanisms?\n"
    "  - How does it integrate with other parts?\n"
    "\n"
    "ASSESS confidence:\n"
    "  - CERTAIN: Goals fully understood, ready for synthesis\n"
    "  - HIGH: Strong understanding, minor gaps acceptable\n"
    "  - MEDIUM: Reasonable understanding, some questions remain\n"
    "  - LOW: Significant gaps, need more exploration\n"
    "  - EXPLORING: Just starting, identifying targets\n"
    "\n"
    "ADVANCE:\n"
    "  - confidence == certain: Proceed to SYNTHESIZE\n"
    f"  - confidence != certain AND iteration < {DEEPEN_ROUNDS}: Continue DEEPEN\n"
    f"  - iteration >= {DEEPEN_ROUNDS}: Force proceed to SYNTHESIZE"
)

SYNTHESIZE = (
    "OUTPUT structured summary:\n"
    "\n"
    "# Codebase Understanding Summary\n"
    "\n"
    "## Structure\n"
    "[Directory organization, module boundaries, component relationships]\n"
    "\n"
    "## Patterns\n"
    "[Architectural patterns, design patterns, code organization]\n"
    "\n"
    "## Flows\n"
    "[Request flows, data flows, integration patterns]\n"
    "\n"
    "## Decisions\n"
    "[Technology choices, framework selections, architectural decisions]\n"
    "\n"
    "## Context\n"
    "[Purpose, constraints, trade-offs, evolution]\n"
    "\n"
    "Ensure:\n"
    "  - Summary addresses user's original intent\n"
    "  - All sections present with concrete findings\n"
    "  - Framing is understanding-focused (not auditing)\n"
    "  - Facts and observations (not judgments)"
)

# ---------------------------------------------------------------------------
# The steps of an exploration agent
# ---------------------------------------------------------------------------

ORIENT = (
    "ORIENT - Identify entry points for your focus area.\n"
    "\n"
    "Your focus area was specified in your launching prompt.\n"
    "\n"
    "ACTIONS:\n"
    "  1. Search for files whose names match focus area keywords\n"
    "  2. Identify 3-8 candidate files as entry points\n"
    "  3. Note language/framework indicators\n"
    "\n"
    "EDGE CASE: If no file matches, output empty entry points and proceed.\n"
    "\n"
    "OUTPUT FORMAT:\n"
    "```\n"
    "ORIENTATION:\n"
    "  Focus: [your focus area]\n"
    "  Entry Points:\n"
    "    - src/auth/login.py (main entry)\n"
    '    - [3-8 files, or "No matches found"]\n'
    "  Scope Estimate: N files\n"
    "```"
)

MAP = (
    "MAP - Build structural understanding from entry points.\n"
    "\n"
    "INPUT: Use entry points from Step 1.\n"
    "\n"
    "ACTIONS:\n"
    "  1. Read key files identified in ORIENT\n"
    "  2. Trace imports, calls, data flow\n"
    "  3. Build component inventory\n"
    "  4. Identify relationships between components\n"
    "\n"
    "OUTPUT FORMAT:\n"
    "```\n"
    "STRUCTURE MAP:\n"
    "  Components:\n"
    "    - LoginHandler (src/auth/login.py) - entry point\n"
    "  Relationships:\n"
    "    - LoginHandler -> TokenService (calls)\n"
    "  Patterns:\n"
    "    - Repository pattern (3 occurrences)\n"
    "```"
)

EXTRACT = (
    "EXTRACT - Capture specific knowledge from structure map.\n"
    "\n"
    "INPUT: Use structure map from Step 2.\n"
    "\n"
    "ACTIONS:\n"
    "  For each key component, answer:\n"
    "  - HOW does this work? (mechanism)\n"
    "  - WHY this approach? (design decision)\n"
    "\n"
    "  Also identify:\n"
    "  - Unclear areas needing further exploration\n"
    "  - Edge cases or non-obvious behavior\n"
    "\n"
    "OUTPUT FORMAT:\n"
    "```\n"
    "EXTRACTED KNOWLEDGE:\n"
    "  TokenService:\n"
    "    How: JWT-based with RSA signing, 1hr expiry\n"
    "    Why: Stateless auth for horizontal scaling\n"
    "  Decision (security): Refresh tokens stored in a key-value store\n"
    "  Unclear: Token revocation mechanism not evident\n"
    "```"
)

REPORT = (
    "REPORT - Synthesize findings into structured summary.\n"
    "\n"
    "INPUT: All prior step outputs (orientation, structure map, extracted knowledge).\n"
    "\n"
    "OUTPUT FORMAT (REQUIRED - all sections must be present):\n"
    "```\n"
    "EXPLORATION REPORT\n"
    "Focus: [your focus area]\n"
    "\n"
    "Summary: [1-2 sentence overview]\n"
    "\n"
    "Structure:\n"
    '  [Key components and their roles, or "No clear component structure identified"]\n'
    "\n"
    "Patterns:\n"
    '  [Observed architectural/code patterns, or "No significant patterns observed"]\n'
    "\n"
    "Flows:\n"
    '  [Data/request flow through the system, or "Data flow not traced"]\n'
    "\n"
    "Decisions:\n"
    '  [Technology/design choices with rationale, or "No explicit design decisions found"]\n'
    "\n"
    "Gaps:\n"
    '  [Areas that remain unclear, or "Focus area may not exist in codebase"]\n'
    "```\n"
    "\n"
    "COMPLETE - Return exploration report to orchestrator."
)

EXPLORE_STEPS = (
    ("Orient", ORIENT),
    ("Map", MAP),
    ("Extract", EXTRACT),
    ("Report", REPORT),
)

# ---------------------------------------------------------------------------
# Steps as printed
# ---------------------------------------------------------------------------


def command(path, args):
    """Return the command line that runs the script at path with args."""
    return f'python3 "{path}" {args}'


def survey_body(explore_cmd, explore_model):
    """Return the survey step, which sends one subagent per focus area, on the
    model that the line explore_model gives, with explore_cmd as its first
    command, and then processes their reports."""
    agents = "\n\n".join(
        SURVEY_AGENT.format(index=i, task=task, cmd=explore_cmd)
        for i, task in enumerate(SURVEY_FOCUS_AREAS, 1)
    )
    dispatch = SURVEY_DISPATCH.format(agents=agents, explore_model=explore_model)
    return f"{dispatch}\n\n{SURVEY_GUIDANCE}\n\n{SURVEY_PROCESSING}"


def deepen_step(iteration, confidence, path):
    """Return the title, body and next command of one round of the deepen step.

    Each of the DEEPEN_ROUNDS rounds asks for more reading. The step moves on
    to synthesize once the confidence is certain or every round has run.
    """
    if confidence == "certain":
        return (
            "Deepen Complete",
            "Deep understanding achieved.\n\nPROCEED to SYNTHESIZE step.",
            command(path, "--step 4"),
        )
    if iteration > DEEPEN_ROUNDS:
        return (
            "Deepen Complete",
            f"All {DEEPEN_ROUNDS} DEEPEN iterations done.\n\n"
            "FORCE transition to SYNTHESIZE.",
            command(path, "--step 4"),
        )
    # The braces stay in the printed command: the lead replaces them with the
    # confidence it assessed in this round.
    slot = "{" + "|".join(CONFIDENCE_LEVELS) + "}"
    return (
        f"Deepen (Iteration {iteration} of {DEEPEN_ROUNDS})",
        DEEPEN,
        command(path, f"--step 3 --iteration {iteration + 1} --confidence {slot}"),
    )


def lead_step(step, iteration, confidence, path, explore_model):
    """Return the title, body and next command of a step of the lead workflow,
    with the model line explore_model in the survey, which is None for every
    other step. The next command is empty after the last step."""
    if step == 1:
        return "Scope", SCOPE, command(path, "--step 2")
    if step == 2:
        return (
            "Survey",
            survey_body(command(path, "explore --step 1"), explore_model),
            command(path, "--step 3 --iteration 1 --confidence exploring"),
        )
    if step == 3:
        return deepen_step(iteration, confidence, path)
    return "Synthesize", SYNTHESIZE, ""


def explore_step(step, path):
    """Return the title, body and next command of a step of an exploration
    subagent. The next command is empty after the last step."""
    title, body = EXPLORE_STEPS[step - 1]
    if step == len(EXPLORE_STEPS):
        return title, body, ""
    return title, body, command(path, f"explore --step {step + 1}")


def format_step(title, body, next_cmd):
    """Return a step as it is printed: the title underlined, the body, and the
    next command, or the closing line where there is no next command."""
    header = f"{title}\n{'=' * len(title)}\n\n"
    if not next_cmd:
        return f"{header}{body}\n\n{WORKFLOW_COMPLETE}"
    return (
        f"{header}{body}\n\n"
        f"NEXT STEP:\n    Command: {next_cmd}\n\n"
        "Execute this command now."
    )


def parse_args(argv):
    """Parse the command line into the workflow, the step, the deepen round
    and the confidence, and exit with usage on a value out of range."""
    parser = argparse.ArgumentParser(
        description="Print one step of the codebase-analysis workflow."
    )
    parser.add_argument("workflow", nargs="?", choices=tuple(TITLES), default="lead")
    parser.add_argument("--step", type=int, required=True, choices=(1, 2, 3, 4))
    parser.add_argument(
        "--confidence",
        choices=CONFIDENCE_LEVELS,
        default="exploring",
        help="the confidence after the last deepen round (lead, step 3)",
    )
    parser.add_argument(
        "--iteration",
        type=int,
        default=1,
        help="the deepen round, from 1 (lead, step 3)",
    )
    args = parser.parse_args(argv)
    if args.iteration < 1:
        parser.error(f"--iteration must be 1 or more, got {args.iteration}")
    return args


def main(argv=None, home=None):
    """Print one step and return 0.

    The survey reads the models of the roles below home, the user's home
    where home is None, and returns 2 with one line on stderr where it cannot
    read them.
    """
    args = parse_args(argv)
    home = os.path.expanduser("~") if home is None else home
    path = os.path.abspath(__file__)
    if args.workflow == "explore":
        title, body, next_cmd = explore_step(args.step, path)
    else:
        # Only step 2, the survey, starts the explorers and reads the models,
        # so that a file of models that cannot be read stops no other step.
        try:
            explore_model = read_model_line(EXPLORER_ROLE, home) if args.step == 2 else None
        except (RoleError, OSError) as e:
            print(f"analyze: {e}", file=sys.stderr)
            return 2
        title, body, next_cmd = lead_step(args.step, args.iteration, args.confidence, path,
                                          explore_model)
    print(format_step(f"{TITLES[args.workflow]} - {title}", body, next_cmd))
    return 0


if __name__ == "__main__":
    sys.exit(main())
