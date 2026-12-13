"""Regression checks for the release build barrier and source payload."""
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("package_release", Path(__file__).parents[1] / "package-release.py")
package = importlib.util.module_from_spec(spec)
spec.loader.exec_module(package)


class ReleasePackagingTests(unittest.TestCase):
    def test_build_source_inputs_are_copied_byte_for_byte(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "argenlarp-integration/f10-integration/argenlarp-runtime.patch"
            source.parent.mkdir(parents=True)
            source.write_bytes(b"diff --git a/app b/app\n+ArgenLARP F10\n")
            target = root / "output.patch"
            with patch.object(package, "ROOT", root):
                package.copy_source_file(source, target)
            self.assertEqual(target.read_bytes(), source.read_bytes())

    def test_source_manifest_covers_generated_upstream_provenance(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            source = root / "upstream/vodka/LICENSE"
            source.parent.mkdir(parents=True)
            source.write_text("GPL test fixture", encoding="utf-8")
            stage = root / "stage"
            stage.mkdir()
            with patch.object(package, "ROOT", root), patch.object(package, "source_paths", return_value=[source]), patch.object(package.subprocess, "check_output", return_value="test-commit\n"):
                folder, manifest = package.make_source(stage)
            actual = {p.relative_to(folder).as_posix() for p in folder.rglob("*") if p.is_file()}
            self.assertEqual(actual - {"SOURCE-MANIFEST.json"}, set(manifest))
            for name, digest in manifest.items():
                self.assertEqual(package.sha256(folder / name), digest)

    def test_source_selection_retains_build_inputs_and_excludes_private_outputs(self):
        paths = {p.relative_to(package.ROOT).as_posix() for p in package.source_paths()}
        for required in ["Cargo.lock", "launcher/pnpm-lock.yaml", "launcher/src/fonts/archivo-latin.woff2", "LICENSE", "tools/package-release.py", "tools/functional-release.py"]:
            self.assertIn(required, paths)
        for forbidden in ["target/release/larp.exe", "launcher/node_modules/a.js", "notes.log", ".env", "launcher-config.json", "private.key"]:
            self.assertFalse(package.relative_safe(forbidden), forbidden)


if __name__ == "__main__":
    unittest.main()
