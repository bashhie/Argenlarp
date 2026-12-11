"""Exercise launch isolation with the installed runtime's --version command.

These are harness correctness tests, not rendering or gameplay measurements.
The runtime path is explicit, so other machines skip the installed-image test.
"""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

SCRIPT = Path(__file__).with_name("run.ps1")


@unittest.skipUnless(os.name == "nt", "Windows process launch harness")
class LaunchTests(unittest.TestCase):
    def run_fixture(self, root: Path, output: Path):
        runtime = Path(os.environ["ARGENLARP_TEST_RUNTIME"])
        return subprocess.run(["powershell", "-NoProfile", "-File", str(SCRIPT),
                               "-Preview", str(root / "preview.json"), "-Runtime", str(runtime),
                               "-ExpectedSha256", hashlib.sha256(runtime.read_bytes()).hexdigest(),
                               "-DataTemplate", str(root / "template"),
                               "-SettingsRelativePath", "settings.ini", "-Output", str(output)],
                              capture_output=True, text=True, timeout=30)

    @unittest.skipUnless(os.environ.get("ARGENLARP_TEST_RUNTIME"), "set an installed runtime for --version only")
    def test_launch_copy_preserves_template_and_existing_evidence(self):
        with tempfile.TemporaryDirectory(prefix="native-perf-launch-") as directory:
            root = Path(directory)
            template = root / "template"
            template.mkdir()
            settings = b"[picture]\nframe_generation = off\nupscaler = dlss\n"
            (template / "settings.ini").write_bytes(settings)
            (template / "bindings.ini").write_bytes(b"retained controls\n")
            (root / "preview.json").write_text(json.dumps({"arguments": ["--version"], "environment": []}))
            output = root / "new launch with spaces"
            result = self.run_fixture(root, output)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            record_bytes = (output / "process.json").read_bytes()
            record = json.loads(record_bytes.decode("utf-8-sig"))
            self.assertEqual(record["exit_code"], 0)
            self.assertEqual(record["argv"], ["--version"])
            self.assertIn("argenlarp", (output / "stdout.log").read_text().lower())
            self.assertEqual((template / "settings.ini").read_bytes(), settings)
            self.assertEqual((output / "data/settings.ini").read_bytes(), settings)
            self.assertEqual(record["settings_sha256_before"], record["settings_sha256_after"])
            second = root / "second isolated launch"
            repeated = self.run_fixture(root, second)
            self.assertEqual(repeated.returncode, 0, repeated.stdout + repeated.stderr)
            other = json.loads((second / "process.json").read_text(encoding="utf-8-sig"))
            self.assertEqual(record["runtime_environment_sha256"], other["runtime_environment_sha256"])
            self.assertEqual(len(record["runtime_environment_sha256"]), 64)
            self.assertNotEqual(record["settings_path"], other["settings_path"])
            refused = self.run_fixture(root, output)
            self.assertNotEqual(refused.returncode, 0)
            self.assertEqual((output / "process.json").read_bytes(), record_bytes)
            nested = self.run_fixture(root, template / "recursive copy")
            self.assertNotEqual(nested.returncode, 0)
            self.assertFalse((template / "recursive copy").exists())


if __name__ == "__main__":
    unittest.main()
