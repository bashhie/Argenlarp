import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

from PIL import Image

SPEC = importlib.util.spec_from_file_location("references", Path(__file__).with_name("visual-reference.py"))
tool = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(tool)


class ReferenceTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.image = self.root / "supplied.png"
        Image.new("RGB", (16, 9), (50, 100, 150)).save(self.image)
        self.catalog = self.root / "visual-reference-catalog.json"
        self.storage = self.root / "visual-validation"

    def tearDown(self):
        self.temp.cleanup()

    def register(self, name="ref-001", kind="screenshot", details=None):
        return tool.register(self.image, self.catalog, self.storage, name, kind, details or {})

    def test_preserved_original_is_byte_identical_and_unknowns_remain_unknown(self):
        result = self.register()
        self.assertEqual(Path(result["original"]).read_bytes(), self.image.read_bytes())
        self.assertEqual(result["dimensions"], [16, 9])
        self.assertEqual(result["original_sha256"], tool.sha(self.image))
        self.assertIsNone(result["scene_description"])
        self.assertIsNone(result["corresponding_runtime_capture"])
        self.assertEqual(result["validation_status"], "BLOCKED")

    def test_repeated_reference_id_never_replaces_catalog_or_original(self):
        result = self.register()
        catalog_before = self.catalog.read_bytes()
        with self.assertRaisesRegex(ValueError, "already exists"):
            self.register()
        self.assertEqual(self.catalog.read_bytes(), catalog_before)
        self.assertEqual(tool.sha(Path(result["original"])), result["original_sha256"])

    def test_catalog_history_retains_previous_exact_revision(self):
        self.register()
        old = self.catalog.read_bytes()
        self.register("ref-002")
        archives = list((self.storage / "catalog-history").glob("*.json"))
        self.assertEqual(len(archives), 1)
        self.assertEqual(archives[0].read_bytes(), old)
        self.assertEqual(len(json.loads(self.catalog.read_text())["references"]), 2)

    def test_display_photograph_tracks_camera_and_monitor_uncertainty(self):
        result = self.register(kind="display-photograph")
        self.assertIn("camera exposure and white balance", result["known_uncertainties"])
        self.assertIn("display perspective", result["known_uncertainties"])

    def test_modified_preserved_original_is_detected(self):
        result = self.register()
        Path(result["original"]).write_bytes(b"corrupt preserved evidence")
        with self.assertRaisesRegex(ValueError, "modified"):
            self.register("ref-002")

    def test_invalid_ids_and_corrupt_inputs_never_enter_catalog(self):
        for value in ["../unsafe", "", "UPPERCASE", "slash/path"]:
            with self.assertRaises(ValueError):
                self.register(value)
        self.image.write_bytes(b"corrupt")
        with self.assertRaises(ValueError):
            self.register()
        self.assertFalse(self.catalog.exists())
