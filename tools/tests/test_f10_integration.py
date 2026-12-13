"""Verify the reproducible patch against its original native source modules."""
import hashlib
import importlib.util
import json
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location("prepare_f10", ROOT / "tools/prepare-vodka-f10.py")
PREPARE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PREPARE)


class IntegrationTests(unittest.TestCase):
    def test_patch_contains_every_source_exactly_once_and_with_exact_bytes(self):
        directory = ROOT / "argenlarp-integration/f10-integration"
        patch = (directory / "argenlarp-runtime.patch").read_text(encoding="utf-8")
        record = json.loads((directory / "port-provenance.json").read_text(encoding="utf-8"))
        self.assertEqual(hashlib.sha256(patch.encode()).hexdigest(), record["patch_sha256"])
        self.assertEqual(set(record["source_files"]), set(PREPARE.MODIFIED + PREPARE.ADDED))
        for name in PREPARE.MODIFIED + PREPARE.ADDED:
            self.assertEqual(patch.count(f"diff --git a/{name} b/{name}\n"), 1, name)
        for name in PREPARE.ADDED:
            section = patch.split(f"diff --git a/{name} b/{name}\n", 1)[1].split("diff --git ", 1)[0]
            content = "".join(line[1:] for line in section.splitlines(keepends=True)
                              if line.startswith("+") and not line.startswith("+++"))
            # This is the archived V2 patch. Current painters evolve in the
            # 0.7 foundation + candidate chain, not in this historical artifact.
            self.assertEqual(hashlib.sha256(content.encode()).hexdigest(), record["source_files"][name])

    def test_current_foundation_and_candidate_patches_are_hash_bound(self):
        base = ROOT / "argenlarp-integration"
        foundation = json.loads((base / "vodka07/provenance.json").read_text())
        candidate = json.loads((base / "whiskey/provenance.json").read_text())
        for folder, name, record in [("vodka07", "runtime.patch", foundation), ("whiskey", "candidate.patch", candidate)]:
            self.assertEqual(hashlib.sha256((base / folder / name).read_bytes()).hexdigest(), record["patch_sha256"])
        self.assertEqual(candidate["foundation_patch_sha256"], foundation["patch_sha256"])
        self.assertEqual(candidate["upstream_commit"], foundation["upstream_commit"])

    def test_missing_integration_anchor_is_an_error(self):
        with self.assertRaisesRegex(AssertionError, "anchor missing"):
            PREPARE.Source("pinned source").replace("missing", "silently omitted")


if __name__ == "__main__":
    unittest.main()
