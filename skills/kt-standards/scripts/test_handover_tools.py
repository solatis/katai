"""Tests of handover_tools.py, run by `python3 -m unittest` in this folder."""

import json
import os
import shutil
import tempfile
import unittest

import handover_tools


class ReadHandoverToolsTest(unittest.TestCase):
    def setUp(self):
        self.home = tempfile.mkdtemp(prefix="handover-tools-home-")
        self.addCleanup(shutil.rmtree, self.home)

    def write_manifest(self, text):
        path = os.path.join(self.home, *handover_tools.MANIFEST_PATH)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w") as f:
            f.write(text)

    def test_each_manifest_gives_its_tools(self):
        # Each row holds the manifest's text, or None for no manifest, and
        # the tools read from it.
        agents = {"claude": {"handover_tool": "t", "written_keys": []},
                  "codex": {"handover_tool": None, "written_keys": []}}
        cases = {
            "no manifest": (None, {}),
            "a manifest of an earlier katai": (json.dumps({"files": {}}), {}),
            "one agent with a tool": (json.dumps({"files": {}, "agents": agents}), {"claude": "t"}),
        }
        for name, (text, tools) in cases.items():
            with self.subTest(name):
                if text is not None:
                    self.write_manifest(text)
                self.assertEqual(handover_tools.read_handover_tools(self.home), tools)

    def test_a_manifest_of_another_shape_is_refused_with_its_path(self):
        for text in ("no json", json.dumps({"agents": {"claude": {}}})):
            with self.subTest(text):
                self.write_manifest(text)
                with self.assertRaises(handover_tools.HandoverError) as raised:
                    handover_tools.read_handover_tools(self.home)
                self.assertIn("install.json", str(raised.exception))

    def test_the_tools_are_named_with_their_agents(self):
        self.assertEqual(handover_tools.tools_entry({"codex": "b", "claude": "a"}),
                         "`a` (claude), `b` (codex)")
        self.assertEqual(handover_tools.tools_entry({}), "")


if __name__ == "__main__":
    unittest.main()
