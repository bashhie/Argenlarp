"""Packaging guards only. These tests do not certify runtime/gameplay behavior."""
import argparse
import importlib.util
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

SPEC = importlib.util.spec_from_file_location("vodka_native", Path(__file__).parents[1] / "vodka-native.py")
MODULE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MODULE)


class VodkaPackagingGuards(unittest.TestCase):
    def test_blocked_gameplay_requires_explicit_delivery_and_exact_pair(self):
        runtime = Path("runtime")
        launcher = Path("argenlarp-launcher.exe")
        manifest = {"runtime_sha256": "runtime-hash", "integration_patch_sha256": "patch-hash"}
        gate = {"status": "BLOCKED", "reason": "No final-revision in-game observation", **manifest,
                "launcher_sha256": "launcher-hash"}
        with patch.object(MODULE, "sha", side_effect=lambda p: "launcher-hash" if p == launcher else "runtime-hash"):
            with self.assertRaisesRegex(AssertionError, "explicitly delivered"):
                MODULE.validate_gameplay(gate, runtime, launcher, manifest)
            MODULE.validate_gameplay(gate, runtime, launcher, manifest, True)
            gate["runtime_sha256"] = "historical-runtime"
            with self.assertRaises(AssertionError):
                MODULE.validate_gameplay(gate, runtime, launcher, manifest, True)

    def test_explicit_unverified_delivery_cannot_certify_partial_gameplay(self):
        gate = {"status": "VERIFIED IN GAME", "runtime_sha256": "hash", "launcher_sha256": "hash",
                "integration_patch_sha256": "patch", "process_image_path": "runtime/argenlarp.exe"}
        manifest = {"runtime_sha256": "hash", "integration_patch_sha256": "patch"}
        with patch.object(MODULE, "sha", return_value="hash"):
            with self.assertRaisesRegex(AssertionError, "process_image_verified"):
                MODULE.validate_gameplay(gate, Path("runtime"), Path("launcher"), manifest, True)

    def test_historical_or_partial_gameplay_cannot_create_archives(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            runtime = root / "runtime"
            runtime.mkdir()
            (runtime / "runtime-manifest.json").write_text("{}", encoding="utf-8")
            gate = root / "gameplay.json"
            gate.write_text(json.dumps({"status": "TESTED"}), encoding="utf-8")
            args = argparse.Namespace(runtime=runtime, launcher=root / "launcher.exe", gameplay=gate, output=root / "output")
            with patch.object(MODULE, "pristine", return_value={}):
                with self.assertRaisesRegex(AssertionError, "Gameplay validation must pass"):
                    MODULE.package(args)
            self.assertFalse(args.output.exists())

    def test_outputs_cannot_overwrite_source_tree(self):
        with self.assertRaisesRegex(AssertionError, "outside"):
            MODULE.external(MODULE.ROOT / "dist/new-release")

    def test_zip_crc_and_ambiguous_paths_are_checked(self):
        import zipfile
        with tempfile.TemporaryDirectory() as directory:
            file = Path(directory) / "bad.zip"
            with zipfile.ZipFile(file, "w") as archive:
                archive.writestr("ArgenLARP/runtime/argenlarp.exe", "fixture metadata, not executable")
                archive.writestr("argenlarp/RUNTIME/ARGENLARP.EXE", "ambiguous case")
            with self.assertRaisesRegex(AssertionError, "Duplicate"):
                MODULE.validate_zip(file)

    def test_staging_rejects_official_or_legacy_runtime_without_derived_build(self):
        for legacy in ("vodka.exe", "larp.exe"):
            with self.subTest(legacy=legacy), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                payload = root / "payload"
                payload.mkdir()
                (payload / legacy).write_bytes(b"not an accepted gameplay runtime")
                output = root / "output"
                args = argparse.Namespace(payload=payload, worktree=root / "derived", output=output)
                with patch.object(MODULE, "pristine", return_value={}), patch.object(MODULE, "derived", return_value={}):
                    with self.assertRaises(FileNotFoundError):
                        MODULE.stage(args)
                self.assertFalse(output.exists())


if __name__ == "__main__":
    unittest.main()
