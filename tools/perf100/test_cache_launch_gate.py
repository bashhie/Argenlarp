import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

from cache_reconcile import reconcile

SPEC = importlib.util.spec_from_file_location("cache_gate", Path(__file__).with_name("cache-launch-gate.py"))
tool = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(tool)


class CacheLaunchGateTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.seed, self.arm = self.root / "seed", self.root / "arm"
        self.seed.mkdir()
        (self.seed / "file").write_bytes(b"preserved bytes")
        reconcile(self.seed, self.arm, self.root / "accepted", repair=True)
        self.result = self.root / "accepted/result.json"

    def gate(self):
        return tool.gate(self.result, self.seed, self.arm, self.root / "gate")

    def test_unchanged_hashed_cache_is_accepted_without_rehashing_contents(self):
        self.assertEqual(self.gate()["status"], "TESTED")

    def test_external_journal_is_published_with_exact_hash_and_complete_inventory(self):
        from cache_inventory import hash_stable
        journal = self.root / "journal"
        evidence = self.root / "gate"
        result = tool.gate(self.result, self.seed, self.arm, evidence, journal)
        self.assertEqual(result["status"], "TESTED")
        self.assertEqual((journal / "inventory.sqlite3").read_bytes(),
                         (evidence / "inventory.sqlite3").read_bytes())
        self.assertEqual(hash_stable(evidence / "inventory.sqlite3")[0], result["journal_sha256"])

    def test_external_journal_cannot_modify_the_seed_or_disposable_arm(self):
        for journal in [self.seed / "journal", self.arm / "journal"]:
            evidence = self.root / ("gate-seed" if journal.parent == self.seed else "gate-arm")
            with self.assertRaisesRegex(ValueError, "overlap"):
                tool.gate(self.result, self.seed, self.arm, evidence, journal)
            self.assertFalse(journal.exists())

    def test_external_journal_cannot_overlap_evidence(self):
        with self.assertRaisesRegex(ValueError, "must not overlap"):
            tool.gate(self.result, self.seed, self.arm, self.root / "gate", self.root / "gate/journal")

    def test_mutated_or_added_members_prevent_launch(self):
        (self.arm / "added").write_bytes(b"unexpected cache writer")
        with self.assertRaisesRegex(ValueError, "changed after acceptance"):
            self.gate()
        self.assertEqual(json.loads((self.root / "gate/result.json").read_text())["status"], "BLOCKED")

    def test_forged_status_and_modified_manifests_do_not_open_gate(self):
        (self.root / "accepted/files.jsonl").write_text("{}\n")
        with self.assertRaisesRegex(ValueError, "evidence changed"):
            self.gate()

    def test_changed_journal_cannot_substitute_fresh_metadata_for_verified_metadata(self):
        import sqlite3
        connection = sqlite3.connect(self.root / "accepted/inventory.sqlite3")
        connection.execute("DELETE FROM entries WHERE inventory='source-after'")
        connection.commit()
        connection.close()
        with self.assertRaisesRegex(ValueError, "evidence changed: inventory.sqlite3"):
            self.gate()

    def test_wrong_seed_and_missing_reconciliation_fields_are_rejected(self):
        record = json.loads(self.result.read_text())
        del record["final_identity_mismatches"]
        self.result.write_text(json.dumps(record))
        with self.assertRaisesRegex(ValueError, "reconciliation field"):
            self.gate()
