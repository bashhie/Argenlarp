import importlib.util
from pathlib import Path
import tempfile
import unittest

SPEC = importlib.util.spec_from_file_location("capture_registration", Path(__file__).with_name("register-render-capture.py"))
tool = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(tool)


class CaptureIdentityTests(unittest.TestCase):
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
