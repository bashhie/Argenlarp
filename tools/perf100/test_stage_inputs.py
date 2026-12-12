import importlib.util
from pathlib import Path
import tempfile
import unittest
import os

SPEC = importlib.util.spec_from_file_location("stage_inputs", Path(__file__).with_name("stage-inputs.py"))
stage = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(stage)


class SeedVerificationTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(dir="C:/Users/Nico/AppData/Local/Temp/opencode")
        self.seed, self.arm = [Path(self.temp.name) / name for name in ["seed", "arm"]]
        for folder in [self.seed, self.arm]:
            folder.mkdir()
            (folder / "entry").write_bytes(b"persisted valid cache")

    def tearDown(self):
        self.temp.cleanup()

    def test_equal_metadata_does_not_hide_cache_corruption(self):
        original = (self.seed / "entry").stat()
        (self.arm / "entry").write_bytes(b"corrupted valid cache")
        os.utime(self.arm / "entry", ns=(original.st_atime_ns, original.st_mtime_ns))
        with self.assertRaisesRegex(ValueError, "bytes differ"):
            stage.verify_seed(self.seed, self.arm)
        self.assertEqual((self.arm / "entry").read_bytes(), b"corrupted valid cache")

    def test_verified_clones_are_never_modified(self):
        before = (self.arm / "entry").stat().st_mtime_ns
        result = stage.verify_seed(self.seed, self.arm)
        self.assertEqual(len(result["files"]), 1)
        self.assertEqual((self.arm / "entry").stat().st_mtime_ns, before)

    def test_incomplete_clone_is_preserved_and_refused(self):
        (self.seed / "second").write_bytes(b"missing")
        with self.assertRaisesRegex(ValueError, "inventories differ"):
            stage.verify_seed(self.seed, self.arm)
        self.assertFalse((self.arm / "second").exists())


if __name__ == "__main__":
    unittest.main()
