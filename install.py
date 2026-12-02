#!/usr/bin/env python3
"""Install katai's skills and their subagents into a coding agent.

    python3 install.py install|uninstall <agent>... [--home DIR] [--dry-run] [--force]

The agents are `claude`, `codex` and `pi`. Each has a profile that says where
the agent reads skills and subagents, and in which form it reads a subagent.
An install copies each folder `skills/kt-*` of the clone that holds this
file, fills the skill's own path into its `SKILL.md`, and writes each
subagent of the skill into the agent's folder for subagents. An uninstall is
an install of nothing, so it removes what an install wrote.
"""

import argparse
import fnmatch
import hashlib
import json
import os
import re
import sys
from collections import namedtuple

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
# agent's folder. The settings that the installer prints name the state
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


# A subagent file is markdown with front matter, whose tools line names the
# agent's own tools for the subagent's access. `tools` maps an access to
# those names.
MarkdownForm = namedtuple("MarkdownForm", "tools")
# A subagent file is Codex's TOML, which names no tools, because Codex cannot
# limit a subagent. The type has no field, and the profile's choice of it
# alone picks the form.
TomlForm = namedtuple("TomlForm", "")

# Where one coding agent reads a skill and a subagent, and in which form.
# `agent_folder` is the agent's own folder, as path parts below the home
# folder, and `agent_folder_variable` is the environment variable that moves
# it. A root is path parts below the home folder, or below the agent's own
# folder where it opens with AGENT_FOLDER. `subagent_form` is a MarkdownForm
# or a TomlForm. `settings` is a Settings, or None where katai needs no
# setting of the agent. `gates_by_policy_file` says whether a skill that only
# the owner may open gets a policy file, which is the only gate that Codex
# reads. `default_models` maps a role to the model id that the agent passes
# when it starts a subagent of that role, or to SESSION. An install records
# them in the manifest, where `role_models.py` of kt-standards reads them, so
# that no script of a skill names a vendor's model. The next run of `kt-start`
# asks the owner for a role without an entry, and it asks nothing for a role
# on SESSION.
Profile = namedtuple(
    "Profile",
    "agent_folder agent_folder_variable skills_root subagents_root subagent_form settings"
    " gates_by_policy_file default_models",
)
# The settings that katai needs of one agent. `file` is the file in which the
# agent keeps its settings, as parts that `root` takes. `lines` holds one line
# per setting, with the setting's key and why katai needs it, and with
# `{{state_folder}}` and `{{watch_cache}}` where the line names a path.
Settings = namedtuple("Settings", "file lines")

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
        # Claude Code grants its file tools a folder outside the project by
        # `permissions.additionalDirectories`. The review watch runs as a
        # shell command, which writes its cache folder without that setting,
        # as the watches of this repository's own builds have.
        settings=Settings((AGENT_FOLDER, "settings.json"), (
            '`permissions.additionalDirectories` lists "{{state_folder}}": katai keeps '
            "its plans and notes there, outside the project",
        )),
        gates_by_policy_file=False,
        # Claude Code takes only its aliases as the model of a call. The
        # smallest model explores, a mid-size model traces, and judge runs on
        # the session's model, which Claude Code gives a call without a model.
        default_models={"explore": "haiku", "trace": "sonnet", "judge": SESSION},
    ),
    # Codex reads user skills from `~/.agents/skills/`, and subagents as TOML
    # from `agents/` in its own folder, which `CODEX_HOME` moves.
    "codex": Profile(
        agent_folder=(".codex",),
        agent_folder_variable="CODEX_HOME",
        skills_root=(".agents", "skills"),
        subagents_root=(AGENT_FOLDER, "agents"),
        subagent_form=TomlForm(),
        # Codex's sandbox writes outside the project only below
        # `writable_roots`, and reaches the network only with
        # `network_access`, both in the table `[sandbox_workspace_write]`.
        settings=Settings((AGENT_FOLDER, "config.toml"), (
            '`writable_roots` of `[sandbox_workspace_write]` lists "{{state_folder}}" and '
            '"{{watch_cache}}": katai keeps its plans there, and the review watch its state',
            "`network_access = true` in `[sandbox_workspace_write]`: `gh` reaches GitHub",
            # Codex's tool that starts a subagent takes a model only behind
            # this feature. Its documentation does not name the setting, and
            # its source does, in codex-rs/features/src/feature_configs.rs
            # (`MultiAgentV2ConfigToml`) and lib.rs (the key `multi_agent_v2`).
            "`enabled = true` and `expose_spawn_agent_model_overrides = true` in "
            "`[features.multi_agent_v2]`: a session passes the model of a subagent's role "
            "when it starts the subagent; the setting comes from Codex's source, because its "
            "documentation does not name it",
        )),
        gates_by_policy_file=True,
        # Codex's documentation of its models describes `gpt-6-luna` as the
        # model for fast, narrowly scoped agents, which explore, and
        # `gpt-6.2-sol` as the model for everyday agents that plan and use
        # tools, which trace (https://learn.chatgpt.com/docs/models.md).
        default_models={"explore": "gpt-6-luna", "trace": "gpt-6.2-sol", "judge": SESSION},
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
        # pi asks for no permission and has no sandbox. The person types a
        # skill as `/skill:<name>` in pi only while `enableSkillCommands` is
        # on, which is its default.
        settings=Settings((AGENT_FOLDER, "settings.json"), (
            "`enableSkillCommands` stays true, its default: a stage is typed in pi as "
            "`/skill:kt-start` only while it is on",
        )),
        gates_by_policy_file=False,
        # pi reaches the models of any provider, so katai knows no default
        # for explore and trace, and the seed asks the user for them.
        default_models={"judge": SESSION},
    ),
}


class InstallError(Exception):
    """Says what stopped an install, with the file or the name that caused it."""


Subagent = namedtuple("Subagent", "name description access body")
# One file the installer wrote: the hash it wrote, and the agents it wrote
# the file for. A file of the folder that Codex and pi share lists both,
# where both installed it.
WrittenFile = namedtuple("WrittenFile", "sha256 agents")
# What the manifest records: `files` maps a path to its WrittenFile, and
# `installs` maps each agent that an install recorded to its default models,
# role -> model.
Manifest = namedtuple("Manifest", "files installs")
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


def toml_string(text):
    """Return text as a TOML multi-line basic string, quotes included."""
    # The backslash is escaped before the quote, or the backslash that
    # escapes a quote would be escaped again.
    escaped = text.replace("\\", "\\\\").replace('"', '\\"')
    # TOML takes no control character raw in a basic string other than the
    # tab and the newline, so each other one is written as its escape, such
    # as `\u0001`.
    escaped = "".join(
        c if c in "\t\n" or (ord(c) >= 0x20 and c != "\x7f") else "\\u%04x" % ord(c) for c in escaped
    )
    # TOML drops a newline right after the opening quotes, so this newline
    # lets the text start on a line of its own and lose nothing.
    return '"""\n' + escaped + '"""'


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
    return "name = %s\ndescription = %s\ndeveloper_instructions = %s\n" % (
        toml_string(s.name), toml_string(s.description), toml_string(s.body),
    )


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


def next_manifest(recorded, decided, agent, defaults):
    """Return the Manifest recorded as it is after the changes in decided were
    applied for agent.

    An install records the agent's default models, and an uninstall, which
    passes None, drops the agent's entry.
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
    return Manifest(after, installs)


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
        # A manifest of an earlier katai has no `installs`, and reads as one
        # that records no install.
        return Manifest(files, dict(data.get("installs", {})))
    except FileNotFoundError:
        return Manifest({}, {})
    except (ValueError, KeyError, TypeError, AttributeError) as e:
        raise InstallError("%s: not a manifest of katai (%s)" % (path, e)) from e


def write_manifest(path, recorded):
    """Write the Manifest recorded, and remove the file where it records no file.

    `role_models.py` of kt-standards reads the form of `installs`.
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
        # test_role_models_reads_the_defaults_that_the_install_records in
        # test_install.py holds the form of `installs` against its reader.
        json.dump({"files": files, "installs": recorded.installs}, f, indent=2, sort_keys=True)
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


def settings_lines(profile, home, env):
    """Return the text printed after an install: each setting of the
    profile, with the absolute paths of its folders filled in, or nothing
    where the profile names no setting."""
    if profile.settings is None:
        return ""
    # The settings file lies in the folder that `root` gives, so it follows
    # the agent's variable as an install does.
    settings_file = root(profile.settings.file, profile, home, env)
    moved_cache = env.get("XDG_CACHE_HOME")
    cache = os.path.abspath(moved_cache) if moved_cache else os.path.join(home, CACHE_FOLDER)
    paths = {
        "state_folder": os.path.join(home, *STATE_FOLDER),
        "watch_cache": os.path.join(cache, WATCH_FOLDER),
    }
    lines = ["katai needs these settings in %s:" % settings_file]
    lines += ["- " + fill(s, paths) for s in profile.settings.lines]
    return "\n".join(lines) + "\n"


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


def install_agents(args, source, default_home, env, out, err):
    """Install or uninstall for each agent of args, print each change on out
    before it is applied, and return the exit status.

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
    # 5. After an install, also a dry run, we print the settings that the
    #    agent's profile names, also when nothing changed, because the person
    #    may not have set them yet. An uninstall prints none.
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

            # 4. apply, then record
            for c in decided:
                print("%s: %s %s" % (agent, c.kind, c.path), file=out)
            # A dry run records nothing, so the second agent of a shared folder
            # lists the writes that the first one would make.
            if not args.dry_run:
                apply_changes(decided, roots)
                write_manifest(manifest, next_manifest(recorded, decided, agent, defaults))

            # 5. print the settings
            if args.command == "install":
                out.write(settings_lines(profile, home, env))
    except (InstallError, OSError) as e:
        print("install: %s" % e, file=err)
        return 2
    return 0


def main():
    """Run the installer from the clone that holds this file, and exit with its status."""
    args = parse_args(sys.argv[1:])
    source = os.path.dirname(os.path.abspath(__file__))
    home = os.path.expanduser("~")
    sys.exit(install_agents(args, source, home, os.environ, sys.stdout, sys.stderr))


if __name__ == "__main__":
    main()
