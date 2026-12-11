import csv
from pathlib import Path
import tempfile
import unittest

from analyze import TRANSFER_CLASSES, memory_budget_summary, transfer_summary


def batch(begin=100, end=200, route="copy_queue"):
    row = {"submission": 1, "route": route, "begin_qpc": begin, "end_qpc": end}
    for direction in ("input", "output"):
        for category in TRANSFER_CLASSES:
            row[f"{direction}_{category}_copies"] = 0
            row[f"{direction}_{category}_bytes"] = 0
    row.update(input_fed_heap_copies=2, input_fed_heap_bytes=128,
               output_fed_heap_copies=1, output_fed_heap_bytes=64)
    return row


class TransferTests(unittest.TestCase):
    def summarize(self, *rows, begin=50, end=1000):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory)
            with (path / "transfers.csv").open("w", newline="") as stream:
                writer = csv.DictWriter(stream, fieldnames=list(rows[0]))
                writer.writeheader()
                writer.writerows(rows)
            return transfer_summary(path, begin, end, 1000)

    def test_overwritten_bytes_and_two_upload_routes_remain_separate(self):
        result = self.summarize(batch(), batch(250, 350, "graphics_scatter"))
        self.assertEqual(set(result["routes"]), {"copy_queue", "graphics_scatter"})
        copies = result["routes"]["copy_queue"]
        self.assertEqual(copies["totals"]["input_fed_heap_bytes"], 128)
        self.assertEqual(copies["totals"]["output_fed_heap_bytes"], 64)
        self.assertEqual(copies["host_preparation_ms_sum"], 100)
        self.assertNotIn("gpu_ms", copies)

    def test_crossing_batches_are_excluded_without_inventing_byte_rates(self):
        result = self.summarize(batch(40, 60), batch(100, 200), batch(900, 1100))
        self.assertEqual(result["boundary_batches_excluded"], 2)
        self.assertEqual(result["routes"]["copy_queue"]["batches"], 1)
        self.assertEqual(result["routes"]["copy_queue"]["totals"]["output_fed_heap_bytes"], 64)

    def test_planner_may_split_a_write_into_more_operations(self):
        row = batch()
        row.update(input_fed_heap_copies=2, input_fed_heap_bytes=128,
                   output_fed_heap_copies=3, output_fed_heap_bytes=100)
        self.assertEqual(self.summarize(row)["routes"]["copy_queue"]["totals"]["output_fed_heap_copies"], 3)

    def test_invalid_capture_cannot_become_transfer_evidence(self):
        for changed in ({"end_qpc": 1}, {"route": "unknown"},
                        {"input_fed_heap_bytes": -1}, {"output_fed_heap_bytes": 129},
                        {"output_fed_heap_copies": 0}):
            with self.subTest(changed=changed), self.assertRaises(ValueError):
                self.summarize(batch() | changed)

    def test_an_old_capture_keeps_missing_transfer_measurements_unknown(self):
        with tempfile.TemporaryDirectory() as directory:
            self.assertIsNone(transfer_summary(Path(directory), 1, 2, 1000))

    def test_budget_pressure_uses_each_samples_own_budget(self):
        rows = [dict(local_used_bytes="700", local_budget_bytes="800"),
                dict(local_used_bytes="750", local_budget_bytes="600"),
                dict(local_used_bytes="720", local_budget_bytes="900")]
        result = memory_budget_summary(rows)
        local = result["local"]
        self.assertEqual(local["budget_min_bytes"], 600)
        self.assertEqual(local["budget_max_bytes"], 900)
        self.assertEqual(local["usage_peak_bytes"], 750)
        self.assertEqual(local["samples_over_contemporaneous_budget"], 1)
        self.assertEqual(local["max_over_budget_bytes"], 150)
        self.assertIsNone(result["nonlocal"]["usage_peak_bytes"])
        self.assertEqual(result["nonlocal"]["coverage"], 0)


if __name__ == "__main__":
    unittest.main()
