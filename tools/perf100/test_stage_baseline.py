import importlib.util
import sys
import tempfile
import unittest
from pathlib import Path


SCRIPT = Path(__file__).with_name("stage-baseline.py")
sys.path.insert(0, str(SCRIPT.parent))
SPEC = importlib.util.spec_from_file_location("stage_baseline", SCRIPT)
stage = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(stage)


class CopyOrVerifyTests(unittest.TestCase):
    def setUp(self):
        root = Path("C:/Users/Nico/AppData/Local/Temp/opencode/perf100-tests")
        root.mkdir(parents=True, exist_ok=True)
        self.temp = tempfile.TemporaryDirectory(dir=root)
        self.root = Path(self.temp.name)
        self.source = self.root / "seed"
        self.destination = self.root / "copy"
        (self.source / "nested").mkdir(parents=True)
        (self.source / "first.bin").write_bytes(b"first payload")
        (self.source / "nested/second.bin").write_bytes(b"second payload")

    def tearDown(self):
        self.temp.cleanup()

    def test_new_copy_is_hash_verified_and_resume_is_read_only(self):
        copied = stage.copy_or_verify(self.source, self.destination, False)
        self.assertEqual(copied, stage.tree(self.destination))
        before = stage.tree(self.destination)
        self.assertEqual(before, stage.copy_or_verify(self.source, self.destination, True))
        self.assertEqual(before, stage.tree(self.destination))

    def test_existing_destination_requires_explicit_resume(self):
        stage.copy_or_verify(self.source, self.destination, False)
        with self.assertRaises(FileExistsError):
            stage.copy_or_verify(self.source, self.destination, False)

    def test_resume_rejects_missing_or_changed_files_without_repair(self):
        stage.copy_or_verify(self.source, self.destination, False)
        (self.destination / "first.bin").write_bytes(b"modified")
        with self.assertRaises(ValueError):
            stage.copy_or_verify(self.source, self.destination, True)
        self.assertEqual((self.destination / "first.bin").read_bytes(), b"modified")

    def test_resume_rejects_additional_files(self):
        stage.copy_or_verify(self.source, self.destination, False)
        (self.destination / "untracked.bin").write_bytes(b"retain me")
        with self.assertRaises(ValueError):
            stage.copy_or_verify(self.source, self.destination, True)
        self.assertEqual((self.destination / "untracked.bin").read_bytes(), b"retain me")


if __name__ == "__main__":
    unittest.main()
