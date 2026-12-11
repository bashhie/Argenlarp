import csv
import importlib.util
from pathlib import Path
import tempfile
import unittest

SPEC = importlib.util.spec_from_file_location("stage_analysis", Path(__file__).with_name("analyze.py"))
analysis = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(analysis)


def write_rows(root, name, rows):
    with (root / name).open("w", newline="") as stream:
        writer = csv.DictWriter(stream, fieldnames=list(rows[0]))
        writer.writeheader()
        writer.writerows(rows)


class StageTests(unittest.TestCase):
    def test_mid_window_cpu_counter_reset_cannot_be_hidden_by_later_growth(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            write_rows(root, "cpu-stages.csv", [
                {"qpc": qpc, "stage": "Steps", "work_ticks_total": ticks, "segments_total": 1}
                for qpc, ticks in [(110, 100), (120, 20), (190, 180)]])
            with self.assertRaisesRegex(ValueError, "backwards"):
                analysis.stage_summary(root, 100, 200, 1000)

    def test_nearest_calibration_retains_large_timestamp_precision_and_queue_frequency(self):
        large = 1_797_021_933_000_000_000
        rows = [{"queue": 0, "gpu_ticks": large, "qpc_ticks": 1000, "gpu_frequency": 1_000_000},
                {"queue": 0, "gpu_ticks": large + 1_000_000, "qpc_ticks": 2000, "gpu_frequency": 1_000_000},
                {"queue": 1, "gpu_ticks": large, "qpc_ticks": 1000, "gpu_frequency": 10_000_000}]
        clock = analysis.QueueClock(rows, 1000)
        self.assertEqual(clock.interval(0, large + 1, large + 2), (1000.001, 1000.002, 1_000_000))
        self.assertEqual(clock.interval(1, large, large + 1_000_000), (1000., 1100., 10_000_000))
        self.assertEqual(clock.reference(0, large + 800_000)[1], 2000)
        self.assertEqual(clock.reference(0, large - 1)[1], 1000)
        self.assertEqual(clock.reference(0, large + 2_000_000)[1], 2000)
        with self.assertRaisesRegex(ValueError, "Reversed"):
            clock.interval(0, large + 1, large)

    def test_cpu_stage_summary_retains_parallel_work_without_calling_it_wall_time(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            write_rows(root, "cpu-stages.csv", [
                {"qpc": qpc, "stage": "Steps", "work_ticks_total": ticks, "segments_total": segments}
                for qpc, ticks, segments in [(90, 0, 0), (110, 20, 2), (190, 180, 8), (210, 300, 10)]])
            report = analysis.stage_summary(root, 100, 200, 1000)
            stage = report["cpu"]["stages"][0]
            self.assertEqual(stage["exclusive_elapsed_ms"], 160)
            self.assertEqual(stage["sampled_window_ms"], 80)
            self.assertEqual(stage["segments"], 6)
            self.assertIn("not frame wall time", report["cpu"]["note"])

    def test_gpu_stage_summary_separates_overlapping_queues_and_clips_edges(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            write_rows(root, "clocks.csv", [{"queue": queue, "gpu_ticks": 1000, "qpc_ticks": 1000, "gpu_frequency": 1000}
                                          for queue in (0, 1)])
            write_rows(root, "gpu-stages.csv", [
                {"queue": 0, "submission": 1, "start_gpu": 990, "end_gpu": 1030,
                 "invalid_intervals": 0, "draws_ticks": 10, "compute_ticks": 0, "rt_build_ticks": 30},
                {"queue": 1, "submission": 2, "start_gpu": 1000, "end_gpu": 1020,
                 "invalid_intervals": 0, "draws_ticks": 0, "compute_ticks": 20, "rt_build_ticks": 0}])
            report = analysis.stage_summary(root, 1000, 1020, 1000)["gpu"]
            self.assertEqual(report["queue_stage_ms"]["0"], {"draws": 5., "compute": 0., "rt_build": 15.})
            self.assertEqual(report["queue_stage_ms"]["1"]["compute"], 20.)
            self.assertIn("Never sum", report["note"])

    def test_malformed_stage_totals_and_missing_clocks_cannot_produce_gpu_costs(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            clock = {"queue": 0, "gpu_ticks": 1000, "qpc_ticks": 1000, "gpu_frequency": 1000}
            write_rows(root, "clocks.csv", [clock])
            row = {"queue": 0, "submission": 1, "start_gpu": 1000, "end_gpu": 1020,
                   "invalid_intervals": 0, "compute_ticks": 21}
            write_rows(root, "gpu-stages.csv", [row])
            with self.assertRaisesRegex(ValueError, "partition"):
                analysis.stage_summary(root, 1000, 1020, 1000)
            write_rows(root, "gpu-stages.csv", [row | {"compute_ticks": 20, "invalid_intervals": 1}])
            with self.assertRaisesRegex(ValueError, "reversed"):
                analysis.stage_summary(root, 1000, 1020, 1000)
            write_rows(root, "clocks.csv", [clock | {"gpu_frequency": 0}])
            self.assertEqual(analysis.stage_summary(root, 1000, 1020, 1000)["gpu"]["queue_stage_ms"], {})


if __name__ == "__main__":
    unittest.main()
