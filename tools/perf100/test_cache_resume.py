import json
from pathlib import Path
import sqlite3
import tempfile
import unittest
from unittest.mock import patch

from cache_inventory import hash_stable
import cache_reconcile as tool


class SealedResumeTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.seed, self.arm = self.root / "seed", self.root / "arm"
        self.seed.mkdir()
        (self.seed / "file").write_bytes(b"immutable bytes")
        tool.reconcile(self.seed, self.arm, self.root / "accepted", repair=True)
        self.journal = self.root / "accepted/inventory.sqlite3"

    def resume(self, **options):
        return tool.reconcile(self.seed, self.arm, self.root / "resumed", resume_from=self.journal, **options)

    def test_sealed_rows_reuse_bytes_only_with_fresh_identity(self):
        with patch.object(tool, "hash_stable", wraps=tool.hash_stable) as digest:
            result = self.resume()
        self.assertEqual(result["status"], "TESTED")
        self.assertEqual(result["resumed_identities"], 1)
        self.assertFalse(any(call.args[0] == self.seed / "file" for call in digest.call_args_list))
        self.assertFalse(any(call.args[0] == self.arm / "file" for call in digest.call_args_list))

    def test_interrupted_unsealed_journal_cannot_supply_hashes(self):
        (self.root / "accepted/result.json").rename(self.root / "accepted/result-interrupted.json")
        with self.assertRaisesRegex(ValueError, "not sealed"):
            self.resume()

    def test_modified_journal_cannot_forge_reused_hashes(self):
        connection = sqlite3.connect(self.journal)
        connection.execute("UPDATE verified SET sha256=?", ("0" * 64,))
        connection.commit()
        connection.close()
        with self.assertRaisesRegex(ValueError, "sealed SHA-256"):
            self.resume()

    def test_manifest_modification_is_rejected(self):
        (self.root / "accepted/files.jsonl").write_text("{}\n")
        with self.assertRaisesRegex(ValueError, "Resume evidence"):
            self.resume()

    def test_seal_cannot_claim_an_incomplete_verified_count(self):
        result_path = self.root / "accepted/result.json"
        result = json.loads(result_path.read_text())
        result["files"] += 1
        result_path.write_text(json.dumps(result))
        with self.assertRaisesRegex(ValueError, "verified count"):
            self.resume()

    def test_other_disposable_arm_reuses_source_hash_but_hashes_its_own_bytes(self):
        other = self.root / "other-arm"
        other.mkdir()
        (other / "file").write_bytes(b"different bytes")
        result = tool.reconcile(self.seed, other, self.root / "other-evidence", resume_from=self.journal)
        self.assertEqual(result["status"], "BLOCKED")
        self.assertEqual(result["resumed_identities"], 1)
        row = json.loads((self.root / "other-evidence/discrepancies.jsonl").read_text())
        self.assertEqual(row["classification"], "HASH_MISMATCH")

    def test_changed_source_cannot_reuse_an_old_digest(self):
        (self.seed / "file").write_bytes(b"different bytes")
        with patch.object(tool, "hash_stable", wraps=tool.hash_stable) as digest:
            result = self.resume()
        self.assertEqual(result["resumed_identities"], 0)
        self.assertEqual(result["status"], "BLOCKED")
        self.assertTrue(any(call.args[0] == self.seed / "file" for call in digest.call_args_list))

    def test_seed_identity_is_explicitly_bound(self):
        other = self.root / "other-seed"
        other.mkdir()
        (other / "file").write_bytes(b"immutable bytes")
        with self.assertRaisesRegex(ValueError, "another immutable seed"):
            tool.reconcile(other, self.arm, self.root / "other-evidence", resume_from=self.journal)

    def test_inconsistent_row_is_rejected_even_if_journal_hash_is_updated(self):
        connection = sqlite3.connect(self.journal)
        connection.execute("UPDATE verified SET sha256=?", ("0" * 64,))
        connection.commit()
        connection.close()
        result_path = self.root / "accepted/result.json"
        result = json.loads(result_path.read_text())
        result["journal_sha256"] = hash_stable(self.journal)[0]
        result_path.write_text(json.dumps(result))
        with self.assertRaisesRegex(ValueError, "inconsistent verified row"):
            self.resume()
