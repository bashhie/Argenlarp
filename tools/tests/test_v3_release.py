"""Integrity regression tests for V3 evidence and archive handling."""
import importlib.util
import io
import json
from pathlib import Path
import tempfile
import unittest
import zipfile

ROOT = Path(__file__).resolve().parents[2]


def load(name):
    spec = importlib.util.spec_from_file_location(name, ROOT / "tools" / (name + ".py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class V3ReleaseTests(unittest.TestCase):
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
