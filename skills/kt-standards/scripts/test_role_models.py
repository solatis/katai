"""Tests of role_models.py, run by `python3 -m unittest` in this folder."""

import contextlib
import io
import json
import os
import random
import shutil
import tempfile
import threading
import unittest

import role_models
from role_models import SESSION


class ModelOfTest(unittest.TestCase):
    def test_a_choice_wins_over_a_default(self):
        seed = random.randrange(1 << 32)
        rng = random.Random(seed)
        agents = ["a", "b", "c"]
        # None draws a role without a default or without a choice.
        models = [None, SESSION, "m1", "m2"]
        for _ in range(500):
            # Each agent and role draws a choice c and a default d, and only
            # those that are not None go into the two mappings.
            drawn = {(a, r): (rng.choice(models), rng.choice(models))
                     for a in agents for r in role_models.ROLES}
            installs = {a: {} for a in agents}
            chosen = {a: {} for a in agents}
            for (a, r), (c, d) in drawn.items():
                if d is not None:
                    installs[a][r] = d
                if c is not None:
                    chosen[a][r] = c
            for (a, r), (c, d) in drawn.items():
                self.assertEqual(role_models.model_of(a, r, installs, chosen),
                                 c if c is not None else d, "seed %d" % seed)


class ModelLineTest(unittest.TestCase):
    def test_each_role_gets_its_model_line(self):
        claude = {"claude": {"explore": "haiku", "judge": SESSION}}
        cases = {
            "a default": ("explore", claude, {}, "model: explore -- claude haiku"),
            "the session's model": ("judge", claude, {},
                                    "model: judge -- claude the session's model"),
            "an unset role": ("trace", claude, {},
                              "model: trace -- claude unset, the session's model until the seed asks"),
            "a choice of the user": ("explore", {**claude, "pi": {}}, {"pi": {"explore": "p/m"}},
                                     "model: explore -- claude haiku; pi p/m"),
            "no installed agent": ("judge", {}, {}, "model: judge -- the session's model"),
        }
        for name, (role, installs, chosen, line) in cases.items():
            with self.subTest(name):
                self.assertEqual(role_models.model_line(role, installs, chosen), line)

    def test_a_role_is_unset_only_without_a_choice_and_a_default(self):
        installs = {"claude": {"explore": "haiku", "trace": "sonnet", "judge": SESSION},
                    "pi": {"judge": SESSION}}
        cases = {
            "nothing chosen": ({}, {"pi": ["explore", "trace"]}),
            "one role chosen": ({"pi": {"trace": SESSION}}, {"pi": ["explore"]}),
            "every role chosen": ({"pi": {"explore": "a", "trace": "b"}}, {}),
        }
        for name, (chosen, unset) in cases.items():
            with self.subTest(name):
                self.assertEqual(role_models.roles_without_model(installs, chosen), unset)


class WithUserModelsTest(unittest.TestCase):
    def test_each_refused_choice_names_its_key(self):
        installs = {"pi": {}}
        cases = {
            "an agent that no install records": ("codex", [("judge", "m")], "codex"),
            "a role outside the three": ("pi", [("judge", "m"), ("review", "m")], "review"),
        }
        for name, (agent, pairs, key) in cases.items():
            with self.subTest(name):
                with self.assertRaises(role_models.RoleError) as raised:
                    role_models.with_user_models({}, agent, pairs, installs)
                self.assertIn(key, str(raised.exception))

    def test_a_choice_keeps_the_other_choices(self):
        before = {"pi": {"explore": "a"}, "codex": {"judge": "b"}}
        after = role_models.with_user_models(before, "pi", [("trace", "c")],
                                             {"pi": {}, "codex": {}})
        self.assertEqual(after, {"pi": {"explore": "a", "trace": "c"}, "codex": {"judge": "b"}})


class UserFileTest(unittest.TestCase):
    # Each test writes a manifest that records an install of pi below a
    # scratch home, and runs `main` against that home. The installed agents
    # are the agents of the manifest's files. The manifest lists pi as the
    # agent of one file, which makes pi installed, and nothing reads the
    # file's path or hash. pi's install gives judge a default and leaves
    # explore and trace without one, so `missing` prints those two.
    def setUp(self):
        self.home = tempfile.mkdtemp(prefix="role-models-home-")
        self.addCleanup(shutil.rmtree, self.home)
        self.write(role_models.MANIFEST_PATH, json.dumps({
            "files": {"/x": {"sha256": "0", "agents": ["pi"]}},
            "installs": {"pi": {"judge": SESSION}},
        }))

    def write(self, parts, text):
        path = os.path.join(self.home, *parts)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w") as f:
            f.write(text)

    def run_main(self, *argv):
        """Run main below the scratch home and return the status, stdout and stderr."""
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            status = role_models.main(list(argv), home=self.home)
        return status, out.getvalue(), err.getvalue()

    def test_a_choice_is_kept_in_the_user_file(self):
        self.assertEqual(self.run_main("missing")[1], "pi: explore, trace\n")
        self.assertEqual(self.run_main("set", "pi", "explore=p/small", "trace=session")[0], 0)
        self.assertEqual(self.run_main("line", "explore")[1], "model: explore -- pi p/small\n")
        self.assertEqual(self.run_main("missing")[1], "")

    def test_each_malformed_user_file_is_refused_with_its_path(self):
        cases = {
            "no object": "[]",
            "a model that is no string": '{"pi": {"explore": 3}}',
            "an empty model": '{"pi": {"explore": ""}}',
            "a role outside the three": '{"pi": {"review": "m"}}',
        }
        for name, text in cases.items():
            with self.subTest(name):
                self.write(role_models.USER_MODELS_PATH, text)
                status, out, err = self.run_main("line", "judge")
                self.assertEqual(status, 2)
                self.assertEqual(out, "")
                self.assertIn("models.json", err)

    def test_two_choices_recorded_at_once_are_both_kept(self):
        # Each thread records one role of pi many times, and without the lock
        # one thread's write would drop the other's role.
        def record(role):
            for i in range(300):
                role_models.record_user_models(self.home, "pi", [(role, "m%d" % i)])

        threads = [threading.Thread(target=record, args=(r,)) for r in ("explore", "trace")]
        for t in threads:
            t.start()
        for t in threads:
            t.join()
        _, chosen = role_models.read_models(self.home)
        self.assertEqual(chosen, {"pi": {"explore": "m299", "trace": "m299"}})

    def test_a_manifest_of_the_earlier_form_gives_no_default(self):
        self.write(role_models.MANIFEST_PATH, json.dumps({
            "files": {"/x": {"sha256": "0", "agents": ["codex"]}},
        }))
        self.assertEqual(self.run_main("missing")[1], "codex: explore, trace, judge\n")


if __name__ == "__main__":
    unittest.main()
