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

import fnmatch
import os
import re
import sys
from collections import namedtuple

SKILLS_FOLDER = "skills"
# A skill's folder has the name the skill is installed under, so that a
# script finds a script of another skill by the same relative path in the
# clone and in an install.
SKILL_PREFIX = "kt-"
SKILL_FILE = "SKILL.md"
# Codex reads a skill's policy from `agents/` in the skill's folder, so the
# subagents of a skill live in a folder of another name.
SUBAGENTS_FOLDER = "subagents"
# Whatever stands between two pairs of braces counts as a placeholder, so
# that a misspelled name such as `{{skill-dir}}` is refused and not
# installed as it is.
PLACEHOLDER = re.compile(r"\{\{([^{}]*)\}\}")
# Files of the clone that no agent runs: the tests, Python's cache and
# hidden files such as `.DS_Store`.
LEFT_OUT = ("__pycache__",)
LEFT_OUT_PATTERNS = ("test_*.py", ".*")
# The first part of a root that lies in the agent's own folder.
AGENT_FOLDER = "<agent folder>"
READ, RUN = "read", "run"


# A subagent file is markdown with front matter, whose tools line names the
# agent's own tools for the subagent's access. `tools` maps an access to
# those names.
MarkdownForm = namedtuple("MarkdownForm", "tools")
# A subagent file is Codex's TOML, which names no tools, because Codex cannot
# limit a subagent.
TomlForm = namedtuple("TomlForm", "")

# Where one coding agent reads a skill and a subagent, and in which form.
# `config_folder` is the agent's own folder, as path parts below the home
# folder, and `config_variable` is the environment variable that moves it. A
# root is path parts below the home folder, or below the agent's own folder
# where it opens with AGENT_FOLDER. `subagent_form` is a MarkdownForm or a
# TomlForm.
Profile = namedtuple(
    "Profile", "config_folder config_variable skills_root subagents_root subagent_form"
)

PROFILES = {
    # Claude Code reads skills from `skills/` and subagents from `agents/` in
    # its own folder, a subagent as markdown whose `tools` line names its
    # tools. `CLAUDE_CONFIG_DIR` moves that folder.
    "claude": Profile(
        (".claude",), "CLAUDE_CONFIG_DIR", (AGENT_FOLDER, "skills"), (AGENT_FOLDER, "agents"),
        MarkdownForm({READ: "Read, Grep, Glob", RUN: "Read, Grep, Glob, Bash"}),
    ),
    # Codex reads user skills from `~/.agents/skills/`, and subagents as TOML
    # from `agents/` in its own folder, which `CODEX_HOME` moves.
    "codex": Profile(
        (".codex",), "CODEX_HOME", (".agents", "skills"), (AGENT_FOLDER, "agents"), TomlForm(),
    ),
    # pi reads user skills from `~/.agents/skills/` too. It has no subagents
    # of its own, and the extension `@mjakl/pi-subagent` reads them as
    # markdown from `agents/` in pi's folder, which `PI_CODING_AGENT_DIR`
    # moves. The extension's `tools` line is a comma-separated list of pi's
    # built-in tools.
    "pi": Profile(
        (".pi", "agent"), "PI_CODING_AGENT_DIR", (".agents", "skills"), (AGENT_FOLDER, "agents"),
        MarkdownForm({READ: "read,grep,find,ls", RUN: "read,grep,find,ls,bash"}),
    ),
}


class InstallError(Exception):
    """Says what stopped an install, with the file or the name that caused it."""


Subagent = namedtuple("Subagent", "name description access body")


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
        if colon:
            keys[key.strip()] = value.strip()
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
    """Return the absolute folder that the root parts names for profile."""
    if parts[0] != AGENT_FOLDER:
        return os.path.join(home, *parts)
    # env is empty where `--home` was given, so that a trial install stays
    # below its scratch folder.
    moved = env.get(profile.config_variable)
    agent_folder = moved if moved else os.path.join(home, *profile.config_folder)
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


def rendered_skill(files, skill_dir):
    """Return the files of one skill as they are installed, by relative path.

    Only SKILL.md changes: its placeholder `{{skill_dir}}` takes skill_dir,
    the absolute path of the install, so that the skill can name its own
    scripts. Raises InstallError that names SKILL.md and the placeholder for
    any other placeholder.
    """
    try:
        text = fill(files[SKILL_FILE].decode(), {"skill_dir": skill_dir})
    except InstallError as e:
        raise InstallError("%s: %s" % (os.path.join(skill_dir, SKILL_FILE), e)) from e
    return {**files, SKILL_FILE: text.encode()}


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
    # TOML drops a newline that directly follows the opening quotes, so the
    # text starts on a line of its own and keeps its first character.
    return '"""\n' + escaped + '"""'


def parse_subagent(path, text):
    """Return the Subagent that the text of a file of a `subagents/` folder describes.

    Raises InstallError that names path when a key is missing or `access` is
    neither `read` nor `run`.
    """
    keys, body = front_matter(path, text)
    missing = [k for k in ("name", "description", "access") if not keys.get(k)]
    if missing:
        raise InstallError("%s: the front matter lacks %s" % (path, ", ".join(missing)))
    if keys["access"] not in (READ, RUN):
        raise InstallError("%s: access %r is neither read nor run" % (path, keys["access"]))
    return Subagent(keys["name"], keys["description"], keys["access"], body)


def with_parsed_subagents(skills):
    """Return skills with each subagent's text parsed into a Subagent.

    skills maps a skill's name to a pair: its files, and the texts of its
    subagents, each by its relative path. Raises InstallError that names both
    files when two hold a subagent of one name.
    """
    first_file_of = {}
    parsed = {}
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
    return "---\nname: %s\ndescription: %s\ntools: %s\n---\n\n%s" % (
        s.name, s.description, tools[s.access], s.body,
    )


def toml_subagent(s):
    """Return the subagent's file for Codex: name, description and the body as
    developer instructions."""
    return "name = %s\ndescription = %s\ndeveloper_instructions = %s\n" % (
        toml_string(s.name), toml_string(s.description), toml_string(s.body),
    )


def subagent_file(profile, s):
    """Return the file name and the text of subagent s in the form of profile."""
    if isinstance(profile.subagent_form, TomlForm):
        return s.name + ".toml", toml_subagent(s)
    return s.name + ".md", markdown_subagent(s, profile.subagent_form.tools)


def rendering(skills, profile, skills_root, subagents_root):
    """Return every file the profile's agent gets, as absolute path -> bytes.

    skills maps a skill's name to its files and to its Subagent values, as
    `with_parsed_subagents` returns them. The files hold no `subagents/`
    folder, because `read_skills` sets the texts of the subagents apart.
    """
    out = {}
    for name, (files, subagents) in skills.items():
        skill_dir = os.path.join(skills_root, name)
        for path, data in rendered_skill(files, skill_dir).items():
            out[os.path.join(skill_dir, path)] = data
        # A subagent leaves its skill's folder for the agent's own folder for
        # subagents, where the agent finds it by its name.
        for s in subagents:
            file_name, text = subagent_file(profile, s)
            out[os.path.join(subagents_root, file_name)] = text.encode()
    return out
