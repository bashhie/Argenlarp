import importlib.util
import csv
import json
from contextlib import contextmanager
from pathlib import Path
import tempfile
import unittest

SPEC = importlib.util.spec_from_file_location("native_performance_analysis", Path(__file__).with_name("analyze.py"))
analysis = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(analysis)


@contextmanager
def capture_fixture():
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        metadata = {"schema": "argenlarp-native-perf@1", "qpc_frequency": 1000,
                    "process_id": 42, "render_size_source": "upscaler_dispatch_per_present",
                    "normal_shutdown": True, "dropped_records": 0, "gpu_timestamps": False}
        (root / "capture.json").write_text(json.dumps(metadata))
        frames = [{"source_id": i + 1, "origin_token": i + 1, "begin_qpc": 1000 + i * 10,
                   "end_qpc": 1005 + i * 10, "rendered": 1, "generated_each": 0,
                   "xess_presenting": 0, "prepare_us_total": i * 100, "render_ambiguous": 0,
                   "output_width": 1920, "output_height": 1080, "render_width": 1120, "render_height": 624}
                  for i in range(102)]
        events = [{"ProcessID": 42, "SwapChainAddress": "A", "TimeInQPC": r["begin_qpc"] + 2,
                   "FrameType": "Application"} for r in frames]
        for name, rows in (("frames.csv", frames), ("external.csv", events)):
            with (root / name).open("w", newline="") as stream:
                writer = csv.DictWriter(stream, fieldnames=list(rows[0]))
                writer.writeheader()
                writer.writerows(rows)
        for name in ("memory.csv", "gpu-spans.csv", "clocks.csv"):
            (root / name).write_text("qpc\n")
        workload = {"process_id": 42, "qpc_frequency": 1000, "scene_start_qpc": 1000,
                    "runtime_sha256": "a" * 64, "runtime_sha256_after": "a" * 64,
                    "settings_sha256_before": "b" * 64, "settings_sha256_after": "b" * 64,
                     "save_sha256": "c" * 64, "route_id": "test-only-fixture", "scenario": "interior",
                     "runtime_environment_sha256": "d" * 64,
                    "frame_generation_disabled": True, "presentmon_exit_code": 0,
                    "focus_lost": False, "runtime_exited_during_capture": False,
                    "settings_changed_during_capture": False,
                    "gameplay_observed": True, "visual_correctness_observed": True}
        yield root, metadata, workload


class AnalysisTests(unittest.TestCase):
    def test_window_retains_the_complete_slow_frame_crossing_its_end(self):
        rows = [{"begin_qpc": at} for at in (0, 10, 20, 30, 200)]
        frames = analysis.frame_window(rows, 5, 100)
        self.assertEqual([f["begin_qpc"] for f in frames], [0, 10, 20, 30, 200])
        result = analysis.summarize([b["begin_qpc"] - a["begin_qpc"] for a, b in zip(frames, frames[1:])])
        self.assertEqual(result["frame_ms_max"], 170)
        self.assertEqual(result["over_16_667_ms"], 1)

    def test_partial_capture_cannot_hide_a_missing_tail_or_warmup_edge(self):
        rows = [{"begin_qpc": at} for at in (10, 20, 30)]
        for begin, end in ((0, 30), (10, 40)):
            with self.assertRaisesRegex(ValueError, "bracket"):
                analysis.frame_window(rows, begin, end)
        with self.assertRaisesRegex(ValueError, "strictly"):
            analysis.frame_window([{"begin_qpc": 10}, {"begin_qpc": 10}], 10, 20)

    def test_identity_and_dispatch_observation_are_required_for_an_engine_result(self):
        with capture_fixture() as (root, metadata, workload):
            valid = analysis.analyze(root, root / "external.csv", workload, 0, 1)
            self.assertEqual(valid["status"], "TESTED")
            self.assertEqual(valid["independent_correlation"]["matched"], 101)
            for key, invalid, reason in (("qpc_frequency", 2000, "frequencies"),
                                         ("runtime_environment_sha256", None, "environment identity"),
                                         ("runtime_sha256_after", "d" * 64, "Runtime identity")):
                changed = workload | {key: invalid}
                report = analysis.analyze(root, root / "external.csv", changed, 0, 1)
                self.assertEqual(report["status"], "BLOCKED")
                self.assertTrue(any(reason in r for r in report["reasons"]))
            metadata["process_id"] = 99
            (root / "capture.json").write_text(json.dumps(metadata))
            report = analysis.analyze(root, root / "external.csv", workload, 0, 1)
            self.assertTrue(any("identity" in r for r in report["reasons"]))
            metadata["process_id"] = 42
            metadata.pop("render_size_source")
            (root / "capture.json").write_text(json.dumps(metadata))
            report = analysis.analyze(root, root / "external.csv", workload, 0, 1)
            self.assertTrue(any("dispatches" in r for r in report["reasons"]))

    def test_external_baseline_never_establishes_native_frame_acceptance(self):
        with capture_fixture() as (root, _, workload):
            report = analysis.external_summary(root / "external.csv", workload | {"scene_start_qpc": 1002}, 0, 1)
            self.assertEqual(report["external_present_intervals"]["average_fps"], 100)
            self.assertFalse(report["independent_source_frame_verification"])
            self.assertFalse(report["meets_timing_target_in_this_run"])

    def test_presented_plane_token_identifies_record_ahead_frames(self):
        with capture_fixture() as (root, metadata, workload):
            metadata.update(present_token_source="title_plane", render_size_source="upscaler_dispatch_by_submitted_list")
            (root / "capture.json").write_text(json.dumps(metadata))
            frames = analysis.read_csv(root / "frames.csv")
            for row in frames:
                row["title_token"] = row["source_id"]
                row["origin_token"] = "999"  # CPU origin may be ahead of the presented frame
            def save_frames():
                with (root / "frames.csv").open("w", newline="") as stream:
                    writer = csv.DictWriter(stream, fieldnames=list(frames[0]))
                    writer.writeheader()
                    writer.writerows(frames)
            save_frames()
            report = analysis.analyze(root, root / "external.csv", workload, 0, 1)
            self.assertEqual(report["presented_token_column"], "title_token")
            self.assertEqual(report["status"], "TESTED")
            frames[50]["title_token"] = frames[49]["title_token"]
            save_frames()
            report = analysis.analyze(root, root / "external.csv", workload, 0, 1)
            self.assertTrue(any("tokens" in r for r in report["reasons"]))
            self.assertFalse(report["meets_timing_target_in_this_run"])
            frames[50]["title_token"] = "0"
            save_frames()
            report = analysis.analyze(root, root / "external.csv", workload, 0, 1)
            self.assertTrue(any("token was not observed" in r for r in report["reasons"]))

    def test_transient_settings_changes_and_user_input_invalidate_fixed_camera_runs(self):
        valid = {"focus_lost": False, "runtime_exited_during_capture": False,
                 "settings_changed_during_capture": False, "input_policy": "fixed-camera",
                 "external_input_observed": False}
        self.assertEqual(analysis.capture_conditions(valid), [])
        for key in ("focus_lost", "runtime_exited_during_capture", "settings_changed_during_capture", "external_input_observed"):
            self.assertTrue(analysis.capture_conditions(valid | {key: True}))
        self.assertTrue(analysis.capture_conditions({}))

    def test_lows_use_slowest_duration_tail_and_counts_keep_long_frames(self):
        result = analysis.summarize([10.] * 999 + [100.])
        self.assertAlmostEqual(result["average_fps"], 1_000_000 / 10090)
        self.assertAlmostEqual(result["one_percent_low_fps"], 1000 / 19)
        self.assertEqual(result["point_one_percent_low_fps"], 10)
        self.assertEqual(result["frame_ms_p99"], 10)
        self.assertEqual(result["frame_ms_max"], 100)
        self.assertEqual(result["over_16_667_ms"], 1)

    def test_invalid_intervals_cannot_produce_an_fps_result(self):
        for sample in ([], [0.], [-1.], [float("nan")], [float("inf")]):
            with self.assertRaises(ValueError):
                analysis.summarize(sample)

    def test_duplicate_presents_cannot_count_as_extra_native_frames(self):
        frames = [{"begin_qpc": "100", "end_qpc": "200"}]
        events = [{"ProcessID": "42", "SwapChainAddress": "A", "TimeInQPC": str(at), "FrameType": "Application"}
                  for at in (125, 150)]
        result = analysis.correlate(frames, events, 42)
        self.assertEqual(result["matched"], 0)
        self.assertEqual(result["ambiguous_source_frames"], 1)
        self.assertEqual(result["unmatched_external_presents"], 2)

    def test_generated_frames_are_identified_and_other_processes_are_excluded(self):
        frames = [{"begin_qpc": "100", "end_qpc": "200"}]
        events = [
            {"ProcessID": "42", "SwapChainAddress": "A", "TimeInQPC": "150", "FrameType": "Repeated"},
            {"ProcessID": "99", "SwapChainAddress": "B", "TimeInQPC": "150", "FrameType": "Application"},
        ]
        result = analysis.correlate(frames, events, 42)
        self.assertEqual(result["matched"], 1)
        self.assertFalse(result["all_external_frames_application"])
        self.assertEqual(result["swap_chain_count"], 1)

    def test_mixed_swap_chains_require_explicit_selection(self):
        events = [{"ProcessID": "42", "SwapChainAddress": chain, "TimeInQPC": "150", "FrameType": "Application"}
                  for chain in ("A", "B")]
        with self.assertRaisesRegex(ValueError, "exactly one"):
            analysis.correlate([], events, 42)

    def test_presentmon_cpu_start_is_not_the_present_timestamp(self):
        with self.assertRaisesRegex(ValueError, "TimeInQPC"):
            analysis.correlate([], [{"ProcessID": "42", "SwapChainAddress": "A", "CPUStartQPC": "1"}], 42)

    def test_gpu_overlap_is_counted_once_in_union(self):
        self.assertEqual(analysis.union_length([(1, 5), (2, 3), (4, 6), (8, 9)]), 6)
        self.assertEqual(analysis.union_length([]), 0)

    def test_missing_external_gpu_timing_remains_unknown(self):
        result = analysis.external_timing([{"MsGPUBusy": "NA"}, {"MsGPUBusy": "nan"}])
        self.assertEqual(result["MsGPUBusy"]["coverage"], 0)
        self.assertIsNone(result["MsGPUBusy"]["mean"])
        self.assertIsNone(result["MsCPUBusy"]["p95"])

    def test_menu_capture_never_passes_gameplay_acceptance(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "capture.json").write_text(json.dumps({"schema": "argenlarp-native-perf@1",
                "qpc_frequency": 1000, "normal_shutdown": True, "dropped_records": 0, "gpu_timestamps": False}))
            rows = [{"source_id": i + 1, "origin_token": i + 1, "begin_qpc": 1000 + i * 10,
                     "end_qpc": 1005 + i * 10, "rendered": 1, "generated_each": 0,
                     "xess_presenting": 0, "prepare_us_total": i * 100,
                     "output_width": 1920, "output_height": 1080, "render_width": 1120, "render_height": 624}
                    for i in range(101)]
            with (root / "frames.csv").open("w", newline="") as stream:
                writer = csv.DictWriter(stream, fieldnames=list(rows[0]))
                writer.writeheader()
                writer.writerows(rows)
            events = [{"ProcessID": 42, "SwapChainAddress": "A", "TimeInQPC": r["begin_qpc"] + 2,
                       "FrameType": "Application"} for r in rows]
            with (root / "external.csv").open("w", newline="") as stream:
                writer = csv.DictWriter(stream, fieldnames=list(events[0]))
                writer.writeheader()
                writer.writerows(events)
            for file in ("memory.csv", "gpu-spans.csv", "clocks.csv"):
                (root / file).write_text("qpc\n")
            workload = {"process_id": 42, "scene_start_qpc": 1000, "runtime_sha256": "a" * 64,
                        "settings_sha256_before": "b" * 64, "settings_sha256_after": "b" * 64,
                        "save_sha256": "c" * 64, "route_id": "test-only-fixture", "scenario": "interior",
                        "frame_generation_disabled": True, "presentmon_exit_code": 0,
                        "gameplay_observed": False, "visual_correctness_observed": False}
            report = analysis.analyze(root, root / "external.csv", workload, 0, 1)
            self.assertEqual(report["source_frames"]["average_fps"], 100)
            self.assertEqual(report["independent_correlation"]["matched"], 101)
            self.assertEqual(report["status"], "BLOCKED")
            self.assertFalse(report["meets_timing_target_in_this_run"])
            self.assertTrue(any("gameplay" in reason for reason in report["reasons"]))


if __name__ == "__main__":
    unittest.main()
