#!/usr/bin/env python3
"""Give the handover tool of each installed agent.

A handover tool replaces a session's conversation with a text that the
session writes, and starts the next turn from that text (record 0021). The
installer records the tool of each agent that has one in its manifest, and a
stage's step script imports this module to say which tool hands its session
over. A stage text names no such tool, because it names no product.
"""

import json
import os

# The installer writes its manifest into katai's state folder (install.py,
# STATE_FOLDER), as `role_models.py` reads it too.
# test_handover_tools_reads_the_tool_that_the_install_records in
# test_install.py installs and then reads through this path, which pins it to
# the installer's. The manifest holds
# `{"agents": {<agent>: {"handover_tool": <tool> | null, "written_keys": [...]}}, ...}`.
STATE_FOLDER = (".local", "state", "katai")
MANIFEST_PATH = STATE_FOLDER + ("install.json",)


class HandoverError(Exception):
    """Says why the manifest cannot be read, with its path."""


def read_handover_tools(home):
    """Return agent -> handover tool for each agent whose install recorded
    one, read from the manifest below home, or no agent where it does not
    exist.

    Raises HandoverError that names the manifest where it has another shape.
    """
    path = os.path.join(home, *MANIFEST_PATH)
    try:
        with open(path) as f:
            agents = json.load(f).get("agents", {})
        # A manifest of an earlier katai has no `agents`, and records no tool.
        return {a: r["handover_tool"] for a, r in agents.items() if r["handover_tool"]}
    except FileNotFoundError:
        return {}
    except (ValueError, KeyError, TypeError, AttributeError) as e:
        raise HandoverError("%s: not a manifest of katai (%s)" % (path, e)) from e


def tools_entry(tools):
    """Return the tools as `<tool> (<agent>)` entries joined by commas, in
    the order of their agents, or "" where there is none."""
    return ", ".join("`%s` (%s)" % (t, a) for a, t in sorted(tools.items()))
