"""Tests of install.py, run by `python3 -m unittest` at the root of the clone."""

import random
import tomllib
import unittest

import install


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
                    install.fill("a " + text + " b", {"skill_dir": "/s"})


class NamesOfTheCloneTest(unittest.TestCase):
    def test_each_name_stays_or_is_installed(self):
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


def toml_value(encoded):
    """Return the text that a TOML parser reads from an encoded string."""
    return tomllib.loads("v = " + encoded)["v"]


class TomlStringTest(unittest.TestCase):
    def test_each_named_text_comes_back(self):
        cases = {
            "plain text": "Reads the code.",
            "a quote": 'say "yes"',
            "three quotes": 'a """ b',
            "a backslash": "a\\b",
            "a backslash before a quote": 'a\\"b',
            "a body that ends in a newline": "line one\nline two\n",
        }
        for name, text in cases.items():
            with self.subTest(name):
                self.assertEqual(toml_value(install.toml_string(text)), text)

    def test_every_drawn_text_comes_back(self):
        seed = random.randrange(1 << 32)
        rng = random.Random(seed)
        alphabet = ['"', "\\", "\n", "\t", "a", "\x01"]
        for _ in range(500):
            text = "".join(rng.choice(alphabet) for _ in range(rng.randint(0, 12)))
            self.assertEqual(toml_value(install.toml_string(text)), text, "seed %d" % seed)


SUBAGENT_SOURCE = "---\nname: kt-x\ndescription: Reads code: it changes nothing\naccess: read\n---\n\nRead the code.\n"


class SubagentSourceTest(unittest.TestCase):
    def test_each_source_is_parsed_or_refused_with_its_path(self):
        cases = {
            "a value that holds a colon": (SUBAGENT_SOURCE, "Reads code: it changes nothing"),
            "no opening ---": (SUBAGENT_SOURCE[len("---\n") :], None),
            "no closing line": ("---\nname: kt-x\ndescription: d\naccess: read\n", None),
            "a missing key": (SUBAGENT_SOURCE.replace("access: read\n", ""), None),
            "an access that is neither read nor run": (
                SUBAGENT_SOURCE.replace("access: read", "access: write"), None,
            ),
        }
        for name, (text, description) in cases.items():
            with self.subTest(name):
                if description is None:
                    with self.assertRaisesRegex(install.InstallError, "^subagents/kt-x.md: "):
                        install.parse_subagent("subagents/kt-x.md", text)
                else:
                    s = install.parse_subagent("subagents/kt-x.md", text)
                    self.assertEqual(s.description, description)

    def test_two_subagents_of_one_name_are_refused(self):
        skills = {
            "kt-a": ({}, {"subagents/kt-x.md": SUBAGENT_SOURCE}),
            "kt-b": ({}, {"subagents/kt-y.md": SUBAGENT_SOURCE}),
        }
        with self.assertRaises(install.InstallError) as raised:
            install.with_parsed_subagents(skills)
        self.assertIn("kt-a", str(raised.exception))
        self.assertIn("kt-b", str(raised.exception))


SUBAGENT = install.Subagent("kt-x", "Reads code.", install.READ, "Read the code.\n")


class SubagentFileTest(unittest.TestCase):
    def test_a_markdown_profile_names_its_tools_per_access(self):
        cases = {
            "claude": ("Read, Grep, Glob", "Read, Grep, Glob, Bash"),
            "pi": ("read,grep,find,ls", "read,grep,find,ls,bash"),
        }
        for agent, tools in cases.items():
            for access, expected in zip((install.READ, install.RUN), tools):
                with self.subTest(agent=agent, access=access):
                    s = SUBAGENT._replace(access=access)
                    file_name, text = install.subagent_file(install.PROFILES[agent], s)
                    keys, body = install.front_matter(file_name, text)
                    self.assertEqual(file_name, "kt-x.md")
                    self.assertEqual(
                        keys, {"name": "kt-x", "description": "Reads code.", "tools": expected}
                    )
                    self.assertEqual(body, s.body)

    def test_codex_parses_as_toml_with_the_body_as_instructions(self):
        file_name, text = install.subagent_file(install.PROFILES["codex"], SUBAGENT)
        self.assertEqual(file_name, "kt-x.toml")
        self.assertEqual(
            tomllib.loads(text),
            {"name": "kt-x", "description": "Reads code.", "developer_instructions": "Read the code.\n"},
        )


SKILL_MD = b"---\nname: kt-a\ndescription: d\n---\n\nRun {{skill_dir}}/scripts/a.py\n"
ONE_SKILL = {"kt-a": ({"SKILL.md": SKILL_MD, "scripts/a.py": b"print('{{x}}')\n"}, [SUBAGENT])}


def rendering_for(agent, home, env):
    """Return the rendering of ONE_SKILL for an agent, with its roots in home and env."""
    p = install.PROFILES[agent]
    return install.rendering(
        ONE_SKILL, p, install.root(p.skills_root, p, home, env),
        install.root(p.subagents_root, p, home, env),
    )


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
                skill_md = [v for k, v in out.items() if k.endswith("SKILL.md")][0]
                self.assertIn(b"Run /h/", skill_md)
                self.assertIn(b"/kt-a/scripts/a.py", skill_md)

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


if __name__ == "__main__":
    unittest.main()
