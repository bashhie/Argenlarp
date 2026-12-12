import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

from PIL import Image

SPEC = importlib.util.spec_from_file_location("alignment", Path(__file__).with_name("align-render-input.py"))
tool = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(tool)


class AlignmentTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        image = Image.new("RGB", (16, 8))
        for y in range(8):
            for x in range(16):
                image.putpixel((x, y), (x * 10, y * 20, 50))
        image.save(self.root / "input.png")
        self.metadata = self.root / "capture.json"
        self.metadata.write_text(json.dumps(dict(image="input.png", image_sha256=tool.sha(self.root / "input.png"), resolution=[16, 8])))
        self.recipe = self.root / "recipe.json"
        self.output = self.root / "aligned"

    def tearDown(self):
        self.temp.cleanup()

    def run_recipe(self, operations, **fields):
        self.recipe.write_text(json.dumps(dict(justification="Known test-grid geometry", operations=operations, **fields)))
        return tool.align(self.metadata, self.recipe, self.output)

    def test_explicit_crop_and_resize_keep_provenance_and_original(self):
        before = (self.root / "input.png").read_bytes()
        result = self.run_recipe([{"kind": "crop", "box": [4, 0, 12, 8]},
            {"kind": "resize", "size": [16, 16], "resampler": "nearest"}])
        with Image.open(self.output / "aligned.png") as image:
            self.assertEqual(image.getpixel((0, 0)), (40, 0, 50))
            self.assertEqual(image.size, (16, 16))
        self.assertEqual(result["valid_pixels"], 256)
        self.assertEqual((self.root / "input.png").read_bytes(), before)
        self.assertEqual(len(result["operations"]), 2)
        with self.assertRaises(FileExistsError):
            tool.align(self.metadata, self.recipe, self.output)

    def test_identity_perspective_is_exact_and_does_not_infer_scene_state(self):
        result = self.run_recipe([{"kind": "perspective", "size": [16, 8],
            "output_to_input": [1, 0, 0, 0, 1, 0, 0, 0], "resampler": "nearest"}])
        with Image.open(self.output / "aligned.png") as a, Image.open(self.root / "input.png") as b:
            self.assertEqual(a.tobytes(), b.tobytes())
        self.assertEqual(result["excluded_pixels"], 0)
        self.assertNotIn("scene", json.loads((self.output / "aligned.json").read_text()))

    def test_perspective_outside_source_creates_required_exclusion_mask(self):
        result = self.run_recipe([{"kind": "perspective", "size": [16, 8],
            "output_to_input": [1, 0, -4, 0, 1, 0, 0, 0], "resampler": "nearest"}])
        self.assertEqual(result["excluded_pixels"], 32)
        with Image.open(self.output / "valid-mask.png") as mask:
            self.assertEqual(mask.getpixel((0, 0)), 0)
            self.assertEqual(mask.getpixel((4, 0)), 255)

    def test_singular_nonfinite_and_empty_alignment_are_rejected(self):
        for matrix in [[0] * 8, [1, 0, 1000, 0, 1, 0, 0, 0], [1, 0, 0, 0, 1, 0, float("nan"), 0]]:
            with self.assertRaises(ValueError):
                self.run_recipe([{"kind": "perspective", "size": [16, 8],
                    "output_to_input": matrix, "resampler": "nearest"}])
        self.assertFalse(self.output.exists())

    def test_unrecorded_scaling_and_outside_crop_are_rejected(self):
        for operation in [{"kind": "resize", "size": [32, 16]}, {"kind": "crop", "box": [-1, 0, 8, 8]},
            {"kind": "exposure", "gain": 2}, {"kind": "resize", "size": [0, 8], "resampler": "nearest"}]:
            with self.assertRaises(ValueError):
                self.run_recipe([operation])

    def test_comparator_requires_derived_validity_mask_and_preserves_alignment(self):
        spec = importlib.util.spec_from_file_location("aligned_comparison", Path(__file__).with_name("compare-render-output.py"))
        comparator = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(comparator)
        metadata = json.loads(self.metadata.read_text())
        metadata.update(platform="test-fixture", scene="grid", camera="fixed", simulation_state="fixed",
            render_settings={}, temporal_frame=0, temporal_warmup=0, color_space="srgb", source_evidence="synthetic regression")
        self.metadata.write_text(json.dumps(metadata))
        self.run_recipe([{"kind": "perspective", "size": [16, 8],
            "output_to_input": [1, 0, -4, 0, 1, 0, 0, 0], "resampler": "nearest"}])
        aligned = self.output / "aligned.json"
        result = comparator.compare(aligned, aligned, self.root / "comparison", 0, 0)
        self.assertTrue(result["within_tolerance"])
        self.assertEqual(result["pixels_compared"], 96)
        self.assertEqual(len(result["required_alignment_masks"]), 2)
        Image.new("L", (16, 8), 255).save(self.output / "valid-mask.png")
        with self.assertRaisesRegex(ValueError, "validity mask"):
            comparator.compare(aligned, aligned, self.root / "invalid", 0, 0)
