#!/usr/bin/env python3
"""Give the model of each role for each installed agent, and keep the user's choices.

    role_models.py line <role>
    role_models.py missing
    role_models.py set <agent> <role>=<model>...

`line` prints the model line of one role, such as
`model: trace -- agent-a model-x; agent-b unset, the session's model until the seed asks`.
It lists the model of every installed agent, because katai does not detect
the coding agent that a session runs in. The session takes its own agent's
entry, and passes that model when it starts a subagent of the role.
`missing` prints `<agent>: <role>, <role>` for each installed agent that has
roles without a model.
`set` records the user's models for one agent. A model is the id that the
agent takes when it starts a subagent, or `session` for the session's model.

A call that cannot work, a usage error included, exits 2 with one line
`role_models: <reason>` on stderr, and `set` then changes no model.
"""

import argparse
import fcntl
import json
import os
import sys
import tempfile

from one_line_usage import OneLineParser

# The roles of the subagents. explore finds and reads, and a cheap model
# serves it. trace follows code across files, and needs a mid-size model.
# judge judges a plan or a change critically, and needs the strongest model.
ROLES = ("explore", "trace", "judge")
# The model of a role that runs on the session's model, where the session
# passes no model. An installer's profile and a user's answer may both give a
# role this value.
SESSION = "session"
# The installer writes its manifest into katai's state folder (install.py,
# STATE_FOLDER), and the user's models lie beside it.
# test_role_models_reads_the_defaults_that_the_install_records in
# test_install.py installs and then reads through these paths, which pins
# them to the installer's. The manifest holds
# `{"files": {<path>: {"sha256": ..., "agents": [<agent>, ...]}},
#   "installs": {<agent>: {<role>: <model>}}}`.
STATE_FOLDER = (".local", "state", "katai")
MANIFEST_PATH = STATE_FOLDER + ("install.json",)
USER_MODELS_PATH = STATE_FOLDER + ("models.json",)
# `set` holds a lock on this file while it reads and writes the user file, so
# that two seeds that record their answers at the same time keep both.
LOCK_PATH = STATE_FOLDER + ("models.lock",)


class RoleError(Exception):
    """Says why a model cannot be read or recorded, with the file or the key that caused it."""


def model_of(agent, role, installs, user_models):
    """Return the model id for role in agent, SESSION, or None where neither
    user_models nor the agent's defaults name one."""
    # The user's choice wins over the default, so that a user can replace a
    # model that its vendor renamed without waiting for a new katai.
    chosen = user_models.get(agent, {}).get(role)
    return chosen if chosen is not None else installs.get(agent, {}).get(role)


def model_entry(agent, model):
    """Return how the model line names the model of one agent."""
    if model is None:
        return "%s unset, the session's model until the seed asks" % agent
    if model == SESSION:
        return "%s the session's model" % agent
    return "%s %s" % (agent, model)


def model_line(role, installs, user_models):
    """Return the line `model: <role> -- <agent> <model>; ...` with one entry
    per installed agent of installs, in the order of their names.

    A role without a model reads `unset, the session's model until the seed
    asks`, and no agent gives `model: <role> -- the session's model`.
    """
    if not installs:
        return "model: %s -- the session's model" % role
    # The session takes the entry of the agent it runs in, and katai does not
    # detect the agent. The entries are joined by semicolons, because the
    # entry of an unset role holds a comma.
    entries = [model_entry(a, model_of(a, role, installs, user_models)) for a in sorted(installs)]
    return "model: %s -- %s" % (role, "; ".join(entries))


def installed_agents(manifest):
    """Return the agents that the manifest's files name, sorted."""
    return sorted({a for e in manifest["files"].values() for a in e["agents"]})


def roles_without_model(installs, user_models):
    """Return agent -> the roles for which `model_of` gives None, for each
    installed agent of installs that has such a role."""
    unset = {a: [r for r in ROLES if model_of(a, r, installs, user_models) is None]
             for a in installs}
    return {a: roles for a, roles in unset.items() if roles}


def with_user_models(user_models, agent, pairs, installs):
    """Return user_models with each (role, model) of pairs recorded for agent.

    Raises RoleError that names the agent or the role where installs does not
    hold agent or the role is none of ROLES.
    """
    if agent not in installs:
        raise RoleError("no install of katai records the agent %s" % agent)
    for role, _ in pairs:
        if role not in ROLES:
            raise RoleError("%s is no role; the roles are %s" % (role, ", ".join(ROLES)))
    return {**user_models, agent: {**user_models.get(agent, {}), **dict(pairs)}}


def read_install_defaults(path):
    """Return the installed agents of the manifest at path, each with the
    default models its install recorded, or no agent where the file does not
    exist.

    Raises RoleError that names path where the manifest has another shape.
    """
    try:
        with open(path) as f:
            manifest = json.load(f)
        recorded = manifest.get("installs", {})
        # An agent with files and no entry in `installs` was installed by an
        # earlier katai, and it has no default for any role.
        return {a: dict(recorded.get(a, {})) for a in installed_agents(manifest)}
    except FileNotFoundError:
        return {}
    except (ValueError, KeyError, TypeError, AttributeError) as e:
        raise RoleError("%s: not a manifest of katai (%s)" % (path, e)) from e


def read_user_models(path):
    """Return the user file at path as agent -> role -> model, or an empty
    mapping where it does not exist.

    Raises RoleError that names path and the key where the file is no JSON
    object of objects, a role is none of ROLES or a model is no string or an
    empty one.
    """
    try:
        with open(path) as f:
            data = json.load(f)
    except FileNotFoundError:
        return {}
    except ValueError as e:
        raise RoleError("%s: no JSON (%s)" % (path, e)) from e
    if not isinstance(data, dict) or not all(isinstance(m, dict) for m in data.values()):
        raise RoleError("%s: not an object of agents, each an object of roles" % path)
    for agent, models in data.items():
        for role, model in models.items():
            # A role typed by hand into the file would otherwise stay without
            # a model at every seed.
            if role not in ROLES:
                raise RoleError("%s: %s.%s is no role; the roles are %s"
                                % (path, agent, role, ", ".join(ROLES)))
            # An empty model would read as set, so the seed would never ask
            # for it, and the model line would name no model.
            if not isinstance(model, str) or not model:
                raise RoleError("%s: the model of %s.%s is no string or is empty"
                                % (path, agent, role))
    return data


def write_user_models(path, user_models):
    """Write user_models beside path and rename it over path, creating its folder."""
    os.makedirs(os.path.dirname(path), exist_ok=True)
    fd, temporary = tempfile.mkstemp(dir=os.path.dirname(path), prefix="models-", suffix=".tmp")
    with os.fdopen(fd, "w") as f:
        json.dump(user_models, f, indent=2, sort_keys=True)
        f.write("\n")
    # The rename leaves the old file whole where the process stops before it.
    os.replace(temporary, path)


def read_models(home):
    """Return the installed agents with their defaults, and the user's models,
    read below home.

    Raises RoleError where either file cannot be read.
    """
    installs = read_install_defaults(os.path.join(home, *MANIFEST_PATH))
    return installs, read_user_models(os.path.join(home, *USER_MODELS_PATH))


def read_model_line(role, home):
    """Return the model line of role, read below home.

    Raises RoleError where either file cannot be read.
    """
    installs, user_models = read_models(home)
    return model_line(role, installs, user_models)


def record_user_models(home, agent, pairs):
    """Record each (role, model) of pairs for agent in the user file below
    home, under the lock of LOCK_PATH.

    Raises RoleError where either file cannot be read, or the agent or a role
    is refused.
    """
    lock = os.path.join(home, *LOCK_PATH)
    os.makedirs(os.path.dirname(lock), exist_ok=True)
    with open(lock, "a") as held:
        # The lock covers the read as well as the write, so that a second
        # `set` reads the file that the first one wrote.
        fcntl.flock(held, fcntl.LOCK_EX)
        installs, user_models = read_models(home)
        chosen = with_user_models(user_models, agent, pairs, installs)
        write_user_models(os.path.join(home, *USER_MODELS_PATH), chosen)


def model_pair(text):
    """Return the (role, model) pair of one `<role>=<model>`.

    Raises argparse.ArgumentTypeError for a text of another form, which the
    parser reports as a usage error.
    """
    role, equals, model = text.partition("=")
    if not equals or not role or not model:
        raise argparse.ArgumentTypeError("%s is no `<role>=<model>`" % text)
    return role, model


def parse_args(argv):
    """Parse the command `line`, `missing` or `set` and its arguments.

    The role of `line` is checked here. The roles of `set` come inside
    `<role>=<model>` pairs, and `with_user_models` checks them.
    """
    p = OneLineParser(prog="role_models.py", description="Give and keep the models of the roles.")
    sub = p.add_subparsers(dest="command", required=True)
    sub.add_parser("line").add_argument("role", choices=ROLES)
    sub.add_parser("missing")
    s = sub.add_parser("set")
    s.add_argument("agent")
    s.add_argument("pairs", nargs="+", type=model_pair, metavar="ROLE=MODEL")
    return p.parse_args(argv)


def main(argv=None, home=None):
    """Run one command and return the exit status: 0, or 2 with one line
    `role_models: <reason>` on stderr. A usage error exits 2 from the parser
    with the same line, and returns nothing."""
    args = parse_args(sys.argv[1:] if argv is None else argv)
    home = os.path.expanduser("~") if home is None else home
    try:
        if args.command == "set":
            record_user_models(home, args.agent, args.pairs)
            return 0
        installs, user_models = read_models(home)
        if args.command == "line":
            print(model_line(args.role, installs, user_models))
        else:
            for agent, roles in sorted(roles_without_model(installs, user_models).items()):
                print("%s: %s" % (agent, ", ".join(roles)))
    except (RoleError, OSError) as e:
        print("role_models: %s" % e, file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
