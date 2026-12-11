import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location("resources", Path(__file__).parents[1]/"resources.py")
resources = importlib.util.module_from_spec(spec)
spec.loader.exec_module(resources)


class ResourceSummaryTests(unittest.TestCase):
    def rows(self):
        first = {"elapsed_ms":"0", "pso_unique":"10", "pso_pending":"8", "pso_completed_unique":"2",
                 "pso_failed_unique":"0", "pso_deduplicated":"3", "pipeline_workers":"4", "pipeline_workers_busy":"2",
                 "private_committed_bytes":"1000", "working_set_bytes":"700"}
        last = dict(first, elapsed_ms="1000", pso_pending="6", pso_completed_unique="4", private_committed_bytes="900",
                    pso_driver_calls="2", pso_driver_total_ns="6000000", pso_driver_max_ns="4000000")
        return [first, last]

    def test_pending_is_separate_from_failure_and_memory_can_fall(self):
        result = resources.summarize(self.rows())
        self.assertEqual(result["final_failed_unique"], 0)
        self.assertEqual(result["final_pending"], 6)
        self.assertFalse(result["precache_observed_drained"])
        self.assertEqual(result["memory_bytes"]["private_committed_bytes"], {"initial":1000,"peak":1000,"final":900})
        self.assertIsNone(result["memory_bytes"]["gpu_shared_used_bytes"])

    def test_driver_average_maximum_and_sampled_occupancy(self):
        result = resources.summarize(self.rows())
        self.assertEqual(result["driver_creation"], {"count":2,"total_ms":6,"average_ms":3,"maximum_ms":4})
        self.assertEqual(result["sampled_worker_occupancy"], .5)

    def test_a_drain_is_observed_without_claiming_gameplay(self):
        rows = self.rows()
        rows[-1]["pso_pending"] = "0"
        self.assertTrue(resources.summarize(rows)["precache_observed_drained"])


if __name__ == "__main__":
    unittest.main()
