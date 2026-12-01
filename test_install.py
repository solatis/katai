"""Tests of install.py, run by `python3 -m unittest` at the root of the clone."""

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


if __name__ == "__main__":
    unittest.main()
