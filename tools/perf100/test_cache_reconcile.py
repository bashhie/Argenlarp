import json
import os
from pathlib import Path
import sqlite3
import sys
import tempfile
import threading
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).parent))
import cache_inventory as inv
import cache_reconcile as tool


class CacheReconciliationTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.seed, self.arm = self.root / "seed", self.root / "arm"
        self.seed.mkdir()
        self.arm.mkdir()

    def run_copy(self, name="evidence", **kwargs):
        return tool.reconcile(self.seed, self.arm, self.root / name, **kwargs)

    def test_truncated_missing_zero_length_unicode_and_empty_directories(self):
        (self.seed / "nested").mkdir()
        (self.seed / "empty-directory").mkdir()
        (self.seed / "nested/á🦆").write_bytes(b"whole source")
        (self.seed / "zero").touch()
        (self.seed / "partial").write_bytes(b"complete")
        (self.arm / "partial").write_bytes(b"part")
        before = inv.hash_stable(self.seed / "partial")[0]
        result = self.run_copy(repair=True, preserve_incomplete=True)
        self.assertEqual(result["status"], "TESTED")
        self.assertEqual(result["files"], 3)
        self.assertEqual(result["preserved_incomplete"], 1)
        self.assertEqual((self.root / "evidence/incomplete/partial").read_bytes(), b"part")
        self.assertTrue((self.arm / "empty-directory").is_dir())
        self.assertEqual(inv.hash_stable(self.seed / "partial")[0], before)
        rows = [json.loads(row) for row in (self.root / "evidence/discrepancies.jsonl").read_text().splitlines()]
        self.assertEqual([row["path"] for row in rows], sorted(row["path"] for row in rows))
        self.assertTrue(all(row["final_disposition"] == "VERIFIED_IDENTICAL" for row in rows))

    def test_read_only_comparison_keeps_every_discrepancy(self):
        for name in ["missing", "size", "hash", "same"]:
            (self.seed / name).write_bytes(b"abcd")
        (self.arm / "size").write_bytes(b"a")
        (self.arm / "hash").write_bytes(b"efgh")
        (self.arm / "same").write_bytes(b"abcd")
        result = self.run_copy()
        self.assertEqual(result["status"], "BLOCKED")
        rows = {row["path"]: row for row in map(json.loads, (self.root / "evidence/discrepancies.jsonl").read_text().splitlines())}
        self.assertEqual({name: row["classification"] for name, row in rows.items()},
                         dict(missing="MISSING", size="SIZE_MISMATCH", hash="HASH_MISMATCH", same="VERIFIED_IDENTICAL"))
        self.assertTrue(all(row["source_hash"] for row in rows.values()))
        self.assertFalse((self.arm / "missing").exists())

    def test_source_hash_reuse_is_independent_of_destination_identity(self):
        (self.seed / "file").write_bytes(b"aaaa")
        self.run_copy(repair=True)
        (self.arm / "file").write_bytes(b"bbbb")
        with patch.object(tool, "hash_stable", wraps=tool.hash_stable) as digest:
            result = self.run_copy("second", resume_from=self.root / "evidence/inventory.sqlite3")
        self.assertEqual(result["status"], "BLOCKED")
        self.assertFalse(any(call.args[0] == self.seed / "file" for call in digest.call_args_list))
        self.assertTrue(any(call.args[0] == self.arm / "file" for call in digest.call_args_list))

    def test_published_digest_is_verified_before_reporting_success(self):
        (self.seed / "file").write_bytes(b"source")
        original = tool.hash_stable
        def corrupt_published_hash(path, expected=None):
            result = original(path, expected)
            return ("0" * 64, result[1]) if path == self.arm / "file" else result
        with patch.object(tool, "hash_stable", side_effect=corrupt_published_hash):
            result = self.run_copy(repair=True)
        self.assertEqual(result["status"], "BLOCKED")
        self.assertEqual(result["verified"], 0)

    def test_primary_copy_wrapper_uses_complete_reconciliation_without_exclusions(self):
        import subprocess
        source = Path(__file__).with_name("clone-cache-arm.ps1")
        completed = subprocess.run(["powershell.exe", "-NoProfile", "-File", str(source),
            "-Seed", str(self.seed), "-Destination", str(self.root / "new-arm"),
            "-EvidenceDirectory", str(self.root / "copy-evidence")], capture_output=True, text=True)
        # Empty seeds must be refused by the same real wrapper used for cloning.
        self.assertNotEqual(completed.returncode, 0)
        self.assertTrue((self.root / "copy-evidence/copy.log").is_file())
        self.assertFalse((self.root / "copy-evidence/copy-result.json").exists())

    def test_primary_copy_wrapper_copies_legacy_and_scoped_pipeline_entries(self):
        import subprocess
        for relative in ["pipelines/blobs/00/entry", "pipelines/blobs-windows-current/00/entry"]:
            path = self.seed / relative
            path.parent.mkdir(parents=True)
            path.write_bytes(relative.encode())
        source = Path(__file__).with_name("clone-cache-arm.ps1")
        completed = subprocess.run(["powershell.exe", "-NoProfile", "-File", str(source),
            "-Seed", str(self.seed), "-Destination", str(self.root / "new-arm"),
            "-EvidenceDirectory", str(self.root / "copy-evidence")], capture_output=True, text=True)
        self.assertEqual(completed.returncode, 0, completed.stdout + completed.stderr)
        result = json.loads((self.root / "copy-evidence/copy-result.json").read_text(encoding="utf-8-sig"))
        self.assertEqual(result["status"], "TESTED")
        self.assertEqual(result["files"], 2)

    def test_external_metadata_journal_is_published_and_hash_verified(self):
        (self.seed / "file").write_bytes(b"source")
        result = self.run_copy(repair=True, journal_directory=self.root / "journal")
        self.assertEqual(result["status"], "TESTED")
        self.assertEqual(inv.hash_stable(self.root / "evidence/inventory.sqlite3")[0], result["journal_sha256"])
        self.assertEqual((self.root / "journal/inventory.sqlite3").read_bytes(), (self.root / "evidence/inventory.sqlite3").read_bytes())

    def test_reuse_is_bound_to_exact_source_and_destination_identity(self):
        (self.seed / "file").write_bytes(b"aaaa")
        self.run_copy(repair=True)
        prior = self.root / "evidence/inventory.sqlite3"
        with patch.object(tool, "hash_stable", wraps=tool.hash_stable) as digest:
            result = self.run_copy("second", resume_from=prior)
            self.assertEqual(result["status"], "TESTED")
            self.assertFalse(any(call.args[0] in [self.seed / "file", self.arm / "file"] for call in digest.call_args_list))
        previous_mtime = (self.arm / "file").stat().st_mtime_ns
        (self.arm / "file").write_bytes(b"bbbb")
        os.utime(self.arm / "file", ns=(previous_mtime, previous_mtime))
        result = self.run_copy("third", resume_from=prior)
        self.assertEqual(result["status"], "BLOCKED")

    def test_write_failure_does_not_publish_partial_or_touch_seed(self):
        (self.seed / "file").write_bytes(b"source")
        with patch.object(tool.os, "fsync", side_effect=OSError(28, "disk full")):
            result = self.run_copy(repair=True)
        self.assertEqual(result["status"], "BLOCKED")
        self.assertFalse((self.arm / "file").exists())
        self.assertEqual((self.seed / "file").read_bytes(), b"source")
        row = json.loads((self.root / "evidence/discrepancies.jsonl").read_text())
        self.assertEqual(row["classification"], "WRITE_ERROR")
        self.assertEqual(row["error_code"], 28)
        self.assertEqual(len(list((self.root / "evidence/partials").glob("*.partial"))), 1)
        self.assertEqual(self.run_copy("resumed", repair=True)["status"], "TESTED")

    def test_long_paths_retain_file_identity_and_content(self):
        deep = Path(*(["long-directory-name"] * 15))
        (self.seed / deep).mkdir(parents=True)
        (self.seed / deep / "entry").write_bytes(b"long path")
        result = self.run_copy(repair=True)
        self.assertEqual(result["status"], "TESTED")
        self.assertGreater(result["source-before"]["long_paths"], 0)

    def test_case_collision_is_rejected_even_on_case_sensitive_filesystems(self):
        (self.seed / "Á").write_bytes(b"one name")
        (self.seed / "A\u0301").write_bytes(b"normalization collision")
        with self.assertRaisesRegex(ValueError, "Inventory errors"):
            self.run_copy()
        row = json.loads((self.root / "evidence/inventory-errors.jsonl").read_text())
        self.assertEqual(row["classification"], "DUPLICATE_OR_COLLISION")

    def test_hardlinked_destination_is_not_disposable(self):
        (self.seed / "file").write_bytes(b"immutable source")
        os.link(self.seed / "file", self.arm / "file")
        result = self.run_copy()
        self.assertEqual(result["status"], "BLOCKED")
        row = json.loads((self.root / "evidence/discrepancies.jsonl").read_text())
        self.assertEqual(row["classification"], "PATH_ERROR")
        self.assertIn("hard link", row["error"])

    def test_unexpected_destination_file_has_explicit_disposition(self):
        (self.seed / "file").write_bytes(b"source")
        (self.arm / "file").write_bytes(b"source")
        (self.arm / "unexpected").write_bytes(b"preserved")
        result = self.run_copy()
        self.assertEqual(result["status"], "BLOCKED")
        rows = list(map(json.loads, (self.root / "evidence/discrepancies.jsonl").read_text().splitlines()))
        self.assertEqual(rows[-1]["path"], "unexpected")
        self.assertFalse(rows[-1]["source_exists"])
        self.assertEqual(rows[-1]["final_disposition"], "DUPLICATE_OR_COLLISION")

    @unittest.skipUnless(os.name == "nt", "Windows hidden/system attribute traversal")
    def test_hidden_system_files_are_included_in_full_integrity_verification(self):
        import ctypes
        path = self.seed / "hidden"
        path.write_bytes(b"hidden source")
        self.assertTrue(ctypes.windll.kernel32.SetFileAttributesW(str(path), 2 | 4))
        self.addCleanup(lambda: ctypes.windll.kernel32.SetFileAttributesW(str(path), 32))
        result = self.run_copy(repair=True)
        self.assertEqual(result["status"], "TESTED")
        self.assertEqual(result["source-before"]["hidden"], 1)
        self.assertEqual(result["source-before"]["system"], 1)
        self.assertEqual((self.arm / "hidden").read_bytes(), b"hidden source")

    def test_symlinks_or_junctions_cannot_escape_inventory(self):
        (self.seed / "file").write_bytes(b"source")
        if os.name == "nt":
            import subprocess
            linked = self.seed / "linked"
            subprocess.run(["cmd", "/c", "mklink", "/J", str(linked), str(self.arm)], check=True, capture_output=True)
            self.addCleanup(linked.rmdir)
        else:
            (self.seed / "linked").symlink_to(self.arm, target_is_directory=True)
        with self.assertRaisesRegex(ValueError, "Inventory errors"):
            self.run_copy(repair=True)

    def test_changed_source_is_rejected_even_when_size_is_unchanged(self):
        (self.seed / "file").write_bytes(b"aaaa")
        original = tool.hash_stable
        def change_after_digest(path, expected=None):
            result = original(path, expected)
            if path == self.seed / "file":
                path.write_bytes(b"bbbb")
            return result
        with patch.object(tool, "hash_stable", side_effect=change_after_digest):
            result = self.run_copy(repair=True)
        self.assertEqual(result["status"], "BLOCKED")
        self.assertGreater(result["source_changed_entries"], 0)
        self.assertFalse((self.arm / "file").exists())

    def test_inventory_errors_cannot_pass_as_missing_or_empty_paths(self):
        (self.seed / "file").write_bytes(b"source")
        original = inv.os.scandir
        def denied(path):
            if Path(path) == self.seed:
                raise PermissionError(13, "denied")
            return original(path)
        with patch.object(inv.os, "scandir", side_effect=denied):
            with self.assertRaisesRegex(ValueError, "Inventory errors"):
                self.run_copy()
        connection = sqlite3.connect(self.root / "evidence/inventory.sqlite3")
        self.assertEqual(connection.execute("SELECT classification FROM errors").fetchone()[0], "ACCESS_DENIED")
        connection.close()

    def test_additional_partial_files_are_never_silently_excluded(self):
        (self.seed / "file").write_bytes(b"source")
        (self.arm / "file.partial-abandoned").write_bytes(b"partial")
        with self.assertRaisesRegex(ValueError, "additional entries"):
            self.run_copy(repair=True)
        self.assertTrue((self.arm / "file.partial-abandoned").exists())

    def test_retry_is_bounded_and_preserves_error_code(self):
        (self.seed / "file").write_bytes(b"source")
        with patch.object(tool, "hash_stable", side_effect=PermissionError(32, "sharing violation")), patch.object(tool.time, "sleep"):
            row = tool.process_file(self.seed, self.arm, self.root / "evidence", "file",
                inv.metadata(self.seed / "file"), None, True, False, 2)
        self.assertEqual(row["retry_count"], 2)
        self.assertEqual(row["error_code"], 32)
        self.assertEqual(row["classification"], "ACCESS_DENIED")

    def test_inventory_only_is_never_an_acceptance_pass(self):
        (self.seed / "file").write_bytes(b"source")
        (self.arm / "file").write_bytes(b"source")
        self.assertEqual(self.run_copy(inventory_only=True)["status"], "BLOCKED")

    def test_cancellation_preserves_seed_and_never_publishes_partial(self):
        (self.seed / "file").write_bytes(b"source")
        cancelled = threading.Event()
        cancelled.set()
        row = tool.process_file(self.seed, self.arm, self.root / "evidence", "file",
            inv.metadata(self.seed / "file"), None, True, False, 2, cancellation=cancelled)
        self.assertEqual(row["error_code"], "CANCELLED")
        self.assertFalse((self.arm / "file").exists())
        self.assertEqual((self.seed / "file").read_bytes(), b"source")

    def test_file_directory_collisions_cannot_be_repaired_implicitly(self):
        (self.seed / "entry").write_bytes(b"source")
        (self.arm / "entry").mkdir()
        with self.assertRaisesRegex(ValueError, "collisions"):
            self.run_copy(repair=True)

    def test_removed_entries_are_included_in_change_detection(self):
        connection = inv.database(self.root / "inventory.sqlite3")
        (self.seed / "file").write_bytes(b"source")
        inv.inventory(connection, "before", self.seed)
        (self.seed / "file").unlink()
        inv.inventory(connection, "after", self.seed)
        self.assertEqual(inv.changed(connection, "before", "after"), 1)
        connection.close()
