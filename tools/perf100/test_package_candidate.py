import hashlib
import importlib.util
import json
from pathlib import Path
import re
import tempfile
import unittest
import zipfile
from types import SimpleNamespace

SPEC = importlib.util.spec_from_file_location("package_candidate", Path(__file__).with_name("package-candidate.py"))
package = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(package)


class CandidateArchiveTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.output = self.root / "package extraction with spaces"
        self.archive = self.root / "fixture.zip"
        self.payload = b"synthetic ArgenLARP validation fixture, not an executable"

    def tearDown(self):
        self.temp.cleanup()

    def write_archive(self, name="ArgenLARP/README.md", data=None, mode=None):
        data = self.payload if data is None else data
        info = zipfile.ZipInfo(name, date_time=(2026, 12, 12, 0, 0, 0))
        if mode is not None:
            info.create_system = 3
            info.external_attr = mode << 16
        with zipfile.ZipFile(self.archive, "w") as archive:
            archive.writestr(info, data)
        return hashlib.sha256(data).hexdigest()

    def test_fresh_release_extract_matches_its_full_member_hash_manifest(self):
        digest = self.write_archive()
        result = package.verify_archive(self.archive, self.output, "ArgenLARP", {"README.md": digest})
        self.assertEqual(result["status"], "TESTED")
        self.assertEqual(result["members"], 1)
        self.assertEqual((self.output / "ArgenLARP/README.md").read_bytes(), self.payload)

    def test_source_stage_reads_provenance_instead_of_treating_hashes_as_metadata(self):
        folder = self.root / "ARGENLARP-SOURCE"
        folder.mkdir()
        hashes = {"README.md": hashlib.sha256(self.payload).hexdigest()}
        manifest = {"product": "ArgenLARP", "sourceCommit": "1" * 40,
            "files": hashes, "fileSizes": {"README.md": len(self.payload)}}
        (folder / "SOURCE-MANIFEST.json").write_text(json.dumps(manifest), encoding="utf-8")
        module = SimpleNamespace(make_source=lambda stage: (folder, hashes))
        actual_folder, actual = package.stage_source_manifest(module, self.root)
        self.assertEqual(actual_folder, folder)
        self.assertEqual(actual, manifest)
        self.assertEqual(actual["files"]["README.md"], hashes["README.md"])
        module.make_source = lambda stage: (folder, {"unlisted": "0" * 64})
        with self.assertRaisesRegex(ValueError, "inventory differs"):
            package.stage_source_manifest(module, self.root)

    def test_canonical_path_manifest_duplicates_and_corrupt_members_fail(self):
        for index, name in enumerate(["../outside", "ArgenLARP/CON.txt", "ArgenLARP/name.", "ArgenLARP/a\\b", "Other/README.md"]):
            with self.subTest(name=name):
                self.write_archive(name)
                with self.assertRaises(ValueError):
                    package.verify_archive(self.archive, self.root / f"extract {index}", "ArgenLARP",
                        {name.removeprefix("ArgenLARP/"): hashlib.sha256(self.payload).hexdigest()})
        self.write_archive(data=self.payload)
        with self.assertRaisesRegex(ValueError, "hash mismatch"):
            package.verify_archive(self.archive, self.root / "bad hash", "ArgenLARP", {"README.md": "0" * 64})
        digest = hashlib.sha256(self.payload).hexdigest()
        package.verify_archive(self.archive, self.root / "retained", "ArgenLARP", {"README.md": digest})
        with self.assertRaises(FileExistsError):
            package.verify_archive(self.archive, self.root / "retained", "ArgenLARP", {"README.md": digest})

    def test_symlinks_and_unlisted_game_or_cache_files_are_refused(self):
        self.write_archive("ArgenLARP/runtime/argenlarp.exe", mode=0o120777)
        with self.assertRaisesRegex(ValueError, "linked"):
            package.verify_archive(self.archive, self.root / "symlink", "ArgenLARP", {"runtime/argenlarp.exe": hashlib.sha256(self.payload).hexdigest()})
        self.write_archive("ArgenLARP/cache/shader.bin")
        with self.assertRaisesRegex(ValueError, "inventory or hash"):
            package.verify_archive(self.archive, self.root / "unlisted", "ArgenLARP", {})

    def test_release_destination_cannot_replace_existing_or_source_tree(self):
        with self.assertRaises(FileExistsError):
            package.new_output(self.root)
        with self.assertRaisesRegex(ValueError, "outside"):
            package.new_output(package.ROOT / "release-output")

    def test_runtime_source_manifest_paths_refuse_traversal_before_extraction(self):
        self.write_archive("ArgenLARP/../outside")
        with self.assertRaises(ValueError):
            package.verify_archive(self.archive, self.root / "traversal", "ArgenLARP", {})
        self.assertFalse((self.root / "outside").exists())

    def test_product_and_launcher_source_identity_must_match_exact_committed_tree(self):
        source = (package.ROOT / "tools/perf100/build-matched-launcher.ps1").read_text(encoding="utf-8")
        session = (package.ROOT / "tools/perf100/launcher-session.mjs").read_text(encoding="utf-8")
        self.assertIn("launcher_source_tree", source)
        self.assertIsNone(re.search(r"\b[A-Z]:[\\/](?:Users|ArgenLARP-builds)[\\/]", session, re.IGNORECASE))


if __name__ == "__main__":
    unittest.main()
