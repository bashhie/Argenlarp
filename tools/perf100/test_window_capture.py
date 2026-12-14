from pathlib import Path
import os
import subprocess
import tempfile
import unittest


@unittest.skipUnless(os.name == "nt", "Native Windows evidence publication")
class WindowCaptureTests(unittest.TestCase):
    def test_existing_image_and_metadata_are_refused_before_process_lookup(self):
        with tempfile.TemporaryDirectory() as temporary:
            image = Path(temporary) / "capture.png"
            for member in [image, Path(str(image) + ".jsonl")]:
                member.write_bytes(b"preserved evidence")
                script = Path(__file__).resolve().parents[1] / "v2-game-window.ps1"
                result = subprocess.run(["powershell.exe", "-NoProfile", "-File", str(script),
                    "-GameProcess", "2147483647", "-ExpectedExe", "absent.exe", "-Output", str(image)],
                    capture_output=True, text=True)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("already exists", result.stderr)
                self.assertEqual(member.read_bytes(), b"preserved evidence")
                member.unlink()
