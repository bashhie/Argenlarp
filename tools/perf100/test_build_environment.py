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


if __name__ == "__main__":
    unittest.main()
