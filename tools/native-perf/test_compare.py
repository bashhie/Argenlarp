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


class ComparisonTests(unittest.TestCase):
    def setUp(self):
        self.before = [run(i, 30 + i) for i in range(1, 4)]
        self.after = [run(i, 15 + (i - 4) * .1, "d") for i in range(4, 7)]

    def test_all_repetitions_are_retained_and_no_cohort_claims_final_acceptance(self):
        result = compare(self.before, self.after)
        self.assertTrue(result["both_improve_beyond_observed_run_spread"])
        self.assertEqual(len(result["metrics"]["average_fps"]["after"]["all_runs"]), 3)
        self.assertFalse(result["native_60_fps_final_acceptance"])

    def test_one_fast_run_cannot_hide_two_slow_candidate_runs(self):
        after = [run(4, 14, "d"), run(5, 38, "d"), run(6, 35, "d")]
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


if __name__ == "__main__":
    unittest.main()
