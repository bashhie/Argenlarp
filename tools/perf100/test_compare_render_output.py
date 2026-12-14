import hashlib
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

from PIL import Image, ImageCms, PngImagePlugin

SPEC = importlib.util.spec_from_file_location("render_compare", Path(__file__).with_name("compare-render-output.py"))
tool = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(tool)


class RenderOutputTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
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

    def image_capture(self, name, image, **changes):
        pixels = [(0, 0, 0)] * 2
        metadata = self.capture(name, pixels)
        path = metadata.with_suffix(".png")
        image.save(path)
        data = json.loads(metadata.read_text())
        data.update(resolution=list(image.size), image_sha256=tool.sha(path), **changes)
        metadata.write_text(json.dumps(data))
        return metadata

    def test_structural_edges_and_histogram_metrics_find_displaced_content(self):
        a = Image.new("RGB", (16, 16))
        b = a.copy()
        for y in range(16):
            for x in range(4, 8):
                a.putpixel((x, y), (255, 255, 255))
                b.putpixel((x + 1, y), (255, 255, 255))
        result = tool.compare(self.image_capture("a", a), self.image_capture("b", b), self.output, 0, 0)
        self.assertFalse(result["within_tolerance"])
        self.assertLess(result["ssim"], 1)
        self.assertGreater(result["edge_mae"], 0)
        self.assertEqual(result["histogram_total_variation_rgb"], [0, 0, 0])
        for artifact in ["side-by-side.png", "overlay.png", "difference.png", "heatmap.png"]:
            self.assertEqual(tool.sha(self.output / artifact), result["artifacts"][artifact])

    def test_small_color_shift_reports_per_channel_and_finite_psnr(self):
        result = tool.compare(self.capture("a", [(128, 100, 50)] * 2),
            self.capture("b", [(129, 100, 50)] * 2), self.output, 0, 0)
        self.assertGreater(result["per_channel_mae"][0], 0)
        self.assertEqual(result["per_channel_mae"][1:], [0, 0])
        self.assertGreater(result["psnr_db"], 20)
        self.assertGreater(result["luminance_mae"], 0)
        self.assertGreater(result["chroma_mae"], 0)

    def test_declared_srgb_and_linear_capture_decode_independently(self):
        a = self.capture("a", [(128, 128, 128)] * 2)
        b = self.capture("b", [(55, 55, 55)] * 2, color_space="linear-unorm8")
        result = tool.compare(a, b, self.output, .002, .002)
        self.assertTrue(result["within_tolerance"])
        self.assertEqual(result["color_transforms"]["reference"]["operation"], "srgb-to-linear")
        self.assertEqual(result["color_transforms"]["candidate"]["operation"], "identity")

    def test_gamma_error_and_channel_swap_cannot_pass(self):
        for index, pixels in enumerate([[(55, 55, 55)] * 2, [(25, 100, 200)] * 2]):
            result = tool.compare(self.capture(f"a{index}", [(200, 100, 25)] * 2),
                self.capture(f"b{index}", pixels), self.root / f"out{index}", .001, .001)
            self.assertFalse(result["within_tolerance"])
            self.assertEqual(result["pixels_exceeding_tolerance"], 2)

    def test_alpha_is_linear_and_hidden_rgb_is_still_compared(self):
        a = self.image_capture("a", Image.new("RGBA", (8, 8), (128, 64, 32, 0)))
        b = self.image_capture("b", Image.new("RGBA", (8, 8), (128, 64, 32, 128)))
        result = tool.compare(a, b, self.output, 0, 0)
        self.assertFalse(result["within_tolerance"])
        self.assertAlmostEqual(result["alpha_mae"], 128 / 255)
        self.assertEqual(result["rgb_rmse"], 0)
        c = self.image_capture("c", Image.new("RGBA", (8, 8), (0, 0, 0, 0)))
        result = tool.compare(a, c, self.root / "hidden", 0, 0)
        self.assertGreater(result["rgb_rmse"], 0)

    def test_premultiplied_alpha_is_never_guessed(self):
        image = Image.new("RGBA", (2, 1), (20, 10, 5, 128))
        a = self.image_capture("a", image, alpha_mode="premultiplied")
        b = self.image_capture("b", image)
        with self.assertRaisesRegex(ValueError, "Premultiplied"):
            tool.compare(a, b, self.output, 0, 0)

    def test_sizes_aspect_and_partial_capture_metadata_are_refused(self):
        a = self.image_capture("a", Image.new("RGB", (16, 9)))
        for index, size in enumerate([(8, 9), (32, 18), (16, 8)]):
            b = self.image_capture(f"b{index}", Image.new("RGB", size))
            with self.assertRaisesRegex(ValueError, "resolution"):
                tool.compare(a, b, self.output, 0, 0)
        data = json.loads(a.read_text())
        data["resolution"] = [16, 10]
        a.write_text(json.dumps(data))
        with self.assertRaisesRegex(ValueError, "partial captures"):
            tool.load_capture(a)

    def test_corrupt_image_with_matching_hash_is_not_accepted(self):
        a = self.capture("a", [(0, 0, 0)] * 2)
        path = a.with_suffix(".png")
        path.write_bytes(b"not an image")
        data = json.loads(a.read_text())
        data["image_sha256"] = tool.sha(path)
        a.write_text(json.dumps(data))
        with self.assertRaisesRegex(ValueError, "corrupt"):
            tool.load_capture(a)

    def test_masks_reject_nonbinary_wrong_size_and_wrong_channels(self):
        a = self.capture("a", [(0, 0, 0)] * 2)
        b = self.capture("b", [(0, 0, 0)] * 2)
        for image in [Image.new("L", (2, 1), 128), Image.new("L", (1, 1), 255), Image.new("RGB", (2, 1))]:
            path = self.root / "mask.png"
            image.save(path)
            with self.assertRaises(ValueError):
                tool.compare(a, b, self.output, 0, 0, path)
        self.assertFalse(self.output.exists())

    def test_unknown_scene_can_only_produce_diagnostic_failure(self):
        a = self.capture("a", [(0, 0, 0)] * 2, scene=None)
        b = self.capture("b", [(0, 0, 0)] * 2, scene=None)
        with self.assertRaisesRegex(ValueError, "diagnostic"):
            tool.compare(a, b, self.output, 0, 0)
        result = tool.compare(a, b, self.output, 1, 1, diagnostic=True)
        self.assertFalse(result["within_tolerance"])
        self.assertFalse(result["comparison_valid_for_acceptance"])

    def test_wrong_scene_is_refused_even_in_diagnostic_mode(self):
        a = self.capture("a", [(0, 0, 0)] * 2)
        b = self.capture("b", [(0, 0, 0)] * 2, scene="different world")
        with self.assertRaisesRegex(ValueError, "scene"):
            tool.compare(a, b, self.output, 0, 0, diagnostic=True)

    def test_region_metrics_and_artifacts_keep_mask_coverage(self):
        a = self.image_capture("a", Image.new("RGB", (16, 8)))
        image = Image.new("RGB", (16, 8))
        image.paste((255, 0, 0), (8, 0, 16, 8))
        b = self.image_capture("b", image)
        regions = self.root / "regions.json"
        regions.write_text(json.dumps([{"id": "left", "box": [0, 0, 8, 8]}, {"id": "right", "box": [8, 0, 16, 8]}]))
        result = tool.compare(a, b, self.output, 0, 0, regions=regions)
        self.assertEqual(result["regions"]["left"]["rmse"], 0)
        self.assertGreater(result["regions"]["right"]["rmse"], 0)
        self.assertEqual(result["regions_sha256"], tool.sha(regions))

    def test_embedded_gamma_and_icc_are_validated(self):
        a = self.capture("a", [(128, 128, 128)] * 2)
        b = self.capture("b", [(128, 128, 128)] * 2)
        path = b.with_suffix(".png")
        info = PngImagePlugin.PngInfo()
        import struct
        info.add(b"gAMA", struct.pack(">I", 100000))
        Image.new("RGB", (2, 1), (128, 128, 128)).save(path, pnginfo=info)
        data = json.loads(b.read_text())
        data["image_sha256"] = tool.sha(path)
        b.write_text(json.dumps(data))
        with self.assertRaisesRegex(ValueError, "gamma"):
            tool.compare(a, b, self.output, 0, 0)
        profile = ImageCms.ImageCmsProfile(ImageCms.createProfile("sRGB")).tobytes()
        Image.new("RGB", (2, 1)).save(path, icc_profile=profile)
        data["image_sha256"] = tool.sha(path)
        b.write_text(json.dumps(data))
        with self.assertRaisesRegex(ValueError, "ICC-profiled"):
            tool.compare(a, b, self.output, 0, 0)
