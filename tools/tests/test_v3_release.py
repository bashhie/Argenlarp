"""Integrity regression tests for V3 evidence and archive handling."""
import importlib.util
import io
import json
from pathlib import Path
import subprocess
import struct
import tempfile
import unittest
from unittest.mock import patch
import zipfile
import uuid

ROOT = Path(__file__).resolve().parents[2]


def load(name):
    spec = importlib.util.spec_from_file_location(name, ROOT / "tools" / (name + ".py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class V3ReleaseTests(unittest.TestCase):
    def test_python_workflow_paths_are_repository_relative_and_optional_inputs_stay_missing(self):
        paths = load("drive-paths")
        with tempfile.TemporaryDirectory(prefix="ArgenLARP spaces ") as tmp:
            repository = Path(tmp) / "source Córdoba 漢字"
            repository.mkdir()
            missing = paths.resolve("optional output", repository)
            self.assertEqual(missing, repository / "optional output")
            self.assertFalse(missing.exists())
            if __import__("os").name == "nt":
                for value in ["C:relative", "\\relative"]:
                    with self.assertRaisesRegex(ValueError, "ambiguous"):
                        paths.resolve(value, repository)
                for drive in ["R", "S"]:
                    with self.assertRaisesRegex(ValueError, "physical C: or D:"):
                        paths.resolve(drive + ":/cache", repository)

    def test_obsolete_drive_scans_cover_binary_unicode_and_escaped_paths(self):
        drives = load("drive-paths")
        for drive in ["R", "S", "r", "s"]:
            for path in [drive + ":/cache", drive + ":\\cache", drive + ":\\\\cache"]:
                for encoding in ["utf-8", "utf-16le", "utf-16be"]:
                    for name in ["runtime/argenlarp.exe", "reports/build.json", "docs/build.md"]:
                        with self.assertRaisesRegex(ValueError, "Unsupported drive"):
                            drives.check_payload(name, path.encode(encoding))
        self.assertEqual(drives.check_payload("config/settings.ini", b"C:/data D:/cache"), [])
        irrelevant = drives.check_payload("runtime/vendor.dll", b"MZ\x9f" + b"R:/" + b"\x04\x90")
        self.assertEqual(irrelevant[0]["classification"], "Irrelevant occurrence")
        incidental = drives.check_payload("argenlarp-launcher.exe", b"MZ\x9f" + b"s:// [];javascript")
        self.assertEqual(incidental[0]["classification"], "Irrelevant occurrence")
        with self.assertRaisesRegex(ValueError, "Unsupported drive"):
            drives.check_payload("runtime/vendor.dll", b"MZ\x9f" + b"R:/" + "Córdoba/cache".encode())

    @unittest.skipUnless(__import__("os").name == "nt", "PowerShell Windows resolver")
    def test_windows_resolver_uses_repository_root_spaces_and_rejects_aliases(self):
        resolver = ROOT / "tools/windows-paths.ps1"
        command = ". '" + str(resolver).replace("'", "''") + "'; " + r"""
            $root='D:\ArgenLARP source Córdoba 漢字'
            $actual=Resolve-ArgenLARPPath 'output with spaces' $root
            if($actual -ne ($root+'\output with spaces')){throw 'Wrong relative resolution'}
            foreach($drive in @('R','S','E')){
                $rejected=$false
                try{Resolve-ArgenLARPPath ($drive+':\cache') $root}catch{$rejected=$true}
                if(-not $rejected){throw 'Alias accepted'}
            }
            foreach($path in @('C:relative','\relative')){
                $rejected=$false
                try{Resolve-ArgenLARPPath $path $root}catch{$rejected=$true}
                if(-not $rejected){throw 'Ambiguous path accepted'}
            }
            $env:CARGO_HOME='R:\cargo'
            $rejected=$false
            try{Assert-ArgenLARPBuildEnvironment}catch{$rejected=$true}
            if(-not $rejected){throw 'Alias environment accepted'}
        """
        result = subprocess.run(["powershell", "-NoProfile", "-Command", command], capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_public_symbols_bind_to_executable_guid_and_age(self):
        symbols = load("export-public-symbols")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            image = bytearray(1024)
            struct.pack_into("<I", image, 60, 64)
            struct.pack_into("<H", image, 70, 1)
            struct.pack_into("<H", image, 84, 240)
            struct.pack_into("<II", image, 88 + 112 + 48, 512, 28)
            struct.pack_into("<IIII", image, 328 + 8, 512, 512, 512, 512)
            struct.pack_into("<IIII", image, 524, 2, 24, 600, 600)
            identifier = uuid.UUID("12345678-1234-5678-1234-567812345678")
            image[600:620] = b"RSDS" + identifier.bytes_le
            struct.pack_into("<I", image, 620, 1)
            executable = root / "fixture.exe"
            executable.write_bytes(image)
            self.assertEqual(symbols.codeview(executable), dict(guid=str(identifier).upper(), age=1))
            pdb = root / "fixture.pdb"
            pdb.write_bytes(b"original preserved symbols")
            text = b"PdbStream:\n  Age: 1\n  Guid: '{12345678-1234-5678-1234-567812345678}'\nPublicsStream:\n  Kind:            S_PUB32\n"
            with patch.object(symbols.subprocess, "check_output", return_value=text):
                report = symbols.export(Path("llvm-pdbutil"), executable, pdb, root / "public.yaml")
                self.assertEqual(report["symbols"], 1)
                executable.write_bytes(image[:620] + struct.pack("<I", 2) + image[624:])
                with self.assertRaisesRegex(ValueError, "age differ"):
                    symbols.export(Path("llvm-pdbutil"), executable, pdb, root / "mismatch.yaml")

    def test_private_paths_rejected_in_all_payload_encodings_and_binary_types(self):
        privacy = load("release-privacy")
        profile = "C:" + "/Users/" + "release-builder"
        spellings = [profile + "/private/evidence", (profile + "/private/evidence").replace("/", "\\"),
            (profile + "/private/evidence").replace("/", "\\\\")]
        with patch.object(privacy.Path, "home", return_value=Path(profile)):
            for name in ["docs/validation.md", "reports/build.json", "runtime/argenlarp.exe", "argenlarp.pdb"]:
                for spelling in spellings:
                    for encoding in ["utf-8", "utf-16le", "utf-16be"]:
                        with self.subTest(name=name, encoding=encoding, spelling=spelling):
                            with self.assertRaisesRegex(ValueError, "Private builder path"):
                                privacy.check_payload(name, spelling.encode(encoding))

    def test_privacy_checks_preserve_public_runtime_paths_and_explicit_fixtures(self):
        privacy = load("release-privacy")
        for value in ["C:/Windows/System32", "C:/Program Files/ArgenLARP", "%LOCALAPPDATA%/ArgenLARP",
                      "<validation-root>/historical-evidence", "https://github.com/bashhie/Argenlarp", "https://users/example/log", "/home/*|/usr/*"]:
            privacy.check_payload("docs/build.md", value.encode())
        privacy.check_payload("source/product/tools/measure/tests/fixture.py", b"C:/Users/Alice/fixture")
        with self.assertRaisesRegex(ValueError, "Private user"):
            privacy.check_payload("reports/validation.json", b"C:/Users/Alice/private")
        with self.assertRaisesRegex(ValueError, "Private builder"):
            privacy.check_payload("reports/validation.json", b"D:/builder/private/report", ["D:/builder"])

    def test_independent_verifier_rejects_private_document_before_extraction(self):
        verifier = load("verify-v3")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            archive = root / "private.zip"
            with zipfile.ZipFile(archive, "x") as z:
                z.writestr("ArgenLARP/source/product/docs/validation.md", str(Path.home()).replace("\\", "/") + "/private-evidence")
            with self.assertRaisesRegex(ValueError, "Private builder path"):
                verifier.verify(archive, root / "extracted", True)
            self.assertFalse((root / "extracted/ArgenLARP").exists())

    def test_independent_verifier_rejects_special_and_linked_entries(self):
        verifier = load("verify-v3")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for mode in [0o120777, 0o010644]:
                archive = root / (str(mode) + ".zip")
                with zipfile.ZipFile(archive, "x") as z:
                    entry = zipfile.ZipInfo("ArgenLARP/link")
                    entry.create_system = 3
                    entry.external_attr = mode << 16
                    z.writestr(entry, b"outside")
                with self.assertRaisesRegex(ValueError, "Invalid member"):
                    verifier.verify(archive, root / str(mode), False)

    def test_packaged_source_has_no_private_builder_locations(self):
        privacy = load("release-privacy")
        release = load("package-release")
        for path in release.source_paths():
            name = path.relative_to(ROOT).as_posix()
            with self.subTest(path=name):
                privacy.check_payload("source/product/" + name, path.read_bytes(), [str(ROOT.parent)])

    def test_privacy_scan_rejects_credentials_in_metadata(self):
        privacy = load("release-privacy")
        samples = [b"ghp_" + b"A" * 36, b"-----BEGIN " + b"OPENSSH PRIVATE KEY-----",
            b"https://builder:" + b"secret@example.invalid/package"]
        for sample in samples:
            with self.assertRaisesRegex(ValueError, "Credential material"):
                privacy.check_payload("reports/build.json", sample)

    def test_candidate_source_comparison_rejects_missing_and_changed_files(self):
        verifier = load("verify-v3")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            repo = root / "repo"
            repo.mkdir()
            subprocess.run(["git", "init", "--quiet", str(repo)], check=True)
            (repo / "document.md").write_text("candidate evidence\n")
            subprocess.run(["git", "add", "document.md"], cwd=repo, check=True)
            subprocess.run(["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid", "commit", "--quiet", "-m", "fixture"], cwd=repo, check=True)
            source = root / "source"
            source.mkdir()
            with self.assertRaisesRegex(ValueError, "incomplete"):
                verifier.verify_product_source(source, repo, "HEAD")
            (source / "document.md").write_text("candidate evidence\n")
            self.assertEqual(verifier.verify_product_source(source, repo, "HEAD"), 1)
            (source / "document.md").write_text("changed evidence\n")
            with self.assertRaisesRegex(ValueError, "differs"):
                verifier.verify_product_source(source, repo, "HEAD")

    def test_source_comparison_preserves_raw_crlf_snapshot_identity(self):
        verifier = load("verify-v3")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            subprocess.run(["git", "init", "--quiet", str(root)], check=True)
            subprocess.run(["git", "config", "core.autocrlf", "false"], cwd=root, check=True)
            (root / "build.toml").write_bytes(b"[build]\r\nportable = true\r\n")
            subprocess.run(["git", "add", "build.toml"], cwd=root, check=True)
            subprocess.run(["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid", "commit", "--quiet", "-m", "raw snapshot"], cwd=root, check=True)
            subprocess.run(["git", "config", "core.autocrlf", "true"], cwd=root, check=True)
            source = root / "extracted"
            source.mkdir()
            (source / "build.toml").write_bytes((root / "build.toml").read_bytes())
            self.assertEqual(verifier.verify_product_source(source, root, "HEAD"), 1)

    def test_pipeline_evidence_separates_generic_checks_from_actual_cache_hits(self):
        benchmark = load("v3-benchmark")
        generic = "timing wall_ms=250 shader_worker_ms=80 pipeline_worker_ms=100\nprepared 10/10 shaders (10 cached, 0 newly translated, 8 pipelines, 0 skipped)"
        row = benchmark.parse_log(generic)
        self.assertEqual(row["pipeline_count"], 8)
        self.assertNotIn("pipeline_hits", row)
        self.assertNotIn("dxil_validation_ms", row)
        runtime = generic + "\nruntime_pso created=0 restored=3\nroot_reuse hits=4 misses=1 root_worker_us=50 pso_worker_us=70\nreads=3 in 1.5 ms create_with_blob=compute 3 in 9.1 ms; graphics 0 in 0.0 ms written=0"
        row = benchmark.parse_log(runtime)
        self.assertEqual((row["pipeline_hits"], row["pipeline_misses"]), (3, 0))
        self.assertEqual(row["runtime_pso_restoration_ms"], 9.1)
        self.assertEqual(row["pipeline_cache_read_ms"], 1.5)
        self.assertEqual((row["root_hits"], row["root_misses"]), (4, 1))
        incremental = generic + "\nruntime_pso created=0 restored=0 reused=3\nruntime_pso_timing cache_read_us=125 publication_us=0 create_us=0 restore_us=0 published=0"
        row = benchmark.parse_log(incremental)
        self.assertEqual(row["pipeline_hits"], 0, "No driver PSO was restored")
        self.assertEqual(row["pipeline_reused_without_creation"], 3)
        self.assertEqual(row["pipeline_cache_read_ms"], 0.125)

    def test_partial_preparation_cannot_certify_a_complete_workload(self):
        benchmark = load("v3-benchmark")
        for text in ["prepared 9/10 shaders (0 cached, 9 newly translated, 8 pipelines, 1 skipped)",
                     "Shader preparation: 2 pipeline checks failed.\nprepared 10/10 shaders (10 cached, 0 newly translated, 8 pipelines, 0 skipped)"]:
            self.assertEqual(benchmark.parse_log(text)["status"], "PARTIALLY IMPLEMENTED")

    def test_independent_verifier_rejects_traversal_before_extraction(self):
        verifier = load("verify-v3")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            archive = root / "unsafe.zip"
            with zipfile.ZipFile(archive, "x") as z:
                z.writestr("ArgenLARP/../../escaped.txt", b"must not escape")
            with self.assertRaisesRegex(RuntimeError, "traversal"):
                verifier.verify(archive, root / "extracted", False)
            self.assertFalse((root / "escaped.txt").exists())

    def test_independent_verifier_rejects_duplicate_case_insensitive_paths(self):
        verifier = load("verify-v3")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            archive = root / "duplicate.zip"
            with zipfile.ZipFile(archive, "x") as z:
                z.writestr("ArgenLARP/a.txt", b"one")
                z.writestr("ArgenLARP/A.txt", b"two")
            with self.assertRaisesRegex(ValueError, "Duplicate"):
                verifier.verify(archive, root / "extracted", False)

    def test_pair_validation_never_promotes_incomplete_gameplay(self):
        release = load("functional-release")
        manifest = dict(runtime_sha256="a", renderer_patch_sha256="c")
        build = dict(launcher_sha256="b")
        validation = dict(status="PARTIALLY IMPLEMENTED", runtime_sha256="a", launcher_sha256="b", renderer_patch_sha256="c")
        with self.assertRaisesRegex(ValueError, "Incomplete gameplay"):
            release.validate_pair(validation, manifest, build)
        release.validate_pair(validation, manifest, build, True)
        self.assertEqual(validation["status"], "PARTIALLY IMPLEMENTED")


if __name__ == "__main__":
    unittest.main()
