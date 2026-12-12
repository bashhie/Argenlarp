import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
import hashlib

SPEC = importlib.util.spec_from_file_location("build_environment", Path(__file__).with_name("build-environment.py"))
build = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(build)


class IdentityTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(dir="C:/Users/Nico/AppData/Local/Temp/opencode")
        self.root = Path(self.temp.name)
        self.integration = self.root / "argenlarp-integration/f10-integration"
        self.integration.mkdir(parents=True)
        self.patch = self.integration / "original.patch"
        self.patch.write_bytes(b"exact integration patch\r\n")
        self.provenance = dict(patch=self.patch.name, patch_sha256=hashlib.sha256(self.patch.read_bytes()).hexdigest())
        self.write_provenance()

    def tearDown(self):
        self.temp.cleanup()

    def write_provenance(self):
        (self.integration / "port-provenance.json").write_text(json.dumps(self.provenance), encoding="utf-8-sig")

    def test_digest_is_derived_from_exact_patch_bytes(self):
        result = build.integration_identity(self.root)
        self.assertEqual(result["patch_sha256"], self.provenance["patch_sha256"])
        self.patch.write_bytes(b"exact integration patch\n")
        with self.assertRaisesRegex(ValueError, "SHA-256"):
            build.integration_identity(self.root)

    def test_changed_provenance_never_authorizes_another_patch(self):
        self.provenance["patch_sha256"] = "0" * 64
        self.write_provenance()
        with self.assertRaisesRegex(ValueError, "SHA-256"):
            build.integration_identity(self.root)

    def test_path_traversal_is_refused(self):
        self.provenance["patch"] = "../outside.patch"
        self.write_provenance()
        with self.assertRaisesRegex(ValueError, "relative member"):
            build.integration_identity(self.root)

    def test_missing_provenance_and_missing_patch_cannot_supply_an_identity(self):
        provenance = self.integration / "port-provenance.json"
        provenance.unlink()
        with self.assertRaises(FileNotFoundError):
            build.integration_identity(self.root)
        self.write_provenance()
        self.patch.unlink()
        with self.assertRaises(FileNotFoundError):
            build.integration_identity(self.root)

    def test_invalid_hash_values_fail_without_accepting_environment_defaults(self):
        for value in [None, 42, "", "f" * 63, "F" * 64, "g" * 64]:
            with self.subTest(value=value):
                self.provenance["patch_sha256"] = value
                self.write_provenance()
                with self.assertRaisesRegex(ValueError, "SHA-256"):
                    build.integration_identity(self.root)

    def test_windows_absolute_rooted_and_drive_relative_patch_paths_are_refused(self):
        for name in ["C:/outside.patch", "C:outside.patch", "\\outside.patch", "../outside.patch", "", None]:
            with self.subTest(name=name):
                self.provenance["patch"] = name
                self.write_provenance()
                with self.assertRaisesRegex(ValueError, "relative member"):
                    build.integration_identity(self.root)

    def test_repeated_derivation_is_identical_without_changing_patch_bytes(self):
        before = self.patch.read_bytes()
        first, second = [build.integration_identity(self.root) for _ in range(2)]
        self.assertEqual(first, second)
        self.assertEqual(self.patch.read_bytes(), before)


if __name__ == "__main__":
    unittest.main()
