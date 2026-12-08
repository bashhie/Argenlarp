import importlib.util
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("sync_upstream", Path(__file__).parents[1]/"scripts"/"sync_upstream.py")
sync = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sync)


class SynchronizationTests(unittest.TestCase):
    def exercise(self, *, included=False, divergent=False, existing=False, conflicts=False):
        calls = []
        def git(*args, check=True):
            calls.append(args)
            output, code = "", 0
            if args[:2] == ("remote", "get-url"):
                output = "https://github.com/bashhie/larp.git\n"
            elif args[0] == "rev-parse":
                output = ("a" if args[1].endswith("official/main") else "b")*40
            elif args[0] == "ls-remote":
                output = "c"*40 + "\trefs/heads/sync/upstream-main" if divergent else ""
            elif args[:2] == ("merge-base", "--is-ancestor"):
                code = int(divergent or not included)
            elif args[0] == "merge-base":
                output = "d"*40
            elif args[0] == "merge-tree":
                output = "e"*40 + "\ncrates/example.rs\n\nCONFLICT" if conflicts else "e"*40
                code = int(conflicts)
            return subprocess.CompletedProcess(args, code, output, "")
        api_calls = []
        def api(repo, path, method="GET", data=None):
            api_calls.append((path, method, data))
            if method == "GET":
                return [{"number": 7}] if existing else []
            return {"html_url": "https://github.com/bashhie/larp/pull/7"}
        with patch.object(sync, "git", side_effect=git), patch.object(sync, "api", side_effect=api):
            sync.sync("bashhie/larp")
        return calls, api_calls

    def test_no_changes_need_no_push_or_pull_request(self):
        calls, api = self.exercise(included=True)
        self.assertFalse(any(call[0] == "push" for call in calls))
        self.assertEqual(api, [])

    def test_new_commits_only_push_synchronization_branch(self):
        calls, api = self.exercise()
        pushes = [call for call in calls if call[0] == "push"]
        self.assertEqual(pushes, [("push", "origin", "a"*40+":refs/heads/sync/upstream-main")])
        self.assertEqual(api[-1][1], "POST")
        self.assertEqual(api[-1][2]["base"], "integration/optimization")

    def test_divergent_sync_history_is_never_overwritten(self):
        with self.assertRaisesRegex(RuntimeError, "diverged"):
            self.exercise(divergent=True)

    def test_conflicts_update_the_existing_pull_request(self):
        _, api = self.exercise(existing=True, conflicts=True)
        self.assertEqual(api[-1][0:2], ("pulls/7", "PATCH"))
        self.assertIn("crates/example.rs", api[-1][2]["body"])

    def test_another_destination_is_rejected_before_git_access(self):
        with patch.object(sync, "git") as git:
            with self.assertRaises(ValueError):
                sync.sync("someone/else")
            git.assert_not_called()


if __name__ == "__main__":
    unittest.main()
