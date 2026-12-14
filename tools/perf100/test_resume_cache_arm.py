import importlib.util
from pathlib import Path
import tempfile
import unittest

SPEC = importlib.util.spec_from_file_location("resume_cache", Path(__file__).with_name("resume-cache-arm.py"))
tool = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(tool)


class ResumeCacheTests(unittest.TestCase):
    def test_missing_and_truncated_files_are_recovered_without_losing_any_bytes(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            seed, arm, evidence = [root / name for name in ["seed", "arm", "evidence"]]
            seed.mkdir()
            arm.mkdir()
            (seed / "whole").write_bytes(b"valid seed")
            (seed / "missing").write_bytes(b"missing copy")
            (arm / "whole").write_bytes(b"partial")
            result = tool.resume(seed, arm, evidence, True)
            self.assertEqual(result["status"], "TESTED")
            self.assertEqual(result["files"], 2)
            self.assertEqual(result["preserved_incomplete"], 1)
            self.assertEqual((evidence / "incomplete/whole").read_bytes(), b"partial")
            self.assertEqual((arm / "whole").read_bytes(), (seed / "whole").read_bytes())
            self.assertEqual((seed / "whole").read_bytes(), b"valid seed")

    def test_mismatching_file_requires_preservation_and_overlap_is_refused(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            seed, arm = root / "seed", root / "arm"
            seed.mkdir()
            arm.mkdir()
            (seed / "file").write_bytes(b"original")
            (arm / "file").write_bytes(b"different")
            with self.assertRaisesRegex(ValueError, "preserve"):
                tool.resume(seed, arm, root / "evidence")
            self.assertEqual((arm / "file").read_bytes(), b"different")
            with self.assertRaisesRegex(ValueError, "overlap"):
                tool.resume(seed, seed / "child", root / "evidence2")
