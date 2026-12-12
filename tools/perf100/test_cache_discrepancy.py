import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

from cache_inventory import database, inventory

SPEC = importlib.util.spec_from_file_location("cache_report", Path(__file__).with_name("report-cache-discrepancy.py"))
tool = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(tool)


class DiscrepancyReportTests(unittest.TestCase):
    def test_interrupted_source_enumeration_cannot_make_all_destination_files_appear_missing(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            seed = root / "seed"
            seed.mkdir()
            (seed / "file").write_bytes(b"source")
            db = root / "inventory.sqlite3"
            connection = database(db)
            inventory(connection, "source-before", seed)
            connection.close()
            with self.assertRaisesRegex(ValueError, "Both source and destination"):
                tool.report(db, root / "report")
            self.assertFalse((root / "report").exists())

    def test_missing_extensionless_pipeline_blobs_are_identified_without_inventing_hashes(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            seed, arm = root / "seed", root / "arm"
            (seed / "pipelines/blobs/00").mkdir(parents=True)
            arm.mkdir()
            (seed / "pipelines/blobs/00/abcdef").write_bytes(b"blob")
            (seed / "history.bin").write_bytes(b"history")
            (arm / "history.bin").write_bytes(b"hi")
            db = root / "inventory.sqlite3"
            connection = database(db)
            inventory(connection, "source-before", seed)
            inventory(connection, "destination-before", arm)
            connection.close()
            result = tool.report(db, root / "report")
            self.assertEqual(result["missing"], 1)
            self.assertEqual(result["size_mismatches"], 1)
            self.assertEqual(result["missing_families"], {"pipelines/blobs": 1})
            self.assertEqual(result["missing_extensions"], {"extensionless": 1})
            rows = list(map(json.loads, (root / "report/missing-and-size-mismatches.jsonl").read_text().splitlines()))
            self.assertIsNone(rows[0]["source_hash"])
            self.assertEqual(result["status"], "PARTIALLY IMPLEMENTED")
            with self.assertRaises(FileExistsError):
                tool.report(db, root / "report")
