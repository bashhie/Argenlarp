import importlib.util
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

SPEC = importlib.util.spec_from_file_location("clone_data_arm", Path(__file__).with_name("clone-data-arm.py"))
clone_tool = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(clone_tool)


class DataArmTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(dir="C:/Users/Nico/AppData/Local/Temp/opencode")
        self.root = Path(self.temp.name)
        self.source = self.root / "template"
        (self.source / "nested").mkdir(parents=True)
        (self.source / "nested/save.dat").write_bytes(b"disposable save bytes")
        self.destination = self.root / "candidate-data"
        self.manifest = self.root / "candidate-data.json"

    def tearDown(self):
        self.temp.cleanup()

    def test_clone_is_hash_bound_and_refuses_replacement(self):
        result = clone_tool.clone(self.source, self.destination, self.manifest)
        self.assertEqual(result["files"], 1)
        self.assertEqual((self.destination / "nested/save.dat").read_bytes(), b"disposable save bytes")
        with self.assertRaises(FileExistsError):
            clone_tool.clone(self.source, self.destination, self.manifest)

    def test_overlapping_paths_fail_before_creating_a_copy(self):
        for destination in [self.source, self.source / "nested/copy", self.root]:
            with self.subTest(destination=destination):
                with self.assertRaisesRegex(ValueError, "overlap"):
                    clone_tool.clone(self.source, destination, self.manifest)
        self.assertFalse(self.manifest.exists())
        self.assertFalse((self.source / "nested/copy").exists())

    def test_manifest_cannot_change_the_source_or_arm(self):
        for manifest in [self.source / "manifest.json", self.destination / "manifest.json"]:
            with self.subTest(manifest=manifest):
                with self.assertRaisesRegex(ValueError, "outside"):
                    clone_tool.clone(self.source, self.destination, manifest)
        self.assertFalse(self.destination.exists())

    def test_existing_manifest_and_arm_are_never_replaced(self):
        self.manifest.write_bytes(b"retained evidence")
        with self.assertRaises(FileExistsError):
            clone_tool.clone(self.source, self.destination, self.manifest)
        self.assertEqual(self.manifest.read_bytes(), b"retained evidence")
        self.assertFalse(self.destination.exists())

    def test_source_change_during_copy_preserves_failure_without_sealing_it(self):
        original_copy = clone_tool.shutil.copytree

        def changing_copy(source, destination, *args, **kwargs):
            result = original_copy(source, destination, *args, **kwargs)
            if Path(source) == self.source:
                (self.source / "nested/save.dat").write_bytes(b"changed during copy")
            return result

        with patch.object(clone_tool.shutil, "copytree", side_effect=changing_copy):
            with self.assertRaisesRegex(ValueError, "copy differs"):
                clone_tool.clone(self.source, self.destination, self.manifest)
        self.assertTrue(self.destination.is_dir())
        self.assertFalse(self.manifest.exists())
        self.assertEqual((self.destination / "nested/save.dat").read_bytes(), b"disposable save bytes")

    def test_linked_member_is_refused_before_copy(self):
        member = self.source / "nested/save.dat"
        is_junction = Path.is_junction
        with patch.object(Path, "is_junction", lambda path: path == member or is_junction(path)):
            with self.assertRaisesRegex(ValueError, "Linked data"):
                clone_tool.clone(self.source, self.destination, self.manifest)
        self.assertFalse(self.destination.exists())

    def test_disposable_changes_leave_template_bytes_intact(self):
        clone_tool.clone(self.source, self.destination, self.manifest)
        (self.destination / "nested/save.dat").write_bytes(b"test progress")
        self.assertEqual((self.source / "nested/save.dat").read_bytes(), b"disposable save bytes")


if __name__ == "__main__":
    unittest.main()
