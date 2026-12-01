"""The end-to-end test of install.py, which starts it as a program. Run by
`python3 -m unittest discover -s e2e` at the root of the clone."""

import os
import shutil
import subprocess
import tempfile
import unittest

CLONE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


class InstallCommandTest(unittest.TestCase):
    def test_the_command_installs_the_clone_it_lies_in(self):
        home = tempfile.mkdtemp(prefix="install-e2e-home-")
        elsewhere = tempfile.mkdtemp(prefix="install-e2e-cwd-")
        self.addCleanup(shutil.rmtree, home)
        self.addCleanup(shutil.rmtree, elsewhere)
        # The test starts `python3` from the PATH, as the README tells a
        # person to run the installer.
        done = subprocess.run(
            ["python3", os.path.join(CLONE, "install.py"), "install", "claude", "--home", home],
            cwd=elsewhere, capture_output=True, text=True,
        )
        self.assertEqual(done.returncode, 0, done.stderr)
        # One installed skill shows that the program found the clone it lies
        # in. CloneSkillsTest of test_install.py checks every skill.
        skill_md = os.path.join(home, ".claude", "skills", "kt-codebase-analysis", "SKILL.md")
        self.assertTrue(os.path.isfile(skill_md))


if __name__ == "__main__":
    unittest.main()
