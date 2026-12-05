#!/usr/bin/env python3
# `uv run` reads the packages that this script needs from the block below.
# /// script
# dependencies = ["tomlkit"]
# ///
"""Install katai's skills and their subagents into a coding agent.

    uv run install.py install|uninstall <agent>... [--home DIR] [--dry-run] [--force]

The agents are `claude`, `codex` and `pi`. Each has a profile that says where
the agent reads skills and subagents, and in which form it reads a subagent.
An install copies each folder `skills/kt-*` of the clone that holds this
file, fills the skill's own path into its `SKILL.md`, and writes each
subagent of the skill into the agent's folder for subagents. For an agent
whose profile names them, it also writes the permission rules of the skills'
`allowed-tools` lines into the agent's settings, and offers the handover
plugin (record 0021). An uninstall is an install of nothing, so it removes
what an install wrote, and it leaves the plugin installed.

`uv run` gives the installer the package `tomlkit`, which it needs to edit
Codex's `config.toml`. `python3 install.py` serves Claude Code and pi
without it.
"""

import argparse
import fnmatch
import hashlib
import json
import os
import re
import subprocess
import sys
from collections import namedtuple

try:
    import tomlkit
except ImportError:
    # Claude Code and pi keep their settings as JSON, so the installer runs
    # for them without tomlkit, and a read of a TOML file stops with the
    # command that brings it.
    tomlkit = None

SKILLS_FOLDER = "skills"
# Only a folder whose name opens with `kt-` is a skill, and its name is the
# name it is installed under, as AGENTS.md, Layout, says.
SKILL_PREFIX = "kt-"
SKILL_FILE = "SKILL.md"
# Codex reads the settings of a skill from `agents/openai.yaml` in the
# skill's folder, such as whether the model may open the skill on its own.
# The subagents of a skill therefore live in a folder of another name.
SUBAGENTS_FOLDER = "subagents"
# Whatever stands between two pairs of braces counts as a placeholder, so
# that a misspelled name such as `{{skill-dir}}` is refused and not
# installed as it is.
PLACEHOLDER = re.compile(r"\{\{([^{}]*)\}\}")
# Files of the clone that no agent runs: the tests, Python's cache and
# hidden files such as `.DS_Store`.
LEFT_OUT = ("__pycache__",)
LEFT_OUT_PATTERNS = ("test_*.py", ".*")
# The manifest lies in katai's state folder, beside the folders where katai
# keeps the plans of each repository. One file of the folder that Codex and
# pi share belongs to both agents, so its record cannot live in either
# agent's folder. The settings that the installer lists name the state
# folder too.
STATE_FOLDER = (".local", "state", "katai")
MANIFEST_PATH = STATE_FOLDER + ("install.json",)
# The review watch of `kt-github` keeps its state in `~/.cache/gh-pr-watch`
# (CACHE_FOLDER, WATCH_FOLDER), or in WATCH_FOLDER below `XDG_CACHE_HOME`
# where that variable is set. InstallRoundTripTest holds both names to
# `gh-pr-watch.sh`.
CACHE_FOLDER = ".cache"
WATCH_FOLDER = "gh-pr-watch"
# What `disk_hashes` gives a path that holds a folder or a link. It matches
# no hash, so an install refuses the path as it refuses a file that the
# person edited.
NOT_A_FILE = "not a file"
# A profile names each folder as path parts. This first part stands for the
# agent's own folder, such as `~/.claude`.
AGENT_FOLDER = "<agent folder>"
# The key that Claude Code and pi read in a skill's front matter, so that
# only the owner opens the skill.
GATE_KEY = "disable-model-invocation"
# The file and the text that tell Codex the same.
POLICY_FILE = os.path.join("agents", "openai.yaml")
POLICY_TEXT = "policy:\n  allow_implicit_invocation: false\n"
# A profile's default model for a role is SESSION where the role runs on the
# session's model. The line that `role_models.py` of kt-standards prints for
# a role then tells the session to pass no model. That script is the home of
# the roles and of this value, and
# test_role_models_reads_the_defaults_that_the_install_records in
# test_install.py pins this copy to it.
SESSION = "session"
# The access of a subagent: it only reads files, it also runs commands, or it
# has every tool of the session, such as the tools of the owner's review
# channel, which katai cannot name.
READ, RUN, ALL = "read", "run", "all"
# A subagent's name becomes a file name in the agent's folder, so it holds
# only lowercase letters, digits and hyphens, as pi's names of skills do.
SUBAGENT_NAME = re.compile(r"[a-z0-9]+(-[a-z0-9]+)*")
# The key of a skill's front matter that lists the commands the agent runs
# without asking while the skill is open, such as
# `Bash(python3 "<skill_dir>/scripts/step.py" *)`. Each entry is a tool's name
# with its pattern in parentheses, and a pattern holds no parenthesis.
ALLOWED_TOOLS_KEY = "allowed-tools"
TOOL_RULE = re.compile(r"\w+\([^()]*\)")
# A path in a rule stands between double quotes.
QUOTED_PATH = re.compile(r'"([^"]+)"')
# What `read_key` gives a key that a settings file does not hold. No value
# that JSON or TOML holds is this object.
ABSENT = object()


# A subagent file is markdown with front matter, whose tools line names the
# agent's own tools for the subagent's access. `tools` maps an access to
# those names.
MarkdownForm = namedtuple("MarkdownForm", "tools")
# A subagent file is Codex's TOML, which names no tools, because Codex cannot
# limit a subagent. The type has no field, and the profile's choice of it
# alone picks the form.
TomlForm = namedtuple("TomlForm", "")

# The plugin that hands a session over to a fresh one, which the installer
# offers an agent (record 0021). `cli` is the agent's command, `plugin` the
# plugin's id in the agent's list of plugins, `marketplace` the repository
# that the agent adds the plugin from, and `tool` the name of the tool that
# the plugin gives a session, which the manifest records.
Handover = namedtuple("Handover", "cli plugin marketplace tool")

# The list at a key must hold each of `entries`, beside the person's own
# entries.
RequiredEntries = namedtuple("RequiredEntries", "entries")
# The key must read `value`. An absent key reads as `default`, which is the
# agent's own default, or None where katai relies on none.
Scalar = namedtuple("Scalar", "value default")
# One key that katai needs in a settings file. `path` holds the key's parts
# from the top of the file, such as `("sandbox_workspace_write",
# "network_access")`, and `value` is a RequiredEntries or a Scalar.
SettingKey = namedtuple("SettingKey", "path value")
# One item of the settings question. `reason` says in a user's words what the
# setting lets katai do, and `keys` holds the SettingKey values that it
# writes. An entry may hold `{{state_folder}}` or `{{watch_cache}}`, which
# `filled_settings` fills.
Setting = namedtuple("Setting", "reason keys")

# Where one coding agent reads a skill and a subagent, and in which form.
# `agent_folder` is the agent's own folder, as path parts below the home
# folder, and `agent_folder_variable` is the environment variable that moves
# it. A root is path parts below the home folder, or below the agent's own
# folder where it opens with AGENT_FOLDER. `subagent_form` is a MarkdownForm
# or a TomlForm. `settings_file` is the file where the agent keeps its
# settings, as parts that `root` takes, which the installer reads as JSON or
# TOML by its ending. `settings` holds the Setting values that katai needs of
# the agent. `gates_by_policy_file` says whether a skill that only the owner
# may open gets a policy file, which is the only gate that Codex reads.
# `default_models` maps a role to the model id that the agent passes when it
# starts a subagent of that role, or to SESSION. An install records them in
# the manifest, where `role_models.py` of kt-standards reads them, so that no
# script of a skill names a vendor's model. The next run of `kt-start` asks
# the owner for a role without an entry, and it asks nothing for a role on
# SESSION. `writes_allow_rules` says whether the installer writes the
# permission rules of the skills' `allowed-tools` lines into the settings
# file. `handover` is a Handover, or None where katai knows no handover
# plugin of the agent.
Profile = namedtuple(
    "Profile",
    "agent_folder agent_folder_variable skills_root subagents_root subagent_form settings_file"
    " settings gates_by_policy_file default_models writes_allow_rules handover",
)

PROFILES = {
    # Claude Code reads skills from `skills/` and subagents from `agents/` in
    # its own folder, a subagent as markdown whose `tools` line names its
    # tools. `CLAUDE_CONFIG_DIR` moves that folder.
    "claude": Profile(
        agent_folder=(".claude",),
        agent_folder_variable="CLAUDE_CONFIG_DIR",
        skills_root=(AGENT_FOLDER, "skills"),
        subagents_root=(AGENT_FOLDER, "agents"),
        subagent_form=MarkdownForm({READ: "Read, Grep, Glob", RUN: "Read, Grep, Glob, Bash"}),
        settings_file=(AGENT_FOLDER, "settings.json"),
        # Claude Code grants its file tools a folder outside the project by
        # `permissions.additionalDirectories`. The review watch needs no
        # setting, because it runs as a shell command, which writes its
        # cache folder without one.
        settings=(
            Setting("Lets Claude Code read and write katai's plans and notes, which live outside "
                    "your projects.",
                    (SettingKey(("permissions", "additionalDirectories"),
                                RequiredEntries(("{{state_folder}}",))),)),
        ),
        gates_by_policy_file=False,
        # Claude Code takes only its aliases as the model of a call. The
        # smallest model explores, a mid-size model traces, and judge runs on
        # the session's model, which Claude Code gives a call without a model.
        default_models={"explore": "haiku", "trace": "sonnet", "judge": SESSION},
        # A skill's `allowed-tools` approve its commands only while the skill
        # is open. After a handover no skill is open, so the same rules go
        # into `permissions.allow` of the settings, where they hold in every
        # session.
        writes_allow_rules=True,
        handover=Handover("claude", "handover@handover", "solatis/claude-code-handover",
                          "mcp__handover__handover"),
    ),
    # Codex reads user skills from `~/.agents/skills/`, and subagents as TOML
    # from `agents/` in its own folder, which `CODEX_HOME` moves.
    "codex": Profile(
        agent_folder=(".codex",),
        agent_folder_variable="CODEX_HOME",
        skills_root=(".agents", "skills"),
        subagents_root=(AGENT_FOLDER, "agents"),
        subagent_form=TomlForm(),
        settings_file=(AGENT_FOLDER, "config.toml"),
        # Codex's sandbox writes outside the project only below
        # `writable_roots`, and reaches the network only with
        # `network_access`, both in the table `[sandbox_workspace_write]`.
        settings=(
            Setting("Lets Codex write katai's plans and notes, and the state of its pull-request "
                    "watch, which live outside your projects.",
                    (SettingKey(("sandbox_workspace_write", "writable_roots"),
                                RequiredEntries(("{{state_folder}}", "{{watch_cache}}"))),)),
            Setting("Lets katai reach GitHub from Codex's sandbox, to open, watch and merge pull "
                    "requests.",
                    (SettingKey(("sandbox_workspace_write", "network_access"),
                                Scalar(True, default=None)),)),
            # Codex's tool that starts a subagent takes a model only behind
            # this feature. Its documentation does not name the feature, and
            # its source does, in codex-rs/features/src/feature_configs.rs
            # (`MultiAgentV2ConfigToml`) and lib.rs (the key `multi_agent_v2`).
            Setting("Lets katai choose the model of each helper agent it starts.",
                    (SettingKey(("features", "multi_agent_v2", "enabled"),
                                Scalar(True, default=None)),
                     SettingKey(("features", "multi_agent_v2", "expose_spawn_agent_model_overrides"),
                                Scalar(True, default=None)))),
        ),
        gates_by_policy_file=True,
        # Codex's documentation of its models describes `gpt-6-luna` as the
        # model for fast, narrowly scoped agents, which explore, and
        # `gpt-6.2-sol` as the model for everyday agents that plan and use
        # tools, which trace (https://learn.chatgpt.com/docs/models.md).
        default_models={"explore": "gpt-6-luna", "trace": "gpt-6.2-sol", "judge": SESSION},
        writes_allow_rules=False,
        handover=None,
    ),
    # pi reads user skills from `~/.agents/skills/` too. It has no subagents
    # of its own, and the extension `@mjakl/pi-subagent` reads them as
    # markdown from `agents/` in pi's folder, which `PI_CODING_AGENT_DIR`
    # moves.
    "pi": Profile(
        agent_folder=(".pi", "agent"),
        agent_folder_variable="PI_CODING_AGENT_DIR",
        skills_root=(".agents", "skills"),
        subagents_root=(AGENT_FOLDER, "agents"),
        # The extension's `tools` line is a comma-separated list of pi's
        # built-in tools.
        subagent_form=MarkdownForm({READ: "read,grep,find,ls", RUN: "read,grep,find,ls,bash"}),
        settings_file=(AGENT_FOLDER, "settings.json"),
        # pi asks for no permission and has no sandbox. The person types a
        # skill as `/skill:<name>` in pi only while `enableSkillCommands` is
        # on, which it is while the key is absent.
        settings=(
            Setting("Lets you start katai's stages as `/skill:kt-start`.",
                    (SettingKey(("enableSkillCommands",), Scalar(True, default=True)),)),
        ),
        gates_by_policy_file=False,
        # pi reaches the models of any provider, so katai knows no default
        # for explore and trace, and the seed asks the user for them.
        default_models={"judge": SESSION},
        writes_allow_rules=False,
        handover=None,
    ),
}


class InstallError(Exception):
    """Says what stopped an install, with the file or the name that caused it."""


Subagent = namedtuple("Subagent", "name description access body")
# One file the installer wrote: the hash it wrote, and the agents it wrote
# the file for. A file of the folder that Codex and pi share lists both,
# where both installed it.
WrittenFile = namedtuple("WrittenFile", "sha256 agents")
# What the manifest records: `files` maps a path to its WrittenFile,
# `installs` maps each agent that an install recorded to its default models,
# role -> model, and `agents` maps each such agent to its AgentRecord.
Manifest = namedtuple("Manifest", "files installs agents")
# What an install records of one agent beside its files: the handover tool
# that a session of the agent has, or None, and the permission rules that the
# install added to the agent's settings, which an uninstall removes.
AgentRecord = namedtuple("AgentRecord", "handover_tool allow")
# The commands that the installer runs and the question it asks, so that a
# test passes its own. `run` takes a command as a list of words and returns
# (exit status, stdout, stderr). `ask` takes a question and returns True for
# yes, False for no, and None where nobody can answer, as without a terminal.
Plugins = namedtuple("Plugins", "run ask")
# One step of an install: what happens to one path. `rendered_bytes` holds
# what the rendering gives the path, for a write and for an adoption, whose
# hash the manifest records, and None for the other kinds.
Change = namedtuple("Change", "kind path rendered_bytes")
# The kinds of a Change:
# - write: the installer writes the file and records it.
# - adopt: the file already holds the rendered bytes, so the installer only
#   records it.
# - remove: the installer deletes the file and its record.
# - release: another agent still uses the file, so the file stays and only
#   this agent leaves its record.
# - conflict: the file is the person's, and the install of this agent stops.
WRITE, ADOPT, REMOVE, RELEASE, CONFLICT = "write", "adopt", "remove", "release", "conflict"


def front_matter(path, text):
    """Split the text of a markdown file into the keys of its front matter and its body.

    Raises InstallError that names path when the text does not open with a
    block between two `---` lines.
    """
    lines = text.split("\n")
    if lines[0] != "---":
        raise InstallError("%s: no front matter, the first line is not ---" % path)
    if "---" not in lines[1:]:
        raise InstallError("%s: the front matter has no closing ---" % path)
    end = lines.index("---", 1)
    keys = {}
    for line in lines[1:end]:
        # A value is the rest of its line after the first colon, so that a
        # description such as "Reads code: it changes nothing" stays whole.
        key, colon, value = line.partition(":")
        # The installer reads only keys of one line, so a line without a
        # colon, such as the second line of a longer YAML value, is skipped.
        if colon:
            keys[key.strip()] = value.strip()
    # The blank line after the closing `---` belongs to the layout of the
    # file, and not to the body.
    return keys, "\n".join(lines[end + 1 :]).lstrip("\n")


def fill(text, placeholders):
    """Replace each `{{name}}` in text by the text that placeholders holds for the name.

    Raises InstallError that names the placeholder when placeholders has no
    such name.
    """
    def value(m):
        if m.group(1) not in placeholders:
            raise InstallError("unknown placeholder {{%s}}" % m.group(1))
        return placeholders[m.group(1)]

    return PLACEHOLDER.sub(value, text)


def root(parts, profile, home, env):
    """Return the absolute folder of a root of profile.

    A root that opens with AGENT_FOLDER lies in the agent's own folder, which
    the agent's variable in env moves where it is set.
    """
    if parts[0] != AGENT_FOLDER:
        return os.path.join(home, *parts)
    # env is empty where `--home` was given, so that a trial install stays
    # below its scratch folder.
    moved = env.get(profile.agent_folder_variable)
    agent_folder = os.path.abspath(moved) if moved else os.path.join(home, *profile.agent_folder)
    return os.path.join(agent_folder, *parts[1:])


def is_left_out(name):
    """Return whether a file or folder of this name stays in the clone."""
    return name in LEFT_OUT or any(fnmatch.fnmatch(name, p) for p in LEFT_OUT_PATTERNS)


def is_skill(name, paths):
    """Return whether a folder of `skills/` with this name and these relative
    paths is a skill: its name opens with `kt-` and it holds SKILL.md."""
    return name.startswith(SKILL_PREFIX) and SKILL_FILE in paths


def is_subagent(path):
    """Return whether the relative path of a skill's file names a subagent: a
    markdown file directly in `subagents/`."""
    return os.path.dirname(path) == SUBAGENTS_FOLDER and path.endswith(".md")


def decoded(path, data):
    """Return data as UTF-8 text, or raise InstallError that names path."""
    try:
        return data.decode()
    except UnicodeDecodeError as e:
        raise InstallError("%s: not UTF-8 (%s)" % (path, e)) from e


def rendered_skill(files, skill_dir, gates_by_policy_file):
    """Return the files of one skill as they are installed, by relative path.

    SKILL.md changes: its placeholder `{{skill_dir}}` takes skill_dir, the
    absolute path of the install, so that the skill can name its own scripts.
    Where gates_by_policy_file is set and the skill holds the gate key, the
    skill also gets the policy file. Raises InstallError that names the
    SKILL.md of the clone when SKILL.md is not UTF-8, where
    gates_by_policy_file is set and SKILL.md has no front matter, or names it
    with the placeholder for any other placeholder.
    """
    # The installed folder has the name of the skill's folder in the clone,
    # so its last part names the source.
    path = os.path.join(SKILLS_FOLDER, os.path.basename(skill_dir), SKILL_FILE)
    source = decoded(path, files[SKILL_FILE])
    try:
        text = fill(source, {"skill_dir": skill_dir})
    except InstallError as e:
        raise InstallError("%s: %s" % (path, e)) from e
    rendered = {**files, SKILL_FILE: text.encode()}
    # Only a skill whose front matter holds the gate key gets the policy
    # file, so that the standards stay a skill that a model may open.
    if gates_by_policy_file and front_matter(path, source)[0].get(GATE_KEY) == "true":
        rendered[POLICY_FILE] = POLICY_TEXT.encode()
    return rendered


def parse_subagent(path, text):
    """Return the Subagent that the text of a file of a `subagents/` folder describes.

    Raises InstallError that names path when a key is missing, the name
    holds more than lowercase letters, digits and hyphens, or `access` is
    none of `read`, `run` and `all`.
    """
    keys, body = front_matter(path, text)
    missing = [k for k in ("name", "description", "access") if not keys.get(k)]
    if missing:
        raise InstallError("%s: the front matter lacks %s" % (path, ", ".join(missing)))
    if not SUBAGENT_NAME.fullmatch(keys["name"]):
        raise InstallError("%s: the name %r is no name of a file" % (path, keys["name"]))
    if keys["access"] not in (READ, RUN, ALL):
        raise InstallError("%s: access %r is none of read, run and all" % (path, keys["access"]))
    return Subagent(keys["name"], keys["description"], keys["access"], body)


def with_parsed_subagents(skills):
    """Return skills with each subagent's text parsed into a Subagent.

    skills maps a skill's name to a pair: its files, and the texts of its
    subagents, each by its relative path. Raises InstallError that names both
    files when two hold a subagent of one name.
    """
    first_file_of = {}
    parsed = {}
    # Sorting makes the message of a duplicate name the same on every run.
    for name, (files, texts) in sorted(skills.items()):
        subagents = []
        for path, text in sorted(texts.items()):
            where = os.path.join(SKILLS_FOLDER, name, path)
            s = parse_subagent(where, text)
            # The agent keeps one file per subagent name, so a second file of
            # the name would replace the first in the agent's folder.
            if s.name in first_file_of:
                raise InstallError(
                    "%s and %s both hold the subagent %s" % (first_file_of[s.name], where, s.name)
                )
            first_file_of[s.name] = where
            subagents.append(s)
        parsed[name] = (files, subagents)
    return parsed


def markdown_subagent(s, tools):
    """Return the subagent's file for an agent that reads markdown with front
    matter, with the tools that tools names for the subagent's access."""
    # `access: all` has no entry in tools, and its file has no tools line,
    # which every agent reads as every tool it gives a subagent.
    tools_line = "tools: %s\n" % json.dumps(tools[s.access]) if s.access in tools else ""
    # Each value is a JSON string, which YAML reads as a double-quoted
    # string, so that a description such as "Reads code: it changes nothing"
    # is no mapping inside a value.
    return "---\nname: %s\ndescription: %s\n%s---\n\n%s" % (
        json.dumps(s.name), json.dumps(s.description), tools_line, s.body,
    )


def toml_subagent(s):
    """Return the subagent's file for Codex: name, description, and the body as
    developer instructions."""
    doc = tomlkit.document()
    doc["name"] = s.name
    doc["description"] = s.description
    # A multi-line string keeps the instructions readable as text in the
    # file, and tomlkit escapes what TOML needs escaped.
    doc["developer_instructions"] = tomlkit.string(s.body, multiline=True)
    return tomlkit.dumps(doc)


def subagent_file(profile, s):
    """Return the file name and the text of subagent s in the form of profile.

    The file names no model, because the session passes the model of the
    subagent's role when it starts the subagent.
    """
    if isinstance(profile.subagent_form, TomlForm):
        return s.name + ".toml", toml_subagent(s)
    return s.name + ".md", markdown_subagent(s, profile.subagent_form.tools)


def rendering(skills, profile, skills_root, subagents_root):
    """Return every file the profile's agent gets, as absolute path -> bytes.

    skills maps a skill's name to its files and to its Subagent values, as
    `with_parsed_subagents` returns them. The files hold no subagent,
    because `read_skills` sets the texts of the subagents apart.
    """
    out = {}
    for name, (files, subagents) in skills.items():
        skill_dir = os.path.join(skills_root, name)
        for path, data in rendered_skill(files, skill_dir, profile.gates_by_policy_file).items():
            out[os.path.join(skill_dir, path)] = data
        # A subagent leaves its skill's folder for the agent's own folder for
        # subagents, where the agent finds it by its name.
        for s in subagents:
            file_name, text = subagent_file(profile, s)
            out[os.path.join(subagents_root, file_name)] = text.encode()
    return out


def sha256_of(data):
    """Return the SHA-256 of data as hex, the form the manifest records."""
    return hashlib.sha256(data).hexdigest()


def decide_changes(rendered, recorded, on_disk, agent, force):
    """Decide what an install of rendered does to each path, and return one
    Change per path that changes.

    recorded maps a path to its WrittenFile, and on_disk maps a path to what
    `disk_hashes` found there, for every path of rendered and of recorded
    that exists. Nothing is read or written here.
    """
    # An install makes the disk hold rendered for this agent, and nothing else
    # that katai wrote for it. A file that differs from the hash katai
    # recorded for it, or that katai never recorded, is the person's, and
    # only `force` lets an install write over it or remove it. A folder or a
    # link where a file goes is refused even with `force`, because removing a
    # folder could lose the person's files, and writing to a link would
    # write into its target.
    #
    # 1. Each path of rendered is written, adopted or refused. A file that
    #    already holds the rendered bytes is adopted, which only records it,
    #    before anything else is asked, so that the second agent of a shared
    #    folder writes nothing. A missing file is written again, because
    #    nothing of the person's is there to lose.
    # 2. Each path that this agent owns in recorded and that rendered no
    #    longer holds is released, removed or refused. A path that another
    #    agent still owns is released and stays on disk, and that is asked
    #    before the file is compared, because the other agent still uses the
    #    file.
    changes = []

    # 1. judge each rendered path
    for path, data in rendered.items():
        have, written = on_disk.get(path), recorded.get(path)
        if have == sha256_of(data):
            # A file that this agent already recorded with these bytes needs
            # no change.
            if not (written and written.sha256 == have and agent in written.agents):
                # The adoption carries the bytes, because `next_manifest`
                # records their hash, also where the record holds an older
                # hash or another agent's.
                changes.append(Change(ADOPT, path, data))
        # A file of the shared folder that another agent recorded is written
        # for both, because Codex and pi read the same bytes there.
        elif have != NOT_A_FILE and (
            have is None or (written and have == written.sha256) or force
        ):
            changes.append(Change(WRITE, path, data))
        else:
            changes.append(Change(CONFLICT, path, None))

    # 2. judge each path that went away
    for path, written in recorded.items():
        if agent not in written.agents or path in rendered:
            continue
        if set(written.agents) - {agent}:
            changes.append(Change(RELEASE, path, None))
        # A file that is already gone leaves the record without a conflict.
        elif path not in on_disk or on_disk[path] == written.sha256 or (
            force and on_disk[path] != NOT_A_FILE
        ):
            changes.append(Change(REMOVE, path, None))
        else:
            changes.append(Change(CONFLICT, path, None))
    return changes


def next_manifest(recorded, decided, agent, defaults, agent_record):
    """Return the Manifest recorded as it is after the changes in decided were
    applied for agent.

    An install records the agent's default models and its AgentRecord, and an
    uninstall, which passes None for both, drops the agent's entries.
    """
    after = dict(recorded.files)
    for c in decided:
        written = after.get(c.path)
        if c.kind in (WRITE, ADOPT):
            # The file keeps the agents it had, because Codex and pi get the
            # same bytes for a path of their shared folder.
            agents = set(written.agents) if written else set()
            after[c.path] = WrittenFile(sha256_of(c.rendered_bytes), tuple(sorted(agents | {agent})))
        elif c.kind == REMOVE:
            del after[c.path]
        elif c.kind == RELEASE:
            # `decide_changes` releases only a file that another agent still
            # uses, so the record keeps at least that agent.
            after[c.path] = written._replace(agents=tuple(a for a in written.agents if a != agent))
    installs = {a: d for a, d in recorded.installs.items() if a != agent}
    if defaults is not None:
        installs[agent] = dict(defaults)
    agents = {a: r for a, r in recorded.agents.items() if a != agent}
    if agent_record is not None:
        agents[agent] = agent_record
    return Manifest(after, installs, agents)


def conflict_lines(found):
    """Return one line per conflict, each naming the file and what the person can do."""
    return [
        "conflict: %s differs from what katai wrote, or is no file; move it away, "
        "or, for a file, pass --force to overwrite or remove it" % c.path
        for c in found
    ]


def split_subagents(top, files):
    """Return the files of the skill at top as a pair: the files it installs,
    and the texts of its subagents, each by relative path."""
    texts = {p: decoded(os.path.join(top, p), b) for p, b in files.items() if is_subagent(p)}
    return {p: b for p, b in files.items() if p not in texts}, texts


def home_and_env(given_home, default_home, env):
    """Return the home folder and the environment an install reads.

    A given home is a scratch folder, and the environment then counts as
    empty, so that no variable moves a root out of it.
    """
    if given_home:
        return os.path.abspath(given_home), {}
    return default_home, env


def read_skills(source):
    """Read each skill of the clone at source: its files, and the texts of its
    subagents by their paths.

    Returns a mapping of a skill's name to a pair, its files and its
    subagents' texts, each by relative path, as `with_parsed_subagents`
    takes it.
    """
    folder = os.path.join(source, SKILLS_FOLDER)
    skills = {}
    for name in sorted(os.listdir(folder)):
        top = os.path.join(folder, name)
        if not os.path.isdir(top) or not is_skill(name, os.listdir(top)):
            continue
        files = {}
        for dirpath, dirnames, filenames in os.walk(top):
            # Changing dirnames in place keeps the walk out of a folder that
            # stays in the clone.
            dirnames[:] = [d for d in dirnames if not is_left_out(d)]
            for f in filenames:
                if not is_left_out(f):
                    full = os.path.join(dirpath, f)
                    with open(full, "rb") as fh:
                        files[os.path.relpath(full, top)] = fh.read()
        skills[name] = split_subagents(top, files)
    return skills


def read_manifest(path):
    """Return the recorded Manifest, or one that records nothing where no
    manifest exists.

    Raises InstallError that names path when the file is no manifest.
    """
    try:
        with open(path) as f:
            data = json.load(f)
        files = {p: WrittenFile(e["sha256"], tuple(e["agents"])) for p, e in data["files"].items()}
        # A manifest of an earlier katai has no `installs` or no `agents`, and
        # reads as one that records no install or no handover tool and no rule.
        agents = {a: AgentRecord(r["handover_tool"], list(r["allow"]))
                  for a, r in data.get("agents", {}).items()}
        return Manifest(files, dict(data.get("installs", {})), agents)
    except FileNotFoundError:
        return Manifest({}, {}, {})
    except (ValueError, KeyError, TypeError, AttributeError) as e:
        raise InstallError("%s: not a manifest of katai (%s)" % (path, e)) from e


def write_manifest(path, recorded):
    """Write the Manifest recorded, and remove the file where it records no file.

    `role_models.py` of kt-standards reads the form of `installs`, and
    `handover_tools.py` of kt-standards the form of `agents`.
    """
    # A manifest that records no file records no install, so the defaults go
    # with it. An agent that leaves while others stay loses its entry in
    # `next_manifest`.
    if not recorded.files:
        if os.path.exists(path):
            os.remove(path)
        return
    os.makedirs(os.path.dirname(path), exist_ok=True)
    files = {p: {"sha256": w.sha256, "agents": list(w.agents)} for p, w in sorted(recorded.files.items())}
    temporary = path + ".tmp"
    with open(temporary, "w") as f:
        # test_role_models_reads_the_defaults_that_the_install_records and
        # test_handover_tools_reads_the_tool_that_the_install_records in
        # test_install.py hold the forms of `installs` and `agents` against
        # their readers.
        agents = {a: r._asdict() for a, r in recorded.agents.items()}
        json.dump({"files": files, "installs": recorded.installs, "agents": agents}, f,
                  indent=2, sort_keys=True)
        f.write("\n")
    # The manifest is written beside itself and renamed over the old one, so
    # that a crash leaves the old manifest whole.
    os.replace(temporary, path)


def disk_hashes(paths):
    """Return path -> hash for each path that exists on disk, and
    NOT_A_FILE for a path that holds something other than a regular file."""
    hashes = {}
    for p in paths:
        # A symbolic link counts as no file, also one that points at a file,
        # so that an install never writes through it to its target.
        if os.path.isfile(p) and not os.path.islink(p):
            with open(p, "rb") as f:
                hashes[p] = sha256_of(f.read())
        elif os.path.lexists(p):
            hashes[p] = NOT_A_FILE
    return hashes


def remove_empty_folders(folder, roots):
    """Remove folder and each folder above it that is left empty, up to the
    nearest of roots, which stays."""
    # A path below none of the roots, such as one that the manifest recorded
    # before the person moved the agent's folder by its variable, has no
    # root to stop at, so nothing above its file is removed.
    while any(folder.startswith(r + os.sep) for r in roots):
        if not os.path.isdir(folder) or os.listdir(folder):
            return
        os.rmdir(folder)
        folder = os.path.dirname(folder)


def apply_changes(decided, roots):
    """Write and remove the files of decided, and remove each folder below
    roots that this leaves empty. An adoption and a release change only the
    manifest, so nothing happens to their files here."""
    for c in decided:
        if c.kind == WRITE:
            os.makedirs(os.path.dirname(c.path), exist_ok=True)
            with open(c.path, "wb") as f:
                f.write(c.rendered_bytes)
        elif c.kind == REMOVE:
            # `decide_changes` also removes a recorded file that is already
            # gone, which only drops its record.
            if os.path.exists(c.path):
                os.remove(c.path)
            remove_empty_folders(os.path.dirname(c.path), roots)


def resolved_rule(rule):
    """Return a permission rule with each quoted path in it resolved, so that
    `<skills>/kt-start-next/../kt-start/scripts/step.py` reads
    `<skills>/kt-start/scripts/step.py`."""
    return QUOTED_PATH.sub(lambda m: '"%s"' % os.path.normpath(m.group(1)), rule)


def allow_rules(rendered, skills_root):
    """Return the permission rules of every SKILL.md of rendered below
    skills_root, each resolved, without repeats and sorted.

    Raises InstallError that names a SKILL.md without front matter.
    """
    # A session after a handover runs a script by its resolved path, which
    # no `..` of another skill's folder lengthens, so only that form is
    # written.
    rules = set()
    for path, data in rendered.items():
        if os.path.basename(path) == SKILL_FILE and \
                os.path.dirname(os.path.dirname(path)) == skills_root:
            keys, _ = front_matter(path, decoded(path, data))
            rules |= {resolved_rule(r) for r in TOOL_RULE.findall(keys.get(ALLOWED_TOOLS_KEY, ""))}
    return sorted(rules)


def allow_change(present, wanted, recorded):
    """Return (the rules to add, the rules to remove, the rules katai owns
    after the change) for the settings' rules present, the rules wanted by
    this install, and the rules that the manifest recorded as katai's.

    A rule the person had before katai wanted it stays the person's, so an
    uninstall leaves it.
    """
    owned = [r for r in wanted if r in recorded or r not in present]
    added = [r for r in wanted if r not in present]
    removed = [r for r in recorded if r not in wanted and r in present]
    return added, removed, owned


def with_allow_rules(settings, added, removed):
    """Return the settings with removed taken out of `permissions.allow` and
    added put at its end, dropping `allow` and `permissions` where they are
    left empty."""
    permissions = dict(settings.get("permissions", {}))
    allow = [r for r in permissions.get("allow", []) if r not in removed] + added
    if allow:
        permissions["allow"] = allow
    else:
        permissions.pop("allow", None)
    rest = {k: v for k, v in settings.items() if k != "permissions"}
    return {**rest, "permissions": permissions} if permissions else rest


def is_toml(path):
    """Return whether the settings file at path is TOML, by its ending, and not JSON."""
    return path.endswith(".toml")


def read_settings(path):
    """Return the settings file at path as a document, a dict for JSON and a
    tomlkit document for TOML, by the file's ending, or an empty document
    where the file does not exist.

    Raises InstallError that names path where the file does not parse, where
    a JSON file holds no object or its `permissions.allow` is no list, or
    where tomlkit is missing for a TOML file, and then names
    `uv run install.py`.
    """
    toml = is_toml(path)
    # The check comes before the file is opened, so that an install that
    # names Codex stops without tomlkit also where `config.toml` does not
    # exist yet.
    if toml and tomlkit is None:
        raise InstallError("%s: the installer needs the package tomlkit to edit this file; "
                           "run it as `uv run install.py`" % path)
    try:
        with open(path) as f:
            text = f.read()
    except FileNotFoundError:
        return tomlkit.document() if toml else {}
    try:
        settings = tomlkit.parse(text) if toml else json.loads(text)
    except ValueError as e:
        raise InstallError("%s: no %s (%s)" % (path, "TOML" if toml else "JSON", e)) from e
    if not isinstance(settings, dict) or not isinstance(settings.get("permissions", {}), dict) \
            or not isinstance(settings.get("permissions", {}).get("allow", []), list):
        raise InstallError("%s: not an object whose permissions.allow is a list" % path)
    return settings


def write_settings(path, settings):
    """Write settings at path in the format of the file's ending, or remove
    the file where a JSON document has no key or a TOML document writes as
    no text."""
    if is_toml(path):
        text = tomlkit.dumps(settings)
    else:
        # The person's own values may hold any text, which stays as it was
        # written and is not escaped.
        text = json.dumps(settings, indent=2, ensure_ascii=False) + "\n" if settings else ""
    # A file that only katai's keys filled goes with them. A TOML file that
    # still holds the person's comments writes as text, and stays.
    if not text:
        if os.path.exists(path):
            os.remove(path)
        return
    os.makedirs(os.path.dirname(path), exist_ok=True)
    temporary = path + ".katai.tmp"
    with open(temporary, "w") as f:
        f.write(text)
    # The rename leaves the old file whole where the process stops before it.
    os.replace(temporary, path)


def checked_document(doc, keys, file):
    """Return doc, a settings document read from file, after checking that
    each path of keys can be read and written in it.

    Raises InstallError that names file and the key's path where a part of
    the path holds no table, or where the key of a RequiredEntries holds no
    list.
    """
    for k in keys:
        table = doc
        for part in k.path[:-1]:
            table = table.get(part, {})
            # A part that holds a value other than a table, such as
            # `multi_agent_v2 = true`, stops the run, because a write below
            # it would replace the person's value.
            if not isinstance(table, dict):
                raise InstallError("%s: %s holds no table" % (file, ".".join(k.path)))
        # JSON's array and tomlkit's array both read as a Python list.
        if isinstance(k.value, RequiredEntries) and \
                not isinstance(table.get(k.path[-1], []), list):
            raise InstallError("%s: %s holds no list" % (file, ".".join(k.path)))
    return doc


def read_key(doc, path):
    """Return the value at path in doc, a document that `checked_document`
    checked, or ABSENT where doc does not hold it."""
    for part in path:
        if part not in doc:
            return ABSENT
        doc = doc[part]
    return doc


def missing_key(doc, key):
    """Return key as far as doc does not meet it: a RequiredEntries with only
    the entries that its list lacks, the key itself for an unmet Scalar, or
    None where doc meets it."""
    present = read_key(doc, key.path)
    if isinstance(key.value, RequiredEntries):
        lacking = tuple(e for e in key.value.entries if present is ABSENT or e not in present)
        return key._replace(value=RequiredEntries(lacking)) if lacking else None
    # An absent key reads as the Scalar's default, so pi's
    # `enableSkillCommands` is unmet only where the person set it false.
    value = key.value.default if present is ABSENT else present
    return None if value == key.value.value else key


def missing_settings(doc, settings):
    """Return each Setting of settings that doc does not meet, with only its
    unmet keys, as `missing_key` gives them."""
    missing = []
    for s in settings:
        keys = tuple(m for m in (missing_key(doc, k) for k in s.keys) if m)
        if keys:
            missing.append(s._replace(keys=keys))
    return missing


def plugin_state(listing, plugin):
    """Return "enabled", "disabled" or "missing" for plugin in listing, the
    JSON list of the agent's plugins, each an object with `id` and `enabled`.

    Raises InstallError where listing is no such list.
    """
    try:
        plugins = json.loads(listing)
        if not isinstance(plugins, list):
            raise TypeError("not a list")
        found = [p for p in plugins if p["id"] == plugin]
    except (ValueError, KeyError, TypeError) as e:
        raise InstallError("the list of plugins is not a JSON list of plugins (%s)" % e) from e
    if not found:
        return "missing"
    return "enabled" if found[0].get("enabled") else "disabled"


def plugin_commands(h, state):
    """Return the commands that make the handover plugin h enabled from state."""
    if state == "disabled":
        return [[h.cli, "plugin", "enable", h.plugin]]
    return [[h.cli, "plugin", "marketplace", "add", h.marketplace],
            [h.cli, "plugin", "install", h.plugin]]


def listed_state(h, plugins):
    """Return the state of the handover plugin h in the agent's list of
    plugins, or None with the reason where the list cannot be read."""
    status, stdout, stderr = plugins.run([h.cli, "plugin", "list", "--json"])
    if status != 0:
        return None, (stderr.strip().splitlines() or ["exit status %d" % status])[-1]
    return plugin_state(stdout, h.plugin), None


def agent_printer(agent, out):
    """Return a function that prints one line on out, opened by the agent's
    name, as the installer prints each change."""
    return lambda line: out.write("%s: %s\n" % (agent, line))


def checked_handover(agent, h, plugins, dry_run, out):
    """Return the tool of the handover plugin h where the agent has the
    plugin enabled after the check, or None, and print what happened.

    Raises InstallError where the list of plugins is no JSON list.
    """
    # 1. We read whether the plugin is enabled. A list that cannot be read,
    #    as where the agent's command is missing, leaves the handover off.
    # 2. Where it is not, we ask, and print the commands where nobody
    #    answers yes, so that the person can run them later. A dry run asks
    #    nothing.
    # 3. On yes we run the commands. One may fail where its work is already
    #    done, such as a marketplace that is already added, so the list read
    #    again decides.
    say = agent_printer(agent, out)

    # 1. read the state
    state, reason = listed_state(h, plugins)
    if state is None:
        say("the handover plugin stays off: `%s plugin list` failed (%s)" % (h.cli, reason))
        return None
    if state == "enabled":
        say("handover %s" % h.tool)
        return h.tool

    # 2. ask
    commands = plugin_commands(h, state)
    question = ("The plugin %s is %s. It hands a session over to a fresh one between katai's "
                "stages, which saves tokens. Install it now?" % (h.plugin, state))
    if dry_run or not plugins.ask(question):
        say("the handover plugin %s is %s; to use it, run:" % (h.plugin, state))
        for c in commands:
            say("  " + " ".join(c))
        return None

    # 3. run, then read again
    for c in commands:
        plugins.run(c)
    state, reason = listed_state(h, plugins)
    if state != "enabled":
        say("the handover plugin stays off: it is %s after the install" % (state or reason))
        return None
    say("handover %s" % h.tool)
    return h.tool


def run_command(argv):
    """Run a command and return (exit status, stdout, stderr), with status
    127 where the command cannot be started."""
    try:
        done = subprocess.run(argv, capture_output=True, text=True)
    except OSError as e:
        return 127, "", str(e)
    return done.returncode, done.stdout, done.stderr


def ask_on_terminal(question):
    """Ask question on the terminal and return whether the answer is yes, or
    None where stdin is no terminal."""
    if not sys.stdin.isatty():
        return None
    return input(question + " [y/N] ").strip().lower() in ("y", "yes")


def settings_paths(home, env):
    """Return the folders that a Setting names, by placeholder: the state
    folder, and the cache folder of the review watch."""
    moved_cache = env.get("XDG_CACHE_HOME")
    # The review watch keeps its state below `XDG_CACHE_HOME` where that
    # variable is set, and below `~/.cache` otherwise.
    cache = os.path.abspath(moved_cache) if moved_cache else os.path.join(home, CACHE_FOLDER)
    return {
        "state_folder": os.path.join(home, *STATE_FOLDER),
        "watch_cache": os.path.join(cache, WATCH_FOLDER),
    }


def filled_settings(settings, paths):
    """Return settings with each placeholder in an entry filled from paths."""
    def filled(k):
        if isinstance(k.value, RequiredEntries):
            return k._replace(value=RequiredEntries(tuple(fill(e, paths) for e in k.value.entries)))
        return k

    return tuple(s._replace(keys=tuple(filled(k) for k in s.keys)) for s in settings)


def setting_lines(s):
    """Return the lines that show the person setting s: its reason, then each
    key with what katai writes there."""
    lines = ["- " + s.reason]
    for k in s.keys:
        # Each value is written as JSON, which reads the same as TOML for a
        # path and a boolean, such as `"/h/.local/state/katai"` and `true`.
        if isinstance(k.value, RequiredEntries):
            what = "add " + ", ".join(json.dumps(e) for e in k.value.entries)
        else:
            what = "set to " + json.dumps(k.value.value)
        lines.append("    %s: %s" % (".".join(k.path), what))
    return lines


def parse_args(argv):
    """Parse `install | uninstall`, one or more agents, `--home`, `--dry-run`
    and `--force`."""
    p = argparse.ArgumentParser(
        prog="install.py", description="Install katai's skills into a coding agent."
    )
    p.add_argument("command", choices=("install", "uninstall"))
    p.add_argument("agents", nargs="+", choices=sorted(PROFILES))
    # A test and a trial install pass a scratch folder, and every path the
    # installer touches then lies below it.
    p.add_argument("--home", help="install below this folder, and read no agent's variable")
    p.add_argument("--dry-run", action="store_true", help="print what each agent's install would change on the disk as it is now, and change nothing")
    p.add_argument("--force", action="store_true", help="overwrite or remove a file in conflict")
    return p.parse_args(argv)


def install_agents(args, source, default_home, env, out, err, plugins=None):
    """Install or uninstall for each agent of args, print each change on out
    before it is applied, and return the exit status.

    plugins runs the agent's plugin commands and asks the person, and None
    leaves every handover plugin unchecked and records no handover tool.

    Returns 1 when a path of an agent is in conflict: that agent gets nothing
    written, the agents handled before it stay as this run left them, and the
    agents after it are not handled.
    Returns 2 when an InstallError or an error of the file system stops the
    run, with the one line `install: <message>` on err, as the step check of
    the standards reports an error.
    """
    # Each agent is handled alone, with the manifest as the agent before it
    # left it, so that the second agent of a shared folder adopts what the
    # first one wrote. The skills are read once, before the first agent.
    #
    # 1. We compute what the agent gets, which is nothing for an uninstall.
    # 2. We decide each path's change from the manifest and the disk. Only the
    #    paths of the rendering and of the manifest are read from the disk.
    # 3. A conflict ends the run before any file of this agent is touched, so
    #    that an agent's install is whole or absent.
    # 4. We apply the changes and then record them, with the agent's default
    #    models for an install. After a crash between the two, the next
    #    install adopts each file that was written whole, and drops the record
    #    of each file that was removed. A file cut short by the crash matches
    #    no hash and is a conflict.
    # 5. We add the permission rules that the install wants to the agent's
    #    settings and remove the ones katai recorded and no longer wants, an
    #    uninstall wanting none. Then we check the handover plugin, for an
    #    install only, and record the rules and the tool with the files.
    # 6. After an install, also a dry run, we print the settings of the
    #    agent's profile that its settings file does not meet yet. An
    #    uninstall prints none.
    home, env = home_and_env(args.home, default_home, env)
    manifest = os.path.join(home, *MANIFEST_PATH)
    try:
        skills = with_parsed_subagents(read_skills(source)) if args.command == "install" else {}
        for agent in args.agents:
            # 1. compute what the agent gets
            profile = PROFILES[agent]
            # An uninstall passes no defaults, which drops the agent's entry.
            defaults = profile.default_models if args.command == "install" else None
            roots = (root(profile.skills_root, profile, home, env),
                     root(profile.subagents_root, profile, home, env))
            recorded = read_manifest(manifest)
            rendered = rendering(skills, profile, *roots)

            # 2. decide
            on_disk = disk_hashes(set(rendered) | set(recorded.files))
            decided = decide_changes(rendered, recorded.files, on_disk, agent, args.force)

            # 3. stop on a conflict
            found = [c for c in decided if c.kind == CONFLICT]
            if found:
                print("\n".join(conflict_lines(found)), file=err)
                return 1

            # 4. apply
            for c in decided:
                print("%s: %s %s" % (agent, c.kind, c.path), file=out)
            # A dry run records nothing, so the second agent of a shared folder
            # lists the writes that the first one would make.
            if not args.dry_run:
                apply_changes(decided, roots)

            # 5. the rules and the handover, then record
            agent_record = None
            if args.command == "install":
                agent_record = AgentRecord(None, [])
            mine = recorded.agents.get(agent, AgentRecord(None, []))
            if profile.writes_allow_rules:
                settings_file = root(profile.settings_file, profile, home, env)
                settings = read_settings(settings_file)
                wanted = allow_rules(rendered, roots[0])
                added, removed, owned = allow_change(
                    settings.get("permissions", {}).get("allow", []), wanted, mine.allow)
                for kind, rules in (("allow", added), ("disallow", removed)):
                    for r in rules:
                        print("%s: %s %s in %s" % (agent, kind, r, settings_file), file=out)
                if (added or removed) and not args.dry_run:
                    write_settings(settings_file, with_allow_rules(settings, added, removed))
                if agent_record is not None:
                    agent_record = agent_record._replace(allow=owned)
            if agent_record is not None and profile.handover:
                if plugins is None:
                    print("%s: the handover plugin is not checked" % agent, file=out)
                else:
                    tool = checked_handover(agent, profile.handover, plugins, args.dry_run, out)
                    agent_record = agent_record._replace(handover_tool=tool)
            if not args.dry_run:
                write_manifest(manifest,
                               next_manifest(recorded, decided, agent, defaults, agent_record))

            # 6. print the missing settings
            if args.command == "install":
                settings_file = root(profile.settings_file, profile, home, env)
                doc = read_settings(settings_file)
                settings = filled_settings(profile.settings, settings_paths(home, env))
                missing = missing_settings(
                    checked_document(doc, [k for s in settings for k in s.keys], settings_file),
                    settings)
                if missing:
                    out.write("katai needs these settings in %s:\n" % settings_file)
                    out.write("".join(l + "\n" for s in missing for l in setting_lines(s)))
    except (InstallError, OSError) as e:
        print("install: %s" % e, file=err)
        return 2
    return 0


def main():
    """Run the installer from the clone that holds this file, and exit with its status."""
    args = parse_args(sys.argv[1:])
    source = os.path.dirname(os.path.abspath(__file__))
    home = os.path.expanduser("~")
    # A trial install below `--home` runs no command of an agent, because the
    # agent's plugins live in the real configuration.
    plugins = None if args.home else Plugins(run_command, ask_on_terminal)
    sys.exit(install_agents(args, source, home, os.environ, sys.stdout, sys.stderr, plugins))


if __name__ == "__main__":
    main()
