import hashlib
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

from PIL import Image

SPEC = importlib.util.spec_from_file_location("render_compare", Path(__file__).with_name("compare-render-output.py"))
tool = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(tool)


class RenderOutputTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(dir="C:/Users/Nico/AppData/Local/Temp/opencode")
        self.root = Path(self.temp.name)
        self.output = self.root / "comparison"

    def tearDown(self):
        self.temp.cleanup()

    def capture(self, name, pixels, **changes):
        path = self.root / f"{name}.png"
        image = Image.new("RGB", (2, 1))
        image.putdata(pixels)
        image.save(path)
        identity = dict(platform="test-fixture", scene="generated transfer-function test",
            camera=[0, 0, 0, 0, 0, 0], simulation_state="fixed", resolution=[2, 1],
            render_settings={"aa": "off"}, temporal_frame=0, temporal_warmup=0, color_space="srgb",
            image=path.name, image_sha256=hashlib.sha256(path.read_bytes()).hexdigest(), source_evidence="unit test")
        identity.update(changes)
        metadata = path.with_suffix(".json")
        metadata.write_text(json.dumps(identity))
        return metadata

    def test_identical_pixels_compare_exactly_without_claiming_console_parity(self):
        pixels = [(0, 64, 255), (128, 32, 16)]
        result = tool.compare(self.capture("a", pixels), self.capture("b", pixels), self.output, 0, 0)
        self.assertTrue(result["within_tolerance"])
        self.assertEqual(result["rmse"], 0)
        self.assertEqual(result["exact_pixels_different"], 0)
        self.assertEqual(result["status"], "TESTED")

    def test_srgb_transfer_and_reported_error_are_numeric(self):
        a = self.capture("a", [(0, 0, 0)] * 2)
        b = self.capture("b", [(255, 0, 0), (128, 0, 0)])
        result = tool.compare(a, b, self.output, 0, 0)
        half = ((128 / 255 + .055) / 1.055) ** 2.4
        self.assertAlmostEqual(result["mean_absolute_error"], (1 + half) / 6)
        self.assertAlmostEqual(result["rmse"], ((1 + half * half) / 6) ** .5)
        self.assertFalse(result["within_tolerance"])
        self.assertEqual(result["pixels_exceeding_tolerance"], 2)

    def test_different_scene_and_corrupt_image_refuse_comparison(self):
        a = self.capture("a", [(0, 0, 0)] * 2)
        b = self.capture("b", [(0, 0, 0)] * 2, camera=[1, 0, 0, 0, 0, 0])
        with self.assertRaisesRegex(ValueError, "camera"):
            tool.compare(a, b, self.output, 0, 0)
        (self.root / "b.png").write_bytes(b"modified capture")
        with self.assertRaisesRegex(ValueError, "retained identity"):
            tool.compare(a, b, self.output, 0, 0)
        self.assertFalse(self.output.exists())

    def test_masks_report_excluded_pixels_and_never_change_originals(self):
        a = self.capture("a", [(0, 0, 0)] * 2)
        b = self.capture("b", [(0, 0, 0), (255, 255, 255)])
        mask = self.root / "mask.png"
        image = Image.new("L", (2, 1))
        image.putdata([255, 0])
        image.save(mask)
        before = tool.sha(self.root / "b.png")
        result = tool.compare(a, b, self.output, 0, 0, mask)
        self.assertTrue(result["within_tolerance"])
        self.assertEqual(result["pixels_excluded"], 1)
        self.assertEqual(result["pixels_compared"], 1)
        self.assertEqual(tool.sha(self.root / "b.png"), before)
        with self.assertRaises(FileExistsError):
            tool.compare(a, b, self.output, 0, 0, mask)

    def test_empty_mask_and_nonfinite_tolerance_are_refused(self):
        a = self.capture("a", [(0, 0, 0)] * 2)
        b = self.capture("b", [(0, 0, 0)] * 2)
        mask = self.root / "mask.png"
        Image.new("L", (2, 1)).save(mask)
        with self.assertRaisesRegex(ValueError, "no pixels"):
            tool.compare(a, b, self.output, 0, 0, mask)
        for value in [float("nan"), float("inf"), -1]:
            with self.assertRaisesRegex(ValueError, "finite"):
                tool.compare(a, b, self.output, value, 0)
