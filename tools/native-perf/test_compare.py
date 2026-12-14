from copy import deepcopy
import unittest

from analyze import summarize
from compare import compare


def run(index, milliseconds, image="a"):
    return {
        "schema": "argenlarp-native-report@1", "status": "TESTED", "reasons": [],
        "workload": {"settings_sha256_before": "b" * 64, "settings_sha256_after": "b" * 64,
                     "save_sha256": "c" * 64, "route_id": "fixed-route", "scenario": "urban",
                     "runtime_environment_sha256": "f" * 64,
                     "warmup_seconds": 15, "measure_seconds": 120, "frame_generation_disabled": True,
                     "runtime_sha256": image * 64, "runtime_sha256_after": image * 64,
                     "gameplay_observed": True, "visual_correctness_observed": True},
        "measured_seconds": 120,
        "qpc_window": [index * 1000, index * 1000 + 120],
        "observed_dimensions_output_then_render": [[1920, 1080, 1120, 624]],
        "evidence_sha256": {"presentmon": f"{index:064x}"},
        "independent_correlation": {"all_external_frames_application": True, "matched": 100,
                                    "engine_frames": 100, "unmatched_external_presents": 0},
        "source_frames": summarize([milliseconds] * 100),
    }


def measured_run(index, milliseconds, image="a"):
    result = run(index, milliseconds, image)
    result["workload"]["measurement_identity"] = {
        "machine": {"cpu": "synthetic CPU", "gpu": "synthetic GPU", "driver": "test driver", "os_build": "test build", "ram_bytes": 32 << 30},
        "game_sha256": "4" * 64, "cache_seed_manifest_sha256": "5" * 64,
        "cache_condition": "warm from identical seed", "scene_camera": [0, 0, 0, 0, 0, 0],
        "simulation_state": "fixed synthetic state"}
    return result


class ComparisonTests(unittest.TestCase):
    def setUp(self):
        self.before = [measured_run(i, 30 + i) for i in range(1, 4)]
        self.after = [measured_run(i, 15 + (i - 4) * .1, "d") for i in range(4, 7)]

    def test_all_repetitions_are_retained_and_no_cohort_claims_final_acceptance(self):
        result = compare(self.before, self.after)
        self.assertTrue(result["both_improve_beyond_observed_run_spread"])
        self.assertEqual(len(result["metrics"]["average_fps"]["after"]["all_runs"]), 3)
        self.assertFalse(result["native_60_fps_final_acceptance"])

    def test_one_fast_run_cannot_hide_two_slow_candidate_runs(self):
        after = [measured_run(4, 14, "d"), measured_run(5, 38, "d"), measured_run(6, 35, "d")]
        result = compare(self.before, after)
        self.assertFalse(result["both_improve_beyond_observed_run_spread"])
        self.assertFalse(result["average_frame_time_observed_ranges_separate"])

    def test_rejected_profiling_or_menu_results_are_not_silently_promoted(self):
        for reason in ("GPU timestamp profiling overhead is enabled", "Actual gameplay has not been observed"):
            after = deepcopy(self.after)
            after[1].update(status="BLOCKED", reasons=[reason])
            with self.assertRaisesRegex(ValueError, "rejected"):
                compare(self.before, after)

    def test_settings_save_and_resolution_changes_invalidate_a_comparison(self):
        for key, value in (("settings_sha256_before", "e" * 64), ("save_sha256", "e" * 64),
                           ("runtime_environment_sha256", "e" * 64),
                           ("route_id", "another-route"), ("measure_seconds", 300)):
            after = deepcopy(self.after)
            for report in after:
                report["workload"][key] = value
                if key == "settings_sha256_before":
                    report["workload"]["settings_sha256_after"] = value
                if key == "measure_seconds":
                    report["measured_seconds"] = value
            with self.subTest(key=key), self.assertRaises(ValueError):
                compare(self.before, after)
        after = deepcopy(self.after)
        for report in after:
            report["observed_dimensions_output_then_render"] = [[1920, 1080, 960, 540]]
        with self.assertRaisesRegex(ValueError, "resolutions"):
            compare(self.before, after)

    def test_reused_or_overlapping_capture_windows_do_not_count_as_repetitions(self):
        after = deepcopy(self.after)
        after[1]["evidence_sha256"] = after[0]["evidence_sha256"]
        with self.assertRaisesRegex(ValueError, "Reused"):
            compare(self.before, after)
        after = deepcopy(self.after)
        after[1]["qpc_window"] = after[0]["qpc_window"]
        with self.assertRaisesRegex(ValueError, "nonoverlapping"):
            compare(self.before, after)

    def test_three_runs_and_consistent_runtime_identity_are_mandatory(self):
        with self.assertRaisesRegex(ValueError, "three"):
            compare(self.before[:2], self.after)
        after = deepcopy(self.after)
        after[0]["workload"]["runtime_sha256_after"] = "e" * 64
        with self.assertRaisesRegex(ValueError, "runtime identity"):
            compare(self.before, after)

    def test_different_gpu_driver_os_and_cache_are_not_same_machine_gains(self):
        for field, value in [("gpu", "different GPU"), ("driver", "new driver"), ("os_build", "different OS"),
                ("cpu", "different CPU"), ("ram_bytes", 16 << 30)]:
            after = deepcopy(self.after)
            for report in after:
                report["workload"]["measurement_identity"]["machine"][field] = value
            with self.subTest(field=field), self.assertRaisesRegex(ValueError, "hardware"):
                compare(self.before, after)
        for field, value in [("game_sha256", "6" * 64), ("cache_seed_manifest_sha256", "7" * 64),
                ("cache_condition", "cold"), ("scene_camera", [1, 0, 0]), ("simulation_state", "other time")]:
            after = deepcopy(self.after)
            for report in after:
                report["workload"]["measurement_identity"][field] = value
            with self.subTest(field=field), self.assertRaises(ValueError):
                compare(self.before, after)

    def test_missing_machine_or_scene_identity_never_passes_comparison(self):
        for field in ["machine", "game_sha256", "cache_seed_manifest_sha256", "cache_condition", "scene_camera", "simulation_state"]:
            after = deepcopy(self.after)
            for report in after:
                del report["workload"]["measurement_identity"][field]
            with self.subTest(field=field), self.assertRaisesRegex(ValueError, "identity"):
                compare(self.before, after)
        after = [run(i, 10, "d") for i in range(4, 7)]
        with self.assertRaisesRegex(ValueError, "measurement identity"):
            compare(self.before, after)

    def test_machine_identity_is_canonical_and_p90_is_reported(self):
        after = deepcopy(self.after)
        for report in after:
            identity = report["workload"]["measurement_identity"]
            report["workload"]["measurement_identity"] = dict(reversed(list(identity.items())))
        result = compare(self.before, after)
        self.assertIn("frame_ms_p90", result["metrics"])
        self.assertEqual(result["metrics"]["frame_ms_p90"]["after"]["all_runs"], [15, 15.1, 15.2])


if __name__ == "__main__":
    unittest.main()
