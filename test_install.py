"""Tests of install.py, run by `python3 -m unittest` at the root of the clone."""

import contextlib
import io
import itertools
import json
import os
import random
import shutil
import sys
import tempfile
import tomllib
import unittest

import install

# `role_models` and `handover_tools` of kt-standards read what an install
# records.
# This test stays in the clone, so the script is reached by its path there.
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)),
                                "skills", "kt-standards", "scripts"))
import handover_tools  # noqa: E402
import role_models  # noqa: E402


class FillTest(unittest.TestCase):
    def test_replaces_a_known_placeholder(self):
        text = "run {{skill_dir}}/a.py, then {x} and {{skill_dir}}/b.py"
        self.assertEqual(
            install.fill(text, {"skill_dir": "/s"}), "run /s/a.py, then {x} and /s/b.py"
        )

    def test_refuses_each_name_it_does_not_know(self):
        cases = {
            "an unknown name": "{{home}}",
            "a hyphen in the name": "{{skill-dir}}",
            "a capital in the name": "{{Skill_dir}}",
            "an empty name": "{{}}",
        }
        for name, text in cases.items():
            with self.subTest(name):
                with self.assertRaises(install.InstallError):
                    install.fill(text, {"skill_dir": "/s"})


class NamesOfTheCloneTest(unittest.TestCase):
    def test_each_name_is_left_out_or_installed(self):
        cases = {
            "a test file": ("test_analyze.py", True),
            "the cache folder": ("__pycache__", True),
            "a hidden file": (".DS_Store", True),
            "a hidden folder": (".git", True),
            "a script that is installed": ("analyze.py", False),
        }
        for name, (file_name, left_out) in cases.items():
            with self.subTest(name):
                self.assertEqual(install.is_left_out(file_name), left_out)

    def test_each_folder_is_a_skill_or_not(self):
        cases = {
            "a kt- folder with SKILL.md": ("kt-a", ["SKILL.md", "scripts"], True),
            "a kt- folder without SKILL.md": ("kt-a", ["scripts"], False),
            "a folder without the prefix": ("a", ["SKILL.md"], False),
        }
        for name, (folder, paths, skill) in cases.items():
            with self.subTest(name):
                self.assertEqual(install.is_skill(folder, paths), skill)

    def test_each_path_is_a_subagent_or_not(self):
        cases = {
            "a markdown file in subagents/": ("subagents/kt-x.md", True),
            "a markdown file in a folder below subagents/": ("subagents/old/kt-x.md", False),
            "a file of another ending": ("subagents/kt-x.txt", False),
        }
        for name, (path, subagent) in cases.items():
            with self.subTest(name):
                self.assertEqual(install.is_subagent(path), subagent)


SUBAGENT_SOURCE = "---\nname: kt-x\ndescription: Reads code: it changes nothing\naccess: read\n---\n\nRead the code.\n"


class DecodedTest(unittest.TestCase):
    def test_bytes_that_are_not_utf8_are_refused_with_their_path(self):
        with self.assertRaises(install.InstallError) as raised:
            install.decoded("skills/kt-a/SKILL.md", b"\xff\xfe")
        self.assertIn("skills/kt-a/SKILL.md", str(raised.exception))


class SubagentSourceTest(unittest.TestCase):
    def test_each_source_is_parsed_or_refused_with_its_path(self):
        # Each row holds a source and the description it parses to, or None
        # where the source is refused.
        cases = {
            "a value that holds a colon": (SUBAGENT_SOURCE, "Reads code: it changes nothing"),
            "no opening ---": (SUBAGENT_SOURCE[len("---\n") :], None),
            "no closing line": ("---\nname: kt-x\ndescription: d\naccess: read\n", None),
            "a missing key": (SUBAGENT_SOURCE.replace("access: read\n", ""), None),
            "an access that is neither read nor run": (
                SUBAGENT_SOURCE.replace("access: read", "access: write"), None,
            ),
            "a name that leaves the agent's folder": (
                SUBAGENT_SOURCE.replace("name: kt-x", "name: ../kt-x"), None,
            ),
        }
        for name, (text, description) in cases.items():
            with self.subTest(name):
                if description is None:
                    with self.assertRaises(install.InstallError) as raised:
                        install.parse_subagent("subagents/kt-x.md", text)
                    self.assertIn("subagents/kt-x.md", str(raised.exception))
                else:
                    s = install.parse_subagent("subagents/kt-x.md", text)
                    self.assertEqual(s.description, description)

    def test_two_subagents_of_one_name_are_refused(self):
        # Each skill holds its files and the texts of its subagents by path,
        # as read_skills gives them.
        skills = {
            "kt-a": ({}, {"subagents/kt-x.md": SUBAGENT_SOURCE}),
            # The file names differ, and both front matters name kt-x.
            "kt-b": ({}, {"subagents/kt-y.md": SUBAGENT_SOURCE}),
        }
        with self.assertRaises(install.InstallError) as raised:
            install.with_parsed_subagents(skills)
        self.assertIn("kt-a", str(raised.exception))
        self.assertIn("kt-b", str(raised.exception))


SUBAGENT = install.Subagent("kt-x", "Reads code: it changes nothing", install.READ, "Read the code.\n")


class SubagentFileTest(unittest.TestCase):
    # Each profile also renders `kt-locator` and `kt-tracer`, whose roles have
    # default models, and the keys of each file are compared whole, so a
    # model line in any file fails the test.
    NAMES = ("kt-x", "kt-locator", "kt-tracer")

    def test_a_markdown_profile_names_its_tools_per_access(self):
        cases = {
            "claude": ("Read, Grep, Glob", "Read, Grep, Glob, Bash"),
            "pi": ("read,grep,find,ls", "read,grep,find,ls,bash"),
        }
        for agent, tools in cases.items():
            # `access: all` gets no tools line.
            for (access, expected), name in itertools.product(
                    zip((install.READ, install.RUN, install.ALL), tools + (None,)), self.NAMES):
                with self.subTest(agent=agent, access=access, name=name):
                    s = SUBAGENT._replace(access=access, name=name)
                    file_name, text = install.subagent_file(install.PROFILES[agent], s)
                    keys, body = install.front_matter(file_name, text)
                    self.assertEqual(file_name, name + ".md")
                    want = {"name": name, "description": s.description}
                    if expected:
                        want["tools"] = expected
                    # Each value is a JSON string, which a YAML parser reads
                    # as the same text, colon included.
                    self.assertEqual({k: json.loads(v) for k, v in keys.items()}, want)
                    self.assertEqual(body, s.body)

    def test_codex_parses_as_toml_with_the_body_as_instructions(self):
        for name in self.NAMES:
            with self.subTest(name):
                s = SUBAGENT._replace(name=name)
                file_name, text = install.subagent_file(install.PROFILES["codex"], s)
                self.assertEqual(file_name, name + ".toml")
                self.assertEqual(
                    tomllib.loads(text),
                    {"name": name, "description": s.description,
                     "developer_instructions": "Read the code.\n"},
                )


SKILL_MD = b"---\nname: kt-a\ndescription: d\n---\n\nRun {{skill_dir}}/scripts/a.py\n"
# The script holds braces, which the rendering leaves as they are, because
# only SKILL.md is filled.
ONE_SKILL = {"kt-a": ({"SKILL.md": SKILL_MD, "scripts/a.py": b"print('{{x}}')\n"}, [SUBAGENT])}


def rendering_for(agent, home, env):
    """Return the rendering of ONE_SKILL for an agent, with the agent's
    folders below home, moved by the variables of env."""
    p = install.PROFILES[agent]
    return install.rendering(
        ONE_SKILL, p, install.root(p.skills_root, p, home, env),
        install.root(p.subagents_root, p, home, env),
    )


class SettingsPathsTest(unittest.TestCase):
    def test_the_variables_move_the_settings_file_and_the_cache_folder(self):
        codex = install.PROFILES["codex"]
        env = {"CODEX_HOME": "/moved/codex", "XDG_CACHE_HOME": "/moved/cache"}
        self.assertEqual(install.root(codex.settings_file, codex, "/h", env),
                         "/moved/codex/config.toml")
        self.assertEqual(install.settings_paths("/h", env)["watch_cache"], "/moved/cache/gh-pr-watch")
        self.assertEqual(install.settings_paths("/h", {})["watch_cache"], "/h/.cache/gh-pr-watch")


LIST_KEY = install.SettingKey(("t", "l"), install.RequiredEntries(("a", "b")))
FLAG_KEY = install.SettingKey(("t", "f"), install.Scalar(True, default=None))
ON_BY_DEFAULT_KEY = install.SettingKey(("f",), install.Scalar(True, default=True))


class MissingSettingsTest(unittest.TestCase):
    def test_each_document_gives_its_missing_keys(self):
        # Each row holds a document, a SettingKey, and the key that
        # `missing_key` returns, or None where the document meets it.
        cases = {
            "an absent list": ({}, LIST_KEY, LIST_KEY),
            "a list that holds one of two entries": (
                {"t": {"l": ["p", "a"]}}, LIST_KEY,
                LIST_KEY._replace(value=install.RequiredEntries(("b",)))),
            "a list that holds both": ({"t": {"l": ["b", "a"]}}, LIST_KEY, None),
            "an absent Scalar without a default": ({"t": {}}, FLAG_KEY, FLAG_KEY),
            # pi's `enableSkillCommands` is on while the key is absent.
            "an absent Scalar whose default is its value": ({}, ON_BY_DEFAULT_KEY, None),
            "a Scalar that reads another value": ({"f": False}, ON_BY_DEFAULT_KEY, ON_BY_DEFAULT_KEY),
            "a Scalar that reads its value": ({"t": {"f": True}}, FLAG_KEY, None),
            # `1` is no boolean, so it does not meet katai's `true`.
            "a Scalar that reads 1 where it wants true": ({"t": {"f": 1}}, FLAG_KEY, FLAG_KEY),
        }
        for name, (doc, key, missing) in cases.items():
            with self.subTest(name):
                self.assertEqual(install.missing_key(doc, key), missing)

    def test_a_setting_is_listed_with_its_unmet_keys_only(self):
        s = install.Setting("r", (FLAG_KEY, LIST_KEY))
        self.assertEqual(install.missing_settings({"t": {"f": True}}, [s]),
                         [s._replace(keys=(LIST_KEY,))])
        self.assertEqual(install.missing_settings({"t": {"f": True, "l": ["a", "b"]}}, [s]), [])

    def test_each_key_that_the_document_cannot_hold_is_refused(self):
        # Each row holds a document that `checked_document` refuses, and the
        # error names the file.
        cases = {
            "a part of the path that holds a value, such as `multi_agent_v2 = true`": (
                {"t": True}, FLAG_KEY),
            "a RequiredEntries key that holds a string": ({"t": {"l": "a"}}, LIST_KEY),
        }
        for name, (doc, key) in cases.items():
            with self.subTest(name):
                with self.assertRaises(install.InstallError) as raised:
                    install.checked_document(doc, [key], "/h/config.toml")
                self.assertIn("/h/config.toml", str(raised.exception))


class RenderingTest(unittest.TestCase):
    def test_paths_per_profile(self):
        cases = {
            "claude": ["/h/.claude/agents/kt-x.md", "/h/.claude/skills/kt-a/SKILL.md",
                       "/h/.claude/skills/kt-a/scripts/a.py"],
            "codex": ["/h/.agents/skills/kt-a/SKILL.md", "/h/.agents/skills/kt-a/scripts/a.py",
                      "/h/.codex/agents/kt-x.toml"],
            "pi": ["/h/.agents/skills/kt-a/SKILL.md", "/h/.agents/skills/kt-a/scripts/a.py",
                   "/h/.pi/agent/agents/kt-x.md"],
        }
        for agent, paths in cases.items():
            with self.subTest(agent):
                out = rendering_for(agent, "/h", {})
                self.assertEqual(sorted(out), paths)
                skill_md = [p for p in paths if p.endswith("SKILL.md")][0]
                script = os.path.join(os.path.dirname(skill_md), "scripts", "a.py")
                self.assertIn(b"Run " + script.encode() + b"\n", out[skill_md])

    def test_codex_and_pi_render_a_skill_to_the_same_bytes(self):
        codex, pi = rendering_for("codex", "/h", {}), rendering_for("pi", "/h", {})
        shared = [p for p in codex if p.startswith("/h/.agents/")]
        self.assertTrue(shared)
        self.assertEqual({p: codex[p] for p in shared}, {p: pi[p] for p in shared})

    def test_a_moved_agent_folder_moves_the_roots_below_it(self):
        out = rendering_for("pi", "/h", {"PI_CODING_AGENT_DIR": "/elsewhere"})
        self.assertIn("/elsewhere/agents/kt-x.md", out)
        self.assertIn("/h/.agents/skills/kt-a/SKILL.md", out)

    def test_a_file_other_than_skill_md_keeps_its_braces(self):
        out = rendering_for("claude", "/h", {})
        self.assertEqual(out["/h/.claude/skills/kt-a/scripts/a.py"], b"print('{{x}}')\n")

    def test_codex_gets_a_policy_file_for_a_gated_skill(self):
        gated = SKILL_MD.replace(b"description: d\n", b"description: d\ndisable-model-invocation: true\n")
        files = {"SKILL.md": gated}
        cases = {"codex": True, "claude": False, "pi": False}
        for agent, expected in cases.items():
            with self.subTest(agent):
                out = install.rendered_skill(files, "/s/kt-a",
                                             install.PROFILES[agent].gates_by_policy_file)
                self.assertEqual(install.POLICY_FILE in out, expected)
        out = install.rendered_skill(files, "/s/kt-a", True)
        self.assertEqual(out[install.POLICY_FILE], install.POLICY_TEXT.encode())

    def test_an_ungated_skill_gets_none(self):
        out = install.rendered_skill({"SKILL.md": SKILL_MD}, "/s/kt-a", True)
        self.assertNotIn(install.POLICY_FILE, out)


CLONE = os.path.dirname(os.path.abspath(__file__))


class CloneSkillsTest(unittest.TestCase):
    def setUp(self):
        self.skills = install.read_skills(CLONE)

    def test_the_skills_of_the_clone_render_for_every_profile(self):
        # `kt-codebase-analysis` stands for the skills of the clone, so that
        # a read that finds none fails here.
        self.assertIn("kt-codebase-analysis", self.skills)
        parsed = install.with_parsed_subagents(self.skills)
        for agent, p in install.PROFILES.items():
            with self.subTest(agent):
                out = install.rendering(parsed, p, "/h/skills", "/h/agents")
                self.assertNotIn(b"{{", b"".join(v for k, v in out.items() if k.endswith("SKILL.md")))

    def test_each_skill_is_named_as_its_folder(self):
        for name, (files, _) in self.skills.items():
            with self.subTest(name):
                keys, _ = install.front_matter(name, files["SKILL.md"].decode())
                self.assertEqual(keys["name"], name)


NEW, OLD, EDITED = b"new\n", b"old\n", b"edited\n"
H_NEW, H_OLD, H_EDITED = (install.sha256_of(b) for b in (NEW, OLD, EDITED))


def written(sha256, *agents):
    return install.WrittenFile(sha256, tuple(agents))


class DecideChangesTest(unittest.TestCase):
    def test_each_state_of_a_path_gets_its_change(self):
        # Each row holds the rendered bytes, or None for a path that the
        # rendering dropped, then the record, the hash on disk, force, and
        # the expected kind, or None for no change. A hash on disk of None
        # means that no file is there. The agent is always codex.
        cases = {
            "a new path": (NEW, None, None, False, install.WRITE),
            "the same bytes on disk": (NEW, None, H_NEW, False, install.ADOPT),
            "the same bytes on disk where the other agent recorded the path": (
                NEW, written(H_NEW, "pi"), H_NEW, False, install.ADOPT),
            "the same bytes already recorded for this agent": (
                NEW, written(H_NEW, "codex"), H_NEW, False, None),
            "katai's own older file": (NEW, written(H_OLD, "codex"), H_OLD, False, install.WRITE),
            # A crash after the write and before the record leaves the new
            # bytes on disk under the old hash.
            "the rendered bytes on disk under an older record": (
                NEW, written(H_OLD, "codex"), H_NEW, False, install.ADOPT),
            "a folder or a link where the file goes": (
                NEW, written(H_OLD, "codex"), install.NOT_A_FILE, False, install.CONFLICT),
            "a folder or a link where the file goes, with force": (
                NEW, written(H_OLD, "codex"), install.NOT_A_FILE, True, install.CONFLICT),
            "an edited file": (NEW, written(H_OLD, "codex"), H_EDITED, False, install.CONFLICT),
            "an edited file with force": (NEW, written(H_OLD, "codex"), H_EDITED, True, install.WRITE),
            "a foreign file": (NEW, None, H_EDITED, False, install.CONFLICT),
            "a foreign file with force": (NEW, None, H_EDITED, True, install.WRITE),
            "a recorded path whose file is gone": (NEW, written(H_OLD, "codex"), None, False, install.WRITE),
            "a dropped path this agent alone owns": (None, written(H_OLD, "codex"), H_OLD, False, install.REMOVE),
            "a dropped path another agent still owns": (
                None, written(H_OLD, "codex", "pi"), H_OLD, False, install.RELEASE),
            "a dropped path that only another agent owns": (None, written(H_OLD, "pi"), H_OLD, False, None),
            "a dropped path whose file is missing": (None, written(H_OLD, "codex"), None, False, install.REMOVE),
            "an edited dropped path": (None, written(H_OLD, "codex"), H_EDITED, False, install.CONFLICT),
            "an edited dropped path with force": (None, written(H_OLD, "codex"), H_EDITED, True, install.REMOVE),
            "a folder or a link at a dropped path, with force": (
                None, written(H_OLD, "codex"), install.NOT_A_FILE, True, install.CONFLICT),
            # Another agent still uses the file, so this agent only leaves its
            # record, and the edit is no conflict.
            "an edited dropped path that another agent still owns": (
                None, written(H_OLD, "codex", "pi"), H_EDITED, False, install.RELEASE),
        }
        for name, (data, record, on_disk, force, kind) in cases.items():
            with self.subTest(name):
                rendered = {"/p": data} if data is not None else {}
                recorded = {"/p": record} if record is not None else {}
                hashes = {"/p": on_disk} if on_disk is not None else {}
                decided = install.decide_changes(rendered, recorded, hashes, "codex", force)
                self.assertEqual([c.kind for c in decided], [kind] if kind else [])

    def test_each_kind_of_change_is_recorded(self):
        # Each row holds the record of /p before, the change, the defaults
        # that codex passes, which are None for an uninstall, and the record
        # of /p after. pi's entry in `installs` stays through every change.
        # The defaults of codex are made-up models that differ from
        # its recorded entry, so that a replacement shows. `next_manifest`
        # records the defaults by the command, whatever the change, so each
        # row pairs its change with one command.
        mine = {"explore": "m", "judge": install.SESSION}
        cases = {
            # pi's file record shows that a write keeps the other agent of a
            # shared file.
            "a write": (written(H_OLD, "pi"), install.Change(install.WRITE, "/p", NEW), mine,
                        written(H_NEW, "codex", "pi")),
            "an adoption of a file katai did not write": (
                None, install.Change(install.ADOPT, "/p", NEW), mine, written(H_NEW, "codex")),
            "a removal": (written(H_OLD, "codex"), install.Change(install.REMOVE, "/p", None),
                          None, None),
            "a release that leaves another agent": (
                written(H_OLD, "codex", "pi"), install.Change(install.RELEASE, "/p", None), None,
                written(H_OLD, "pi")),
        }
        pi = {"judge": install.SESSION}
        pi_record = install.AgentRecord(None, [])
        for name, (before, change, defaults, after) in cases.items():
            with self.subTest(name):
                recorded = install.Manifest(
                    {"/p": before} if before else {}, {"pi": pi, "codex": {"trace": "old"}},
                    {"pi": pi_record, "codex": install.AgentRecord("old-tool", ["old"])})
                # An install passes the agent's record with its defaults, and
                # an uninstall passes None for both.
                record = install.AgentRecord("t", ["r"]) if defaults is not None else None
                result = install.next_manifest(recorded, [change], "codex", defaults, record)
                self.assertEqual(result.files, {"/p": after} if after else {})
                # An install replaces codex's entries with its defaults and its
                # record, and an uninstall drops them.
                codex = {"codex": defaults} if defaults is not None else {}
                self.assertEqual(result.installs, {"pi": pi, **codex})
                codex_record = {"codex": record} if record is not None else {}
                self.assertEqual(result.agents, {"pi": pi_record, **codex_record})


def fake_plugins(listings, answer):
    """Return Plugins whose `run` answers each `plugin list` with the next of
    listings and every other command with status 0, and whose `ask` returns
    answer, with the list of the commands that ran and the questions asked."""
    ran, asked = [], []
    queue = list(listings)

    def run(argv):
        ran.append(argv)
        if argv[1:3] == ["plugin", "list"]:
            listing = queue.pop(0)
            return (1, "", "no claude\n") if listing is None else (0, listing, "")
        return 0, "", ""

    def ask(question):
        asked.append(question)
        return answer

    return install.Plugins(run, ask), ran, asked


def asker(answer):
    """Return an `ask` that gives answer to every question, as the person at
    the terminal would, with the list of the questions it was asked."""
    asked = []

    def ask(question):
        asked.append(question)
        return answer

    return ask, asked


HANDOVER = install.PROFILES["claude"].handover
ENABLED = json.dumps([{"id": HANDOVER.plugin, "enabled": True}])
DISABLED = json.dumps([{"id": HANDOVER.plugin, "enabled": False}])
MISSING = json.dumps([{"id": "other@other", "enabled": True}])


class HandoverPluginTest(unittest.TestCase):
    def test_each_listing_gives_its_state(self):
        cases = {"enabled": (ENABLED, "enabled"), "disabled": (DISABLED, "disabled"),
                 "missing": (MISSING, "missing"), "an empty list": ("[]", "missing")}
        for name, (listing, state) in cases.items():
            with self.subTest(name):
                self.assertEqual(install.plugin_state(listing, HANDOVER.plugin), state)

    def test_a_listing_that_is_no_list_of_plugins_is_refused(self):
        for listing in ("no json", "{}", "[1]"):
            with self.subTest(listing):
                with self.assertRaises(install.InstallError):
                    install.plugin_state(listing, HANDOVER.plugin)

    def test_each_case_of_the_check_gives_its_tool_and_its_commands(self):
        add = ["claude", "plugin", "marketplace", "add", HANDOVER.marketplace]
        add_plugin = ["claude", "plugin", "install", HANDOVER.plugin]
        enable = ["claude", "plugin", "enable", HANDOVER.plugin]
        # Each row holds the listings, the answer, whether it is a dry run,
        # the tool returned, the commands run other than the lists, and
        # whether a question was asked.
        cases = {
            "enabled": ([ENABLED], True, False, HANDOVER.tool, [], False),
            "missing, and yes": ([MISSING, ENABLED], True, False, HANDOVER.tool,
                                 [add, add_plugin], True),
            "disabled, and yes": ([DISABLED, ENABLED], True, False, HANDOVER.tool, [enable], True),
            "missing, and no": ([MISSING], False, False, None, [], True),
            "missing, and no terminal": ([MISSING], None, False, None, [], True),
            "missing, in a dry run": ([MISSING], True, True, None, [], False),
            "missing, and still missing after yes": ([MISSING, MISSING], True, False, None,
                                                     [add, add_plugin], True),
            "a list that fails": ([None], True, False, None, [], False),
        }
        for name, (listings, answer, dry_run, tool, commands, asks) in cases.items():
            with self.subTest(name):
                plugins, ran, asked = fake_plugins(listings, answer)
                out = io.StringIO()
                self.assertEqual(install.checked_handover("claude", HANDOVER, plugins, dry_run, out),
                                 tool)
                self.assertEqual([c for c in ran if c[1:3] != ["plugin", "list"]], commands)
                self.assertEqual(bool(asked), asks)
                # Where the plugin stays off after a question or in a dry
                # run, the commands that would turn it on are printed.
                if tool is None and listings[0] is not None and (answer is not True or dry_run):
                    self.assertIn(" ".join(install.plugin_commands(
                        HANDOVER, install.plugin_state(listings[0], HANDOVER.plugin))[-1]),
                        out.getvalue())


class AllowRulesTest(unittest.TestCase):
    def test_the_rules_of_each_skill_are_resolved_and_kept_once(self):
        root = "/h/skills"
        start = b'---\nname: kt-s\nallowed-tools: Bash(python3 "/h/skills/kt-s/scripts/step.py" *)' \
                b', Bash(python3 "/h/skills/kt-s/../kt-p/scripts/step.py" *)\n---\n'
        nxt = b'---\nname: kt-n\nallowed-tools: Bash(python3 "/h/skills/kt-n/../kt-s/scripts/step.py" *)\n---\n'
        rendered = {root + "/kt-s/SKILL.md": start, root + "/kt-n/SKILL.md": nxt,
                    root + "/kt-s/steps/SKILL.md": b"not front matter",
                    "/h/agents/kt-y.md": b"---\nallowed-tools: Bash(x)\n---\n"}
        self.assertEqual(install.allow_rules(rendered, root), [
            'Bash(python3 "/h/skills/kt-p/scripts/step.py" *)',
            'Bash(python3 "/h/skills/kt-s/scripts/step.py" *)',
        ])

    def test_each_change_of_the_rules_keeps_the_persons_own(self):
        # Each row holds the rules present, wanted and recorded as katai's,
        # and the rules added, removed and owned after the change.
        cases = {
            "a first install": (["p"], ["a", "b"], [], (["a", "b"], [], ["a", "b"])),
            "a rule the person had": (["a"], ["a", "b"], [], (["b"], [], ["b"])),
            "an install again": (["a", "b"], ["a", "b"], ["a", "b"], ([], [], ["a", "b"])),
            "a rule katai no longer wants": (["a", "b"], ["a"], ["a", "b"], ([], ["b"], ["a"])),
            "an uninstall": (["a", "b", "p"], [], ["a", "b"], ([], ["a", "b"], [])),
            "a recorded rule the person removed": (["a"], [], ["a", "b"], ([], ["a"], [])),
        }
        for name, (present, wanted, recorded, expected) in cases.items():
            with self.subTest(name):
                self.assertEqual(install.entries_change(present, wanted, recorded), expected)


VALUE_PATH, LIST_PATH = ("t", "v"), ("t", "l")
VALUE_KEY = install.SettingKey(VALUE_PATH, install.Scalar(True, default=None))
ENTRIES_KEY = install.SettingKey(LIST_PATH, install.RequiredEntries(("a", "b")))
RULES_KEY = install.SettingKey(install.ALLOW_PATH, install.RequiredEntries(("r",)))


class InstallSettingsTest(unittest.TestCase):
    def test_each_state_of_a_key_gives_its_edit_and_record(self):
        # Each row holds a document, the keys that the run writes, the
        # records of the last install, and the expected edits and records. A
        # no passes only the rules' key. A row without keys stands for a no
        # in an agent without rules, and a row with RULES_KEY alone for a no
        # in claude.
        added_key = install.AddedKey(VALUE_PATH, True)
        cases = {
            "an absent value": ({}, (VALUE_KEY,), [],
                                [install.ValueEdit(VALUE_PATH, True)], [added_key]),
            "a value the person set": (
                {"t": {"v": False}}, (VALUE_KEY,), [],
                [install.ValueEdit(VALUE_PATH, True)], [install.ChangedValue(VALUE_PATH, True, False)]),
            "a list that lacks an entry, with a record of the other": (
                {"t": {"l": ["p", "a"]}}, (ENTRIES_KEY,), [install.AddedEntries(LIST_PATH, ["a"])],
                [install.ListEdit(LIST_PATH, ["b"], [])], [install.AddedEntries(LIST_PATH, ["a", "b"])]),
            "a met value that katai recorded": (
                {"t": {"v": True}}, (VALUE_KEY,), [added_key], [], [added_key]),
            "a met value the person set before katai": ({"t": {"v": True}}, (VALUE_KEY,), [], [], []),
            "a value the person changed after katai wrote it, and no": (
                {"t": {"v": False}}, (), [added_key], [], []),
            "a list entry of katai's the person removed, and no": (
                {"t": {"l": ["b"]}}, (), [install.AddedEntries(LIST_PATH, ["a", "b"])],
                [], [install.AddedEntries(LIST_PATH, ["b"])]),
            # As for a rule that a skill no longer names, katai takes back an
            # entry that it recorded and that no setting wants any more.
            "an entry katai recorded and no longer wants, and yes": (
                {"t": {"l": ["a", "b", "x"]}}, (ENTRIES_KEY,),
                [install.AddedEntries(LIST_PATH, ["a", "b", "x"])],
                [install.ListEdit(LIST_PATH, [], ["x"])], [install.AddedEntries(LIST_PATH, ["a", "b"])]),
            "the rules' key with no settings key, after a no": (
                {"t": {"v": True}}, (RULES_KEY,), [added_key],
                [install.ListEdit(install.ALLOW_PATH, ["r"], [])],
                [added_key, install.AddedEntries(install.ALLOW_PATH, ["r"])]),
        }
        for name, (doc, keys, recorded, edits, records) in cases.items():
            with self.subTest(name):
                self.assertEqual(install.install_edits(doc, keys, recorded), (edits, records))


class TakeBackTest(unittest.TestCase):
    def test_each_record_gives_its_edit(self):
        # Each row holds a document, a record of the last install, and the
        # edits that take it back.
        entries = install.AddedEntries(LIST_PATH, ["a", "b"])
        cases = {
            "added entries the list still holds": (
                {"t": {"l": ["p", "a", "b"]}}, entries, [install.ListEdit(LIST_PATH, [], ["a", "b"])]),
            "added entries of which the person removed one": (
                {"t": {"l": ["p", "b"]}}, entries, [install.ListEdit(LIST_PATH, [], ["b"])]),
            "an added key that reads katai's value": (
                {"t": {"v": True}}, install.AddedKey(VALUE_PATH, True), [install.KeyRemoval(VALUE_PATH)]),
            "a changed value that reads katai's value": (
                {"t": {"v": True}}, install.ChangedValue(VALUE_PATH, True, "x"),
                [install.ValueEdit(VALUE_PATH, "x")]),
            "a changed value the person changed again": (
                {"t": {"v": "y"}}, install.ChangedValue(VALUE_PATH, True, "x"), []),
        }
        for name, (doc, record, edits) in cases.items():
            with self.subTest(name):
                self.assertEqual(install.take_back_edits(doc, [record]), edits)


def drawn_document(rng, keys):
    """Return a JSON document drawn by rng, in which each key of keys is
    absent, holds katai's value or holds another value, and each list holds
    a drawn part of katai's entries and an entry of the person's."""
    doc = {"model": "m"}
    for k in keys:
        state = rng.choice(("absent", "katai's", "other"))
        if state == "absent":
            continue
        table = doc
        for part in k.path[:-1]:
            table = table.setdefault(part, {})
        if isinstance(k.value, install.RequiredEntries):
            table[k.path[-1]] = ["mine"] + [e for e in k.value.entries if rng.random() < 0.5]
        else:
            table[k.path[-1]] = k.value.value if state == "katai's" else "other"
    return doc


class SettingsRoundTripTest(unittest.TestCase):
    def test_every_drawn_document_comes_back_after_install_and_take_back(self):
        # The drawn documents hold no empty list or table, which the take
        # back would not restore.
        seed = random.randrange(1 << 32)
        rng = random.Random(seed)
        keys = install.keys_of(install.filled_settings(
            sum((p.settings for p in install.PROFILES.values()), ()),
            install.settings_paths("/h", {}))) + (RULES_KEY,)
        # The subtest names the seed also where a function raises.
        with self.subTest(seed=seed):
            for _ in range(300):
                doc = drawn_document(rng, keys)
                before = json.loads(json.dumps(doc))
                edits, records = install.install_edits(doc, keys, [])
                install.apply_edits(doc, edits)
                install.apply_edits(doc, install.take_back_edits(doc, records))
                self.assertEqual(doc, before)


class ApplyEditsTest(unittest.TestCase):
    def test_each_edit_of_a_json_document_keeps_every_other_key(self):
        # Each row holds a document, the edits, and the document after them.
        cases = {
            "a list edit": (
                {"model": "m", "permissions": {"deny": ["d"], "allow": ["p", "a"]}},
                [install.ListEdit(install.ALLOW_PATH, ["b"], ["a"])],
                {"model": "m", "permissions": {"deny": ["d"], "allow": ["p", "b"]}}),
            "a list edit that empties the list": (
                {"permissions": {"allow": ["a"]}}, [install.ListEdit(install.ALLOW_PATH, [], ["a"])], {}),
            "a value below tables that do not exist": (
                {"model": "m"}, [install.ValueEdit(("a", "b", "c"), True)],
                {"model": "m", "a": {"b": {"c": True}}}),
            "a removal that empties its tables": (
                {"model": "m", "a": {"b": {"c": True}}}, [install.KeyRemoval(("a", "b", "c"))],
                {"model": "m"}),
        }
        for name, (doc, edits, after) in cases.items():
            with self.subTest(name):
                install.apply_edits(doc, edits)
                self.assertEqual(doc, after)

    def test_a_toml_array_that_holds_a_comment_stays(self):
        text = "[s]\nr = [\n  # mine\n]\n"
        doc = install.tomlkit.parse(text)
        install.apply_edits(doc, [install.ListEdit(("s", "r"), ["a"], [])])
        install.apply_edits(doc, [install.ListEdit(("s", "r"), [], ["a"])])
        self.assertEqual(install.tomlkit.dumps(doc), text)

    def test_a_toml_table_that_holds_a_comment_stays(self):
        doc = install.tomlkit.parse("[features]\n# mine\n\n[features.multi_agent_v2]\nenabled = true\n")
        install.apply_edits(doc, [install.KeyRemoval(("features", "multi_agent_v2", "enabled"))])
        self.assertEqual(install.tomlkit.dumps(doc), "[features]\n# mine\n\n")


class ManifestRecordsTest(unittest.TestCase):
    def test_each_kind_of_record_comes_back_from_its_json_form(self):
        cases = {
            "added entries": install.AddedEntries(("a", "b"), ["x", "y"]),
            "an added key": install.AddedKey(("a",), True),
            "a changed value": install.ChangedValue(("a",), True, False),
            # The kinds differ only by their keys, and a ChangedValue whose
            # before is null must not come back as an AddedKey.
            "a changed value whose before is null": install.ChangedValue(("a",), True, None),
        }
        for name, r in cases.items():
            with self.subTest(name):
                form = json.loads(json.dumps(install.written_key_json(r)))
                self.assertEqual(install.parsed_written_key(form), r)


# EXPLORER has another name than SUBAGENT_SOURCE, so that the two install
# side by side.
EXPLORER = "---\nname: kt-y\ndescription: Explores.\naccess: run\n---\n\nExplore.\n"


class InstallRoundTripTest(unittest.TestCase):
    # The source is a tree the test writes into a temporary folder: one skill
    # with SKILL.md, a script, a cache folder and one subagent. Each test calls
    # `install_agents` with a temporary home.
    def setUp(self):
        self.source = self.folder("install-source-")
        self.home = self.folder("install-home-")
        skill = os.path.join(self.source, "skills", "kt-a")
        self.write(os.path.join(skill, "SKILL.md"), SKILL_MD)
        self.write(os.path.join(skill, "scripts", "a.py"), b"print(1)\n")
        self.write(os.path.join(skill, "scripts", "__pycache__", "a.pyc"), b"\0")
        self.write(os.path.join(skill, "subagents", "kt-y.md"), EXPLORER.encode())

    def folder(self, prefix):
        f = tempfile.mkdtemp(prefix=prefix)
        self.addCleanup(shutil.rmtree, f)
        return f

    def write(self, path, data):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as f:
            f.write(data)

    def run_installer(self, *argv, env=None, ask=None):
        """Run install_agents with --home and return the status, stdout and
        stderr. ask answers the question whether to apply or take back the
        settings, and None asks nobody."""
        out, err = io.StringIO(), io.StringIO()
        args = install.parse_args(list(argv) + ["--home", self.home])
        # A run that ignored `--home` would write below `/nonexistent` and
        # fail.
        status = install.install_agents(args, self.source, "/nonexistent", env or {}, out, err,
                                        install.Plugins(None, ask))
        return status, out.getvalue(), err.getvalue()

    def read(self, *parts):
        with open(os.path.join(self.home, *parts)) as f:
            return f.read()

    def recorded_keys(self, agent):
        manifest = install.read_manifest(os.path.join(self.home, *install.MANIFEST_PATH))
        return manifest.agents[agent].written_keys

    def files_in(self, folder):
        return sorted(os.path.relpath(os.path.join(d, f), folder)
                      for d, _, fs in os.walk(folder) for f in fs)

    def test_install_then_uninstall_leaves_no_file(self):
        self.assertEqual(self.run_installer("install", "claude", "codex", "pi")[0], 0)
        self.assertIn(".claude/agents/kt-y.md", self.files_in(self.home))
        self.assertEqual(self.run_installer("uninstall", "claude", "codex", "pi")[0], 0)
        self.assertEqual(self.files_in(self.home), [])
        # The skill's folders go with their last file, and the agent's own
        # folders stay.
        self.assertFalse(os.path.exists(os.path.join(self.home, ".claude", "skills", "kt-a")))
        self.assertTrue(os.path.isdir(os.path.join(self.home, ".claude", "skills")))

    def test_a_shared_skill_stays_while_one_of_its_agents_is_installed(self):
        # Codex and pi share `.agents/skills`, and each has its own folder for
        # subagents.
        self.run_installer("install", "codex", "pi")
        self.assertEqual(self.run_installer("uninstall", "codex")[0], 0)
        files = self.files_in(self.home)
        self.assertIn(".agents/skills/kt-a/SKILL.md", files)
        self.assertIn(".pi/agent/agents/kt-y.md", files)
        self.assertNotIn(".codex/agents/kt-y.toml", files)
        self.run_installer("uninstall", "pi")
        self.assertEqual(self.files_in(self.home), [])

    def test_role_models_reads_the_defaults_that_the_install_records(self):
        self.assertEqual(self.run_installer("install", "claude", "codex", "pi")[0], 0)
        installs, _ = role_models.read_models(self.home)
        self.assertEqual(installs, {a: p.default_models for a, p in install.PROFILES.items()})
        # The installer keeps copies of the names that `role_models` owns.
        self.assertEqual(install.SESSION, role_models.SESSION)
        for agent, p in install.PROFILES.items():
            with self.subTest(agent):
                self.assertLessEqual(set(p.default_models), set(role_models.ROLES))
        # An uninstall of codex leaves `role_models` with the other two
        # agents, as the manifest then records them.
        self.assertEqual(self.run_installer("uninstall", "codex")[0], 0)
        self.assertEqual(sorted(role_models.read_models(self.home)[0]), ["claude", "pi"])

    def test_a_manifest_of_the_earlier_form_is_read_and_extended(self):
        self.assertEqual(self.run_installer("install", "claude")[0], 0)
        path = os.path.join(self.home, *install.MANIFEST_PATH)
        with open(path) as f:
            data = json.load(f)
        # An earlier katai recorded only the files. `role_models` takes the
        # installed agents from the agents of the files, so claude stays
        # installed, with no default for any role.
        with open(path, "w") as f:
            json.dump({"files": data["files"]}, f)
        self.assertEqual(role_models.read_models(self.home)[0], {"claude": {}})
        self.assertEqual(self.run_installer("install", "claude")[0], 0)
        self.assertEqual(role_models.read_models(self.home)[0],
                         {"claude": install.PROFILES["claude"].default_models})

    def test_the_rules_of_the_skills_go_into_the_settings_and_leave_with_the_uninstall(self):
        self.write(os.path.join(self.source, "skills", "kt-a", "SKILL.md"),
                   b'---\nname: kt-a\nallowed-tools: Bash(python3 "{{skill_dir}}/scripts/a.py" *)'
                   b'\n---\n\nRun\n')
        settings_file = os.path.join(self.home, ".claude", "settings.json")
        rule = 'Bash(python3 "%s" *)' % os.path.join(self.home, ".claude", "skills", "kt-a",
                                                    "scripts", "a.py")
        self.write(settings_file, json.dumps({"model": "m", "permissions": {"allow": ["p"]}}).encode())
        # Nobody answers the settings question, so only the rules are
        # written and recorded.
        status, out, _ = self.run_installer("install", "claude")
        self.assertEqual(status, 0)
        self.assertIn(rule, out)
        with open(settings_file) as f:
            self.assertEqual(json.load(f), {"model": "m", "permissions": {"allow": ["p", rule]}})
        self.assertEqual(self.recorded_keys("claude"), [install.AddedEntries(install.ALLOW_PATH, [rule])])
        self.assertEqual(self.run_installer("uninstall", "claude")[0], 0)
        with open(settings_file) as f:
            self.assertEqual(json.load(f), {"model": "m", "permissions": {"allow": ["p"]}})

    def test_a_settings_file_that_cannot_be_read_stops_the_run_before_any_write(self):
        # Each row holds a settings file and what it holds. The run names pi
        # first, so a stop after pi's files would show.
        cases = {
            "a settings.json that holds no object": ((".claude", "settings.json"), b"[]"),
            "a config.toml that does not parse": ((".codex", "config.toml"), b"a = = b\n"),
        }
        for name, (parts, text) in cases.items():
            with self.subTest(name):
                self.home = self.folder("install-home-")
                self.write(os.path.join(self.home, *parts), text)
                status, _, err = self.run_installer("install", "pi", "claude", "codex")
                # Status 2 is the installer's stop on an error, and 1 a
                # conflict.
                self.assertEqual(status, 2)
                self.assertIn(parts[-1], err)
                self.assertEqual(self.files_in(self.home), [os.path.join(*parts)])

    def test_handover_tools_reads_the_tool_that_the_install_records(self):
        out, err = io.StringIO(), io.StringIO()
        args = install.parse_args(["install", "claude", "codex", "--home", self.home])
        plugins, _, _ = fake_plugins([ENABLED], True)
        self.assertEqual(install.install_agents(args, self.source, "/nonexistent", {}, out, err,
                                                plugins), 0)
        self.assertEqual(handover_tools.read_handover_tools(self.home), {"claude": HANDOVER.tool})
        self.assertEqual(self.run_installer("uninstall", "claude")[0], 0)
        self.assertEqual(handover_tools.read_handover_tools(self.home), {})

    def test_an_install_without_plugins_checks_no_handover(self):
        status, out, _ = self.run_installer("install", "claude")
        self.assertEqual(status, 0)
        self.assertIn("claude: the handover plugin is not checked", out)
        self.assertEqual(handover_tools.read_handover_tools(self.home), {})

    def test_a_conflict_writes_nothing_for_its_agent(self):
        self.write(os.path.join(self.home, ".claude", "skills", "kt-a", "SKILL.md"), b"mine\n")
        status, _, err = self.run_installer("install", "claude")
        self.assertEqual(status, 1)
        self.assertIn("SKILL.md", err)
        self.assertEqual(self.files_in(self.home), [".claude/skills/kt-a/SKILL.md"])

    def test_a_conflict_of_the_second_agent_keeps_the_first(self):
        self.write(os.path.join(self.home, ".pi", "agent", "agents", "kt-y.md"), b"mine\n")
        status, _, _ = self.run_installer("install", "claude", "pi")
        self.assertEqual(status, 1)
        files = self.files_in(self.home)
        self.assertIn(".claude/skills/kt-a/SKILL.md", files)
        # pi's skill would go to the shared `.agents/skills`, which only pi
        # installs in this test.
        self.assertNotIn(".agents/skills/kt-a/SKILL.md", files)

    def test_a_folder_where_a_file_goes_is_a_conflict(self):
        os.makedirs(os.path.join(self.home, ".claude", "agents", "kt-y.md"))
        status, _, err = self.run_installer("install", "claude")
        self.assertEqual(status, 1)
        self.assertIn("kt-y.md", err)
        self.assertNotIn(".claude/skills/kt-a/SKILL.md", self.files_in(self.home))

    def test_a_link_where_a_file_goes_is_a_conflict_and_its_target_stays(self):
        target = os.path.join(self.folder("install-target-"), "mine.md")
        self.write(target, b"mine\n")
        link = os.path.join(self.home, ".claude", "agents", "kt-y.md")
        os.makedirs(os.path.dirname(link))
        os.symlink(target, link)
        self.assertEqual(self.run_installer("install", "claude")[0], 1)
        self.assertEqual(self.run_installer("install", "claude", "--force")[0], 1)
        with open(target, "rb") as f:
            self.assertEqual(f.read(), b"mine\n")

    def with_a_rule(self):
        """Give the skill of the source one permission rule, and return it as
        an install below the home folder writes it."""
        self.write(os.path.join(self.source, "skills", "kt-a", "SKILL.md"),
                   b'---\nname: kt-a\nallowed-tools: Bash(python3 "{{skill_dir}}/scripts/a.py" *)'
                   b'\n---\n\nRun\n')
        return 'Bash(python3 "%s" *)' % os.path.join(self.home, ".claude", "skills", "kt-a",
                                                    "scripts", "a.py")

    def test_one_yes_applies_the_settings_of_every_agent_and_an_uninstall_takes_them_back(self):
        # A config.toml with a comment and a settings.json with the person's
        # `model` exist before the install of claude, codex and pi.
        #
        # 1. An install answered yes asks once and applies every setting.
        # 2. A second install finds every setting in place and asks nothing.
        # 3. An uninstall answered yes gives back both files as they were.
        rule = self.with_a_rule()
        state = os.path.join(self.home, ".local", "state", "katai")
        toml_before = "# mine\nmodel = \"o\"\n"
        self.write(os.path.join(self.home, ".codex", "config.toml"), toml_before.encode())
        self.write(os.path.join(self.home, ".claude", "settings.json"), b'{"model": "m"}')
        ask, asked = asker(True)

        # 1. install with yes
        self.assertEqual(self.run_installer("install", "claude", "codex", "pi", ask=ask)[0], 0)
        self.assertEqual(len(asked), 1)
        toml = self.read(".codex", "config.toml")
        self.assertTrue(toml.startswith(toml_before))
        self.assertEqual(tomllib.loads(toml), {
            "model": "o",
            "sandbox_workspace_write": {
                "writable_roots": [state, os.path.join(self.home, ".cache", "gh-pr-watch")],
                "network_access": True},
            "features": {"multi_agent_v2": {"enabled": True, "expose_spawn_agent_model_overrides": True}},
        })
        self.assertEqual(json.loads(self.read(".claude", "settings.json")), {
            "model": "m", "permissions": {"allow": [rule], "additionalDirectories": [state]}})
        # pi meets its setting while the key is absent, so it gets no file.
        self.assertFalse(os.path.exists(os.path.join(self.home, ".pi", "agent", "settings.json")))

        # 2. install again
        self.assertEqual(self.run_installer("install", "claude", "codex", "pi", ask=ask)[0], 0)
        self.assertEqual(len(asked), 1)

        # 3. uninstall with yes
        self.assertEqual(self.run_installer("uninstall", "claude", "codex", "pi", ask=ask)[0], 0)
        self.assertEqual(len(asked), 2)
        # tomlkit leaves the blank line that it put before the tables it
        # created, so the text comes back with one more newline at its end.
        toml = self.read(".codex", "config.toml")
        self.assertEqual(toml.rstrip("\n"), toml_before.rstrip("\n"))
        self.assertEqual(json.loads(self.read(".claude", "settings.json")), {"model": "m"})

    def test_an_uninstall_answered_no_leaves_the_settings_and_forgets_them(self):
        self.with_a_rule()
        state = os.path.join(self.home, ".local", "state", "katai")
        yes, _ = asker(True)
        self.assertEqual(self.run_installer("install", "claude", ask=yes)[0], 0)
        no, asked = asker(False)
        status, out, _ = self.run_installer("uninstall", "claude", ask=no)
        self.assertEqual(status, 0)
        self.assertEqual(len(asked), 1)
        # The question lists the state folder that katai added to
        # `permissions.additionalDirectories`.
        self.assertIn(state, out)
        # The rules go whatever the answer, because the install wrote them
        # without asking.
        self.assertEqual(json.loads(self.read(".claude", "settings.json")),
                         {"permissions": {"additionalDirectories": [state]}})
        self.assertFalse(os.path.exists(os.path.join(self.home, *install.MANIFEST_PATH)))

    def test_an_uninstall_asks_nothing_about_the_rules(self):
        # A no leaves claude with the rules recorded and no setting.
        self.with_a_rule()
        self.assertEqual(self.run_installer("install", "claude", ask=asker(False)[0])[0], 0)
        ask, asked = asker(True)
        self.assertEqual(self.run_installer("uninstall", "claude", ask=ask)[0], 0)
        self.assertEqual(asked, [])
        self.assertFalse(os.path.exists(os.path.join(self.home, ".claude", "settings.json")))

    def test_a_manifest_that_records_no_written_keys_stops_the_run(self):
        # The agent's record has the form that an earlier katai wrote, with
        # `allow` in place of `written_keys`.
        path = os.path.join(self.home, *install.MANIFEST_PATH)
        self.write(path, json.dumps({"files": {}, "agents": {
            "claude": {"handover_tool": None, "allow": []}}}).encode())
        status, _, err = self.run_installer("install", "claude")
        self.assertEqual(status, 2)
        self.assertIn(path, err)
        self.assertEqual(self.files_in(self.home), [os.path.relpath(path, self.home)])

    def test_an_uninstall_asks_nothing_where_katai_applied_no_setting(self):
        # The person had the setting of claude in place before katai, so the
        # install lists nothing for claude and records nothing. The install
        # is answered no, so katai applies none of codex's settings either.
        state = os.path.join(self.home, ".local", "state", "katai")
        before = {"permissions": {"additionalDirectories": [state]}}
        self.write(os.path.join(self.home, ".claude", "settings.json"), json.dumps(before).encode())
        ask, asked = asker(True)
        self.assertEqual(self.run_installer("install", "claude", "codex", ask=asker(False)[0])[0], 0)
        status, out, _ = self.run_installer("uninstall", "claude", "codex", ask=ask)
        self.assertEqual(status, 0)
        self.assertEqual(asked, [])
        self.assertNotIn("additionalDirectories", out)
        self.assertNotIn("network_access", out)
        self.assertEqual(json.loads(self.read(".claude", "settings.json")), before)

    def test_a_no_prints_the_missing_settings_and_applies_none(self):
        # The answer is no. The cases in which nobody answers are rows of
        # HandoverPluginTest, whose question goes through the same function
        # as the settings question, `answered_yes`.
        rule = self.with_a_rule()
        state = os.path.join(self.home, ".local", "state", "katai")
        # pi meets its setting while the key is absent, so its file sets it
        # false to be listed.
        pi_file = os.path.join(self.home, ".pi", "agent", "settings.json")
        self.write(pi_file, b'{"enableSkillCommands": false}')
        ask, asked = asker(False)
        status, out, _ = self.run_installer("install", "claude", "codex", "pi", ask=ask)
        self.assertEqual(status, 0)
        self.assertEqual(len(asked), 1)
        for key in (state, os.path.join(self.home, ".cache", "gh-pr-watch"),
                    "network_access", "expose_spawn_agent_model_overrides", "enableSkillCommands"):
            self.assertIn(key, out)
        self.assertFalse(os.path.exists(os.path.join(self.home, ".codex", "config.toml")))
        self.assertEqual(json.loads(self.read(".pi", "agent", "settings.json")),
                         {"enableSkillCommands": False})
        # The permission rules need no yes.
        self.assertEqual(json.loads(self.read(".claude", "settings.json")),
                         {"permissions": {"allow": [rule]}})

    def test_a_conflict_after_yes_writes_no_setting_of_its_agent(self):
        self.write(os.path.join(self.home, ".pi", "agent", "agents", "kt-y.md"), b"mine\n")
        self.write(os.path.join(self.home, ".pi", "agent", "settings.json"),
                   b'{"enableSkillCommands": false}')
        ask, _ = asker(True)
        self.assertEqual(self.run_installer("install", "claude", "pi", ask=ask)[0], 1)
        self.assertEqual(json.loads(self.read(".pi", "agent", "settings.json")),
                         {"enableSkillCommands": False})
        self.assertIn("additionalDirectories", json.loads(self.read(".claude", "settings.json"))
                      ["permissions"])

    def test_an_agent_named_twice_is_installed_once(self):
        # The fake answers one listing of the plugins, so a second pass of
        # claude would fail.
        plugins, _, asked = fake_plugins([MISSING], False)
        args = install.parse_args(["install", "claude", "claude", "--home", self.home])
        self.assertEqual(install.install_agents(args, self.source, "/nonexistent", {},
                                                io.StringIO(), io.StringIO(), plugins), 0)
        self.assertEqual(len([q for q in asked if HANDOVER.plugin in q]), 1)
        # Codex named twice still records `network_access` once, as the
        # AddedKey of a key that the file did not hold, and the uninstall
        # then deletes it, which leaves no config.toml.
        ask, _ = asker(True)
        self.assertEqual(self.run_installer("install", "codex", "codex", ask=ask)[0], 0)
        self.assertIn(install.AddedKey(("sandbox_workspace_write", "network_access"), True),
                      self.recorded_keys("codex"))
        self.assertEqual(self.run_installer("uninstall", "codex", ask=ask)[0], 0)
        self.assertFalse(os.path.exists(os.path.join(self.home, ".codex", "config.toml")))

    # The settings of Codex write the cache folder of the review watch, so
    # the installer's two names must be the ones the watch script uses.
    def test_the_codex_settings_name_the_cache_folder_of_the_review_watch(self):
        script = os.path.join(CLONE, "skills", "kt-github", "scripts", "gh-pr-watch.sh")
        with open(script) as f:
            self.assertIn("${XDG_CACHE_HOME:-$HOME/%s}/%s"
                          % (install.CACHE_FOLDER, install.WATCH_FOLDER), f.read())

    def test_a_dry_run_writes_nothing(self):
        status, out, _ = self.run_installer("install", "claude", "--dry-run")
        self.assertEqual(status, 0)
        self.assertIn("write", out)
        self.assertEqual(self.files_in(self.home), [])

    def test_home_given_reads_no_variable(self):
        elsewhere = self.folder("install-elsewhere-")
        env = {v: elsewhere for v in ("CLAUDE_CONFIG_DIR", "CODEX_HOME", "PI_CODING_AGENT_DIR")}
        self.assertEqual(self.run_installer("install", "claude", "codex", "pi", env=env)[0], 0)
        self.assertEqual(os.listdir(elsewhere), [])
        self.assertIn(".claude/skills/kt-a/SKILL.md", self.files_in(self.home))

    def test_a_source_that_cannot_be_installed_prints_one_line_and_returns_2(self):
        # `{{home}}` is a placeholder that the installer does not know.
        self.write(os.path.join(self.source, "skills", "kt-a", "SKILL.md"), b"Run {{home}}\n")
        status, _, err = self.run_installer("install", "claude")
        self.assertEqual(status, 2)
        self.assertEqual(len(err.splitlines()), 1)
        self.assertTrue(err.startswith("install: "))
        self.assertEqual(self.files_in(self.home), [])

    def test_a_left_out_folder_is_not_entered(self):
        # `__pycache__` is one of the names that LEFT_OUT of install.py lists.
        self.run_installer("install", "claude")
        files = self.files_in(self.home)
        self.assertIn(".claude/skills/kt-a/scripts/a.py", files)
        self.assertFalse([f for f in files if "__pycache__" in f])


if __name__ == "__main__":
    unittest.main()
