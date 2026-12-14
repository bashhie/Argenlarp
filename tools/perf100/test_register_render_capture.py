import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from PIL import Image, PngImagePlugin

SPEC = importlib.util.spec_from_file_location("capture_registration", Path(__file__).with_name("register-render-capture.py"))
tool = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(tool)


class CaptureIdentityTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.image = self.root / "frame.png"
        Image.new("RGB", (8, 8), (100, 50, 20)).save(self.image)
        self.runtime = self.root / "runtime"
        self.runtime.mkdir()
        (self.runtime / "argenlarp.exe").write_bytes(b"synthetic runtime identity fixture")
        self.launcher = self.root / "argenlarp-launcher.exe"
        self.launcher.write_bytes(b"synthetic launcher identity fixture")
        self.identity = {"commit": "1" * 40, "tree": "2" * 40}
        self.manifest = self.runtime / "runtime-manifest.json"
        self.record = self.root / "build.json"
        self.settings = self.root / "settings.ini"
        self.settings.write_text("[picture]\nframe_generation=off\nresolution=8x8\n")
        self.session = self.root / "session.json"
        self.output = self.root / "frame.json"
        self.manifest.write_text(json.dumps(dict(runtime_executable="argenlarp.exe", source_commit=self.identity["commit"],
            source_tree=self.identity["tree"], runtime_sha256=tool.sha(self.runtime / "argenlarp.exe"))))
        self.record.write_text(json.dumps(dict(status="TESTED", runtime_source_commit=self.identity["commit"],
            runtime_source_tree=self.identity["tree"], launcher_source_commit=self.identity["commit"],
            launcher_source_tree=self.identity["tree"], runtime_sha256=tool.sha(self.runtime / "argenlarp.exe"),
            runtime_manifest_sha256=tool.sha(self.manifest), launcher_sha256=tool.sha(self.launcher))))
        self.session.write_text(json.dumps(dict(launcher_pid=10, runtime_pid=20, runtime_parent_pid=10,
            observed_runtime_image=str(self.runtime / "argenlarp.exe"), launch_preview_sha256="3" * 64)))
        self.context = dict(hardware="synthetic regression fixture", os="test", driver="test", cache_state="test",
            capture_method="test fixture", color_space="srgb")

    def tearDown(self):
        self.temp.cleanup()

    def register(self):
        with patch.object(tool, "source_identity", return_value=self.identity):
            return tool.register(self.image, self.manifest, self.launcher, self.record, self.root, self.root,
                self.settings, self.session, self.output, self.context)

    def change(self, path, **changes):
        data = json.loads(path.read_text())
        data.update(changes)
        path.write_text(json.dumps(data))

    def test_bound_frame_keeps_unknown_scene_and_never_certifies_gameplay(self):
        result = self.register()
        self.assertEqual(result["image_sha256"], tool.sha(self.image))
        self.assertEqual(result["candidate_identity"]["runtime_sha256"], tool.sha(self.runtime / "argenlarp.exe"))
        self.assertFalse(result["comparison_ready"])
        self.assertIsNone(result["scene"])
        self.assertEqual(result["gameplay_status"], "BLOCKED")

    def test_wrong_launcher_build_or_runtime_bytes_cannot_register(self):
        self.change(self.record, runtime_source_commit="4" * 40)
        with self.assertRaisesRegex(ValueError, "Launcher build record"):
            self.register()
        self.assertFalse(self.output.exists())
        (self.runtime / "argenlarp.exe").write_bytes(b"changed runtime")
        with self.assertRaisesRegex(ValueError, "executable differs"):
            self.register()

    def test_direct_runtime_and_wrong_process_image_are_rejected(self):
        self.change(self.session, runtime_parent_pid=999)
        with self.assertRaisesRegex(ValueError, "direct child"):
            self.register()
        self.change(self.session, runtime_parent_pid=10, observed_runtime_image=str(self.launcher))
        with self.assertRaisesRegex(ValueError, "runtime image"):
            self.register()

    def test_downsampled_embedded_capture_is_ineligible(self):
        info = PngImagePlugin.PngInfo()
        info.add_text("ArgenLARP-Capture", json.dumps(dict(source_commit=self.identity["commit"], sampling_step=2)))
        Image.new("RGB", (8, 8)).save(self.image, pnginfo=info)
        with self.assertRaisesRegex(ValueError, "full rendered resolution"):
            self.register()

    def test_unknown_color_and_missing_hardware_context_are_rejected(self):
        self.context["color_space"] = "unknown"
        with self.assertRaisesRegex(ValueError, "color space"):
            self.register()
        self.context["color_space"] = "srgb"
        del self.context["driver"]
        with self.assertRaisesRegex(ValueError, "driver"):
            self.register()

    def test_native_settings_use_final_picture_value_and_require_explicit_fg_off(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "settings.ini"
            path.write_text("\ufeff[picture]\nframe_generation=2x\nframe_generation=off ; native run\nresolution=1920x1080\n[untested]\nframe_generation=on\n", encoding="utf-8")
            self.assertEqual(tool.native_settings(path)["frame_generation"], "off")
            for text in ["[picture]\nresolution=1920x1080\n", "[picture]\nframe_generation=2x\n", "[other]\nframe_generation=off\n"]:
                path.write_text(text)
                with self.assertRaisesRegex(ValueError, "Frame Generation"):
                    tool.native_settings(path)

    def test_registration_preserves_existing_capture_metadata_before_reading_inputs(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "frame.json"
            path.write_text("retained evidence")
            with self.assertRaises(FileExistsError):
                tool.register(*([path] * 9), {})
            self.assertEqual(path.read_text(), "retained evidence")
