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
plugin (record 0021). An install also reads each agent's settings file, lists
the settings that katai still needs there, asks once whether to apply them
all, and records each key that it wrote. An uninstall is an install of
nothing, so it removes what an install wrote. It asks once whether to take
back the settings that katai applied, and it leaves the plugin installed.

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
# agent's folder. The settings that the installer applies name the state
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
# agent's own default. A default of None meets no value, so an absent key
# then counts as missing.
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
# settings, as path parts that the function `root` resolves as it resolves
# the other roots, and the installer reads the file as JSON or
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
# An install records each key that it wrote into an agent's settings file, so
# that an uninstall can take it back. Each record is one of three types.
# AddedEntries holds the entries that katai added to the list at `path`,
# without an entry the person had before, such as the permission rules at
# `permissions.allow`.
AddedEntries = namedtuple("AddedEntries", "path entries")
# AddedKey says that katai wrote `value` at `path`, which the file did not
# hold.
AddedKey = namedtuple("AddedKey", "path value")
# ChangedValue says that katai wrote `value` at `path` over the person's
# value `before`.
ChangedValue = namedtuple("ChangedValue", "path value before")
# What an install records of one agent beside its files: the handover tool
# that a session of the agent has, or None, and `written_keys`, the records
# of the keys that the install wrote into the agent's settings file and that
# the file still holds, the permission rules among them.
AgentRecord = namedtuple("AgentRecord", "handover_tool written_keys")
# Claude Code reads its permission rules from this key of `settings.json`.
# An uninstall removes the rules that katai added there whatever the answer
# to the settings question, because the install wrote them without asking
# (ADR-0017).
ALLOW_PATH = ("permissions", "allow")
# One edit of a settings document, which `apply_edits` makes, and which the
# installer prints before it makes it. ListEdit takes `removed` out of the
# list at `path` and appends `added`.
ListEdit = namedtuple("ListEdit", "path added removed")
# ValueEdit writes `value` at `path`, and KeyRemoval deletes the key at
# `path`.
ValueEdit = namedtuple("ValueEdit", "path value")
KeyRemoval = namedtuple("KeyRemoval", "path")
# The commands that the installer runs and the question it asks, so that a
# test passes its own. `run` takes a command as a list of words and returns
# (exit status, stdout, stderr). It is None where the installer runs no
# command of an agent, as under `--home`, and then no handover plugin is
# checked. `ask` takes a question and returns True for yes, False for no,
# and None where nobody can answer, as without a terminal.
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
    # Only an install of Codex renders this file, and step 1 of
    # `install_agents` has already stopped such a run without tomlkit, when
    # `read_settings` read `config.toml`.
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


def plain_value(v):
    """Return v as a plain Python value, where tomlkit gave it as one of its
    own types, such as a table or a string, so that the value before in a
    ChangedValue and a value in a message are plain JSON."""
    return v.unwrap() if hasattr(v, "unwrap") else v


def written_key_json(r):
    """Return the manifest's JSON form of r, the record of one key that an
    install wrote."""
    # AddedEntries writes `entries`, ChangedValue writes `value` and
    # `before`, and AddedKey writes only `value`, so that
    # `parsed_written_key` tells the kinds apart by the keys of a form, also
    # where `before` is null.
    form = {"path": list(r.path)}
    if isinstance(r, AddedEntries):
        return {**form, "entries": list(r.entries)}
    if isinstance(r, ChangedValue):
        return {**form, "value": r.value, "before": r.before}
    return {**form, "value": r.value}


def parsed_written_key(d):
    """Return the record that d, a record's JSON form as `written_key_json`
    writes it, describes.

    Raises KeyError or TypeError where d has another form, which
    `read_manifest` reports.
    """
    path = tuple(d["path"])
    if "entries" in d:
        return AddedEntries(path, list(d["entries"]))
    # The key's presence decides, because a ChangedValue may hold a `before`
    # of null, which a test of the value would read as an AddedKey.
    if "before" in d:
        return ChangedValue(path, d["value"], d["before"])
    return AddedKey(path, d["value"])


def read_manifest(path):
    """Return the recorded Manifest, or one that records nothing where no
    manifest exists.

    Raises InstallError that names path when the file is no manifest.
    """
    try:
        with open(path) as f:
            data = json.load(f)
        files = {p: WrittenFile(e["sha256"], tuple(e["agents"])) for p, e in data["files"].items()}
        # A manifest without `installs` or `agents`, as the first katai wrote
        # it, reads as one that records no install, no handover tool and no
        # key written into a settings file. An agent's record without
        # `written_keys`, as a katai before the applied settings wrote it,
        # raises KeyError, which the `except` below reports.
        agents = {a: AgentRecord(r["handover_tool"], [parsed_written_key(k) for k in r["written_keys"]])
                  for a, r in data.get("agents", {}).items()}
        return Manifest(files, dict(data.get("installs", {})), agents)
    except FileNotFoundError:
        return Manifest({}, {}, {})
    except (ValueError, KeyError, TypeError, AttributeError) as e:
        raise InstallError("%s: not a manifest of this katai (%s); uninstall with the katai that "
                           "wrote it, or remove it and the files it names" % (path, e)) from e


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
        # A record holds a path as a tuple and its kind in its type, so each
        # goes through `written_key_json`.
        agents = {a: {"handover_tool": r.handover_tool,
                      "written_keys": [written_key_json(k) for k in r.written_keys]}
                  for a, r in recorded.agents.items()}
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


def entries_change(present, wanted, recorded):
    """Decide how a list changes so that it holds the entries this run wants.

    present holds the entries of the list, wanted the entries that this run
    wants there, and recorded the entries that the manifest recorded as
    katai's. Returns (the entries to add, the entries to remove, the entries
    that katai owns after the change).

    An entry the person had before katai wanted it stays the person's, so an
    uninstall, which wants no entry, leaves it.
    """
    owned = [e for e in wanted if e in recorded or e not in present]
    added = [e for e in wanted if e not in present]
    removed = [e for e in recorded if e not in wanted and e in present]
    return added, removed, owned


def is_toml(path):
    """Return whether the settings file at path is TOML, by its ending, and not JSON."""
    return path.endswith(".toml")


def read_settings(path):
    """Return the settings file at path as a document, a dict for JSON and a
    tomlkit document for TOML, by the file's ending, or an empty document
    where the file does not exist.

    Raises InstallError that names path where the file does not parse, where
    a JSON file holds no object, or where tomlkit is missing for a TOML file.
    The message of the last case names the command `uv run install.py`.
    """
    toml = is_toml(path)
    # The check comes before the file is opened, so that an install that
    # names Codex stops without tomlkit also where `config.toml` does not
    # exist yet.
    if toml and tomlkit is None:
        raise InstallError("%s: the installer needs the package tomlkit to edit this file; "
                           "run it as `uv run install.py`" % path)
    try:
        with open(path, encoding="utf-8") as f:
            text = f.read()
    except FileNotFoundError:
        return tomlkit.document() if toml else {}
    try:
        settings = tomlkit.parse(text) if toml else json.loads(text)
    except ValueError as e:
        raise InstallError("%s: no %s (%s)" % (path, "TOML" if toml else "JSON", e)) from e
    # `checked_document` checks each key that the installer reads, such as
    # `permissions.allow`, so only the top of the file is checked here. A
    # TOML document is always a table, so only a JSON file fails the check.
    if not isinstance(settings, dict):
        raise InstallError("%s: no JSON object" % path)
    return settings


def write_settings(path, settings):
    """Write settings at path in the format of the file's ending, or remove
    the file where a JSON document has no key or a TOML document writes as
    no text."""
    if is_toml(path):
        text = tomlkit.dumps(settings)
    elif settings:
        # The person's own values may hold any text, which stays as it was
        # written and is not escaped. Both files are read and written as
        # UTF-8.
        text = json.dumps(settings, indent=2, ensure_ascii=False) + "\n"
    else:
        text = ""
    # A file that only katai's keys filled goes with them. A TOML file that
    # still holds the person's comments writes as text, and stays.
    if not text:
        if os.path.exists(path):
            os.remove(path)
        return
    os.makedirs(os.path.dirname(path), exist_ok=True)
    temporary = path + ".katai.tmp"
    with open(temporary, "w", encoding="utf-8") as f:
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
        for depth in range(1, len(k.path)):
            table = table.get(k.path[depth - 1], {})
            # A part that holds a value other than a table, such as
            # `multi_agent_v2 = true`, stops the run, because a write below
            # it would replace the person's value.
            if not isinstance(table, dict):
                raise InstallError("%s: %s holds %s, which is no table" % (
                    file, ".".join(k.path[:depth]), json.dumps(plain_value(table))))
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


def same_value(a, b):
    """Return whether a and b are the same value of a settings file."""
    # Python reads `1 == True`, and a file that holds `1` where katai wants
    # `true` does not hold katai's value.
    return a == b and isinstance(a, bool) == isinstance(b, bool)


def scalar_met(present, s):
    """Return whether present, a key's value or ABSENT, meets the Scalar s."""
    # An absent key reads as the Scalar's default, so pi's
    # `enableSkillCommands` is unmet only where the person set it false.
    return same_value(s.default if present is ABSENT else present, s.value)


def missing_key(doc, key):
    """Return key as far as doc does not meet it: a RequiredEntries with only
    the entries that its list lacks, the key itself for an unmet Scalar, or
    None where doc meets it."""
    present = read_key(doc, key.path)
    if isinstance(key.value, RequiredEntries):
        lacking = tuple(e for e in key.value.entries if present is ABSENT or e not in present)
        return key._replace(value=RequiredEntries(lacking)) if lacking else None
    return None if scalar_met(present, key.value) else key


def missing_settings(doc, settings):
    """Return each Setting of settings that doc does not meet, with only its
    unmet keys, as `missing_key` gives them."""
    missing = []
    for s in settings:
        keys = tuple(m for m in (missing_key(doc, k) for k in s.keys) if m)
        if keys:
            missing.append(s._replace(keys=keys))
    return missing


def keys_of(settings):
    """Return the SettingKey values of every Setting of settings."""
    return tuple(k for s in settings for k in s.keys)


def rules_keys(profile, rules):
    """Return the SettingKey that makes the agent's settings file hold the
    permission rules, or none where the agent of profile reads no such
    rules."""
    return (SettingKey(ALLOW_PATH, RequiredEntries(tuple(rules))),) if profile.writes_allow_rules else ()


def keys_of_records(records):
    """Return the SettingKey that each record of records stands for, so that
    a document can be checked for the paths that an uninstall writes."""
    return tuple(
        SettingKey(r.path, RequiredEntries(tuple(r.entries)) if isinstance(r, AddedEntries)
                   else Scalar(r.value, None))
        for r in records
    )


def split_rules_records(records):
    """Return (the records of the permission rules, the other records) of
    records.

    The settings question covers only the other records, because the install
    writes the rules without asking (ADR-0017).
    """
    return ([r for r in records if r.path == ALLOW_PATH],
            [r for r in records if r.path != ALLOW_PATH])


def kept_written_keys(doc, records):
    """Return the records of records that doc still bears out: of an
    AddedEntries the entries that its list still holds, and an AddedKey or a
    ChangedValue whose key still reads katai's value."""
    kept = []
    for r in records:
        present = read_key(doc, r.path)
        if isinstance(r, AddedEntries):
            held = [e for e in r.entries if present is not ABSENT and e in present]
            if held:
                kept.append(r._replace(entries=held))
        # A key that no longer reads katai's value was changed by the person
        # after katai wrote it, so the value is the person's and the record
        # goes.
        elif present is not ABSENT and same_value(present, r.value):
            kept.append(r)
    return kept


def key_edit(doc, key, recorded):
    """Return (the edit that makes doc meet key or None, the record of what
    katai owns at key's path after it or None), where recorded is the last
    install's record of that path or None."""
    present = read_key(doc, key.path)
    if isinstance(key.value, RequiredEntries):
        added, removed, owned = entries_change(
            [] if present is ABSENT else list(present), list(key.value.entries),
            recorded.entries if recorded else [])
        edit = ListEdit(key.path, added, removed) if added or removed else None
        return edit, (AddedEntries(key.path, owned) if owned else None)
    if scalar_met(present, key.value):
        # A value that katai recorded and the file still holds stays katai's,
        # and a value the person set before katai stays theirs, so only a
        # record that doc bears out carries over.
        kept = kept_written_keys(doc, [recorded] if recorded else [])
        return None, (kept[0] if kept else None)
    if present is ABSENT:
        return ValueEdit(key.path, key.value.value), AddedKey(key.path, key.value.value)
    return (ValueEdit(key.path, key.value.value),
            ChangedValue(key.path, key.value.value, plain_value(present)))


def install_edits(doc, keys, recorded):
    """Return (the edits that make doc meet keys, the records of every key
    that katai wrote and doc holds after the edits).

    keys holds the SettingKey values that this run writes: the permission
    rules always, and the settings of the question on yes. recorded holds the
    records of the agent's last install.
    """
    # The records come from the last install and from this run. A record of
    # the last install stays for each key that this run does not write, and
    # each key that it writes gets an edit where doc does not meet it and a
    # record of what katai owns there.
    #
    # 1. We keep each record of a key outside keys that doc still bears out.
    #    A run whose settings question was answered no passes only the
    #    rules' key, and keeps the records of the settings that an earlier
    #    install applied.
    # 2. We write each key of keys. A list goes through `entries_change`,
    #    which adds the entries that the list lacks, drops the entries that
    #    katai recorded and no longer wants, and says which entries katai
    #    owns. A value that doc does not meet records the person's value
    #    before as a ChangedValue, or an AddedKey where the key was absent,
    #    so that an uninstall can put back what was there. A value that doc
    #    meets keeps the record of the last install where it has one.

    # 1. keep the records of the other keys
    written = {k.path for k in keys}
    records = kept_written_keys(doc, [r for r in recorded if r.path not in written])

    # 2. write each key
    last = {r.path: r for r in recorded}
    edits = []
    for k in keys:
        edit, record = key_edit(doc, k, last.get(k.path))
        edits += [edit] if edit else []
        records += [record] if record else []
    return edits, records


def take_back_edits(doc, records):
    """Return the edits that take each key of records in doc back to what it
    held before katai wrote it.

    A record that doc no longer bears out gives no edit, because the person
    changed its key since.
    """
    edits = []
    for r in kept_written_keys(doc, records):
        if isinstance(r, AddedEntries):
            edits.append(ListEdit(r.path, [], r.entries))
        elif isinstance(r, ChangedValue):
            edits.append(ValueEdit(r.path, r.before))
        else:
            edits.append(KeyRemoval(r.path))
    return edits


def holds_comment(c):
    """Return whether c, an empty list or table of a settings document, holds
    a comment line of the person's."""
    # Without tomlkit every document is JSON, which holds no comment.
    if tomlkit is None:
        return False
    # tomlkit keeps the person's comment lines. A table keeps them in the
    # body of its container. An array keeps them in its own text, and an
    # empty array holds no value, so each `#` in its text opens a comment.
    if isinstance(c, tomlkit.items.Table):
        return any(isinstance(i, tomlkit.items.Comment) for _, i in c.value.body)
    return isinstance(c, tomlkit.items.Array) and not c and "#" in c.as_string()


def is_empty_container(v):
    """Return whether v is a list or a table that holds no entry, no key and
    no comment."""
    return isinstance(v, (list, dict)) and not v and not holds_comment(v)


def apply_edits(doc, edits):
    """Make each edit in doc, a document that `read_settings` returned, which
    changes in place.

    A path's missing tables are created, and a list or a table that an edit
    leaves empty is deleted.
    """
    # The function changes doc in place, so that tomlkit keeps the comments
    # and the key order of a TOML file, and the caller writes doc back.
    #
    # 1. We walk to the table that holds the edit's key, and create each
    #    table that the path lacks.
    # 2. We change the key: a ListEdit removes its entries from the list and
    #    appends the added ones, a ValueEdit writes its value, and a
    #    KeyRemoval deletes the key.
    # 3. We delete the list or the tables that step 2 left empty, from the
    #    key up the path, so that an uninstall leaves no `[features]` or
    #    `permissions` that katai created. A TOML table that holds no key and
    #    still holds a comment of the person's is not empty, and stays. An
    #    empty list or table that the person had before katai wrote below it
    #    goes too, and so does an empty one that a ValueEdit puts back,
    #    because the walk cannot tell the person's empty container from one
    #    that katai created. An uninstall restores values and not empty
    #    containers (ADR-0017).
    for e in edits:
        # 1. walk to the key's table
        table = doc
        for part in e.path[:-1]:
            if part not in table:
                table[part] = {}
            table = table[part]
        key = e.path[-1]

        # 2. change the key
        if isinstance(e, ListEdit):
            if key not in table:
                table[key] = []
            entries = table[key]
            for x in e.removed:
                entries.remove(x)
            for x in e.added:
                entries.append(x)
        elif isinstance(e, ValueEdit):
            table[key] = e.value
        else:
            del table[key]

        # 3. delete what is left empty
        for depth in range(len(e.path), 0, -1):
            value = read_key(doc, e.path[:depth])
            # A KeyRemoval leaves no value at the key itself, and the walk
            # goes on to the table that held it.
            if value is ABSENT:
                continue
            if not is_empty_container(value):
                break
            del read_key(doc, e.path[:depth - 1])[e.path[depth - 1]]


def edit_lines(e):
    """Return the lines that name edit e, as the installer prints each change
    before it makes it: one line per entry of a list, and one line for a
    value or a removal."""
    key = ".".join(e.path)
    if isinstance(e, ListEdit):
        # An entry is printed as it is, because a permission rule holds
        # quotes that JSON would escape.
        return (["add %s to %s" % (x, key) for x in e.added]
                + ["remove %s from %s" % (x, key) for x in e.removed])
    if isinstance(e, ValueEdit):
        return ["set %s to %s" % (key, json.dumps(e.value))]
    return ["remove %s" % key]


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


def answered_yes(question, ask, dry_run):
    """Ask question once through ask and return whether the person said yes.

    Returns False without asking in a dry run and where ask is None, and
    returns False where ask returns None because nobody could answer.
    """
    # A dry run changes nothing, so it asks nothing, and the caller prints
    # what it would have asked about.
    if dry_run or ask is None:
        return False
    return ask(question) is True


def checked_handover(agent, h, plugins, dry_run, out):
    """Return the tool of the handover plugin h where the agent has the
    plugin enabled after the check, or None, and print what happened.

    Raises InstallError where the list of plugins is no JSON list.
    """
    # 1. We read whether the plugin is enabled. A list that cannot be read,
    #    as where the agent's command is missing, leaves the handover off.
    # 2. Where it is not, we ask through `answered_yes`, and print the
    #    commands where nobody answers yes, so that the person can run them
    #    later.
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
    if not answered_yes(question, plugins.ask, dry_run):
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
    # variable is set, and below `~/.cache` otherwise. A relative variable
    # is resolved against the folder where the installer runs, as `root`
    # resolves an agent's variable, and the watch may run elsewhere. The XDG
    # specification asks for an absolute path in the variable.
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


def taken_back_line(r):
    """Return the line that shows what taking record r back does to its key."""
    key = ".".join(r.path)
    if isinstance(r, AddedEntries):
        return "- %s: remove %s" % (key, ", ".join(json.dumps(e) for e in r.entries))
    if isinstance(r, ChangedValue):
        return "- %s: set back to %s" % (key, json.dumps(r.before))
    return "- %s: remove the key" % key


def read_agent_documents(agents, recorded, home, env):
    """Return, per agent, the path of its settings file, the file as a
    document that `checked_document` checked for every key that the run may
    write, and the records of the agent's last install.

    Raises InstallError as `read_settings` and `checked_document` do.
    """
    read = {}
    for agent in agents:
        profile = PROFILES[agent]
        path = root(profile.settings_file, profile, home, env)
        records = recorded.agents.get(agent, AgentRecord(None, [])).written_keys
        # The check reads only the path and the kind of each key, so the
        # rules need not be rendered yet and no placeholder needs a value.
        doc = checked_document(read_settings(path), rules_keys(profile, ()) +
                               keys_of(profile.settings) + keys_of_records(records), path)
        read[agent] = (path, doc, records)
    return read


def question_list(read, installing, paths):
    """Return, per agent, the path of its settings file and what the
    settings question lists for it: the missing Settings for an install, and
    for an uninstall the records that the file still holds, without the
    permission rules.

    read holds what `read_agent_documents` returns, and paths what
    `settings_paths` returns.
    """
    listed = {}
    for agent, (path, doc, records) in read.items():
        if installing:
            listed[agent] = (path, missing_settings(doc, filled_settings(PROFILES[agent].settings, paths)))
        else:
            # The records pass through `kept_written_keys`, so that the
            # question lists only what the file still holds.
            listed[agent] = (path, kept_written_keys(doc, split_rules_records(records)[1]))
    return listed


def question_lines(listed, installing):
    """Return the lines that show what the settings question covers, per
    settings file, or none where it covers nothing."""
    lines = []
    for path, items in listed.values():
        if items:
            lines.append("In %s:" % path)
            lines += [l for i in items
                      for l in (setting_lines(i) if installing else [taken_back_line(i)])]
    if not lines:
        return []
    return ["katai needs these settings:" if installing else "katai applied these settings:"] + lines


def settings_edits(doc, rules, setting_keys, records, installing, yes):
    """Return (the edits of an agent's settings document doc, the records of
    what katai wrote there after them, which are none for an uninstall).

    rules and setting_keys hold the SettingKey values of the permission rules
    and of the agent's settings, records the records of its last install, and
    yes the answer to the settings question.
    """
    if installing:
        return install_edits(doc, rules + (setting_keys if yes else ()), records)
    # The rules' record goes whatever the answer, because the install wrote
    # the rules without asking. On no the settings stay, and the manifest
    # forgets them with the agent, so that they become the person's.
    rules_records, asked = split_rules_records(records)
    return take_back_edits(doc, rules_records + (asked if yes else [])), []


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


def install_agents(args, source, default_home, env, out, err, plugins):
    """Install or uninstall for each agent of args, print each change on out
    before it is applied, and return the exit status.

    plugins runs the agent's commands and asks the person. A `run` of None
    checks no handover plugin, and an `ask` of None asks nobody.

    Returns 1 when a path of an agent is in conflict: that agent gets nothing
    written, its settings included, the agents handled before it stay as this
    run left them, and the agents after it are not handled.
    Returns 2 when an InstallError or an error of the file system stops the
    run, with the one line `install: <message>` on err, as the step check of
    the standards reports an error.
    """
    # Each agent of the command is handled once and alone, with the manifest
    # as the agent before it left it, so that the second agent of a shared
    # folder adopts what the first one wrote. The skills are read once, and
    # the settings question is asked once, before the first agent, so that
    # one answer covers every agent of the run.
    #
    # 1. We list what the question covers: for an install the settings that
    #    each agent's file still misses, and for an uninstall the settings
    #    that katai applied and the file still holds, without the permission
    #    rules. Each file passes `checked_document` for every key that the
    #    run may write. A file that cannot be read, or a key that it cannot
    #    hold, stops the run here, before anything is written.
    # 2. We print the list and ask once whether to apply it, or to take it
    #    back. Without a terminal and in a dry run nobody is asked, and a
    #    line under the list says that the settings stay as they are.
    # 3. For each agent we compute what it gets, which is nothing for an
    #    uninstall, and decide each path's change from the manifest and the
    #    disk. Only the paths of the rendering and of the manifest are read
    #    from the disk.
    # 4. A conflict ends the run before any file of this agent is touched, so
    #    that an agent's install is whole or absent, its settings included.
    # 5. We apply the changes. After a crash before step 7 records them, the
    #    next install adopts each file that was written whole, and drops the
    #    record of each file that was removed. A file cut short by the crash
    #    matches no hash and is a conflict.
    # 6. We check the handover plugin, for an install only, before the
    #    settings are written. A check that raises stops the run, and the
    #    settings file then holds no setting that the manifest misses.
    # 7. We read the agent's settings file again, edit it once with the
    #    permission rules and, on yes, the settings, write it, and record the
    #    files, the default models, the written keys and the tool. An
    #    uninstall takes them back instead. The file is read again because
    #    the person may have changed it while the question waited. The rules
    #    need no yes, because without them every command of a stage after a
    #    handover asks (ADR-0017).
    home, env = home_and_env(args.home, default_home, env)
    manifest = os.path.join(home, *MANIFEST_PATH)
    installing = args.command == "install"
    try:
        skills = with_parsed_subagents(read_skills(source)) if installing else {}

        # 1. list what the question covers
        # An agent named twice is handled once, so that the person is asked
        # about its handover plugin once.
        agents = list(dict.fromkeys(args.agents))
        paths = settings_paths(home, env)
        listed = question_list(read_agent_documents(agents, read_manifest(manifest), home, env),
                               installing, paths)

        # 2. ask once
        lines = question_lines(listed, installing)
        out.write("".join(l + "\n" for l in lines))
        question = "Apply these settings?" if installing else "Take these settings back?"
        yes = bool(lines) and answered_yes(question, plugins.ask, args.dry_run)
        if lines and not yes:
            out.write("The settings stay as they are.\n")

        for agent in agents:
            # 3. compute and decide
            profile = PROFILES[agent]
            # An uninstall passes no defaults, which drops the agent's entry.
            defaults = profile.default_models if installing else None
            roots = (root(profile.skills_root, profile, home, env),
                     root(profile.subagents_root, profile, home, env))
            recorded = read_manifest(manifest)
            rendered = rendering(skills, profile, *roots)
            on_disk = disk_hashes(set(rendered) | set(recorded.files))
            decided = decide_changes(rendered, recorded.files, on_disk, agent, args.force)

            # 4. stop on a conflict
            found = [c for c in decided if c.kind == CONFLICT]
            if found:
                print("\n".join(conflict_lines(found)), file=err)
                return 1

            # 5. apply
            for c in decided:
                print("%s: %s %s" % (agent, c.kind, c.path), file=out)
            # A dry run records nothing, so the second agent of a shared folder
            # lists the writes that the first one would make.
            if not args.dry_run:
                apply_changes(decided, roots)

            # 6. the handover
            tool = None
            if installing and profile.handover:
                if plugins.run is None:
                    print("%s: the handover plugin is not checked" % agent, file=out)
                else:
                    tool = checked_handover(agent, profile.handover, plugins, args.dry_run, out)

            # 7. edit the settings file, then record
            path = listed[agent][0]
            records = recorded.agents.get(agent, AgentRecord(None, [])).written_keys
            rules = rules_keys(profile, allow_rules(rendered, roots[0]))
            setting_keys = keys_of(filled_settings(profile.settings, paths))
            doc = checked_document(read_settings(path),
                                   rules + setting_keys + keys_of_records(records), path)
            # A yes covers every setting of katai, so a setting that the
            # person removed while the question waited is written too.
            edits, written = settings_edits(doc, rules, setting_keys, records, installing, yes)
            # A dry run answers no, so it prints the edits of the rules alone,
            # and the list of step 2 shows the settings.
            for e in edits:
                for l in edit_lines(e):
                    print("%s: %s in %s" % (agent, l, path), file=out)
            if not args.dry_run:
                if edits:
                    apply_edits(doc, edits)
                    write_settings(path, doc)
                write_manifest(manifest, next_manifest(
                    recorded, decided, agent, defaults,
                    AgentRecord(tool, written) if installing else None))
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
    # agent's plugins live in the real configuration. It still asks the
    # settings question, because its settings files lie below the scratch
    # folder.
    plugins = Plugins(None if args.home else run_command, ask_on_terminal)
    sys.exit(install_agents(args, source, home, os.environ, sys.stdout, sys.stderr, plugins))


if __name__ == "__main__":
    main()
