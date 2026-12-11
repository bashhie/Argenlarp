import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location("verify_release", Path(__file__).parents[1] / "verify-release.py")
verify = importlib.util.module_from_spec(spec)
spec.loader.exec_module(verify)


class ArchivePathTests(unittest.TestCase):
    def test_windows_extraction_rejects_traversal_devices_streams_and_credentials(self):
        for name in ["/file", "C:/file", "root/../file", "root/./file", "root//file", "root/file:stream", "root/CON.txt", "root/lpt9", "root/file. ", "root/a\\file", "root/.env", "root/private.key", "root/nested.zip"]:
            with self.subTest(name=name), self.assertRaises(RuntimeError):
                verify.check_name(name)

    def test_source_modules_named_saves_and_portable_folders_with_spaces_are_valid(self):
        verify.check_name("source/launcher/src-tauri/src/saves/tests.rs")
        verify.check_name("release/bin/D3D12/distributable files.txt")


if __name__ == "__main__":
    unittest.main()
