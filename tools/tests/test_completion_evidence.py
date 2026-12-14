import importlib.util
from pathlib import Path
import tempfile
import unittest


def load(name,path):
    spec=importlib.util.spec_from_file_location(name,path)
    module=importlib.util.module_from_spec(spec);spec.loader.exec_module(module);return module


class CompletionTests(unittest.TestCase):
    def test_empty_shader_directory_cannot_report_success(self):
        module=load("replacements",Path(__file__).parents[1]/"whiskey/validate_replacements.py")
        with tempfile.TemporaryDirectory() as t:
            root=Path(t);output=root/"output"
            with self.assertRaisesRegex(ValueError,"empty validation"):
                module.validate(root,root/"dxc.exe",output)
            self.assertFalse(output.exists())

    def test_lows_use_the_slowest_frame_durations_and_reject_invalid_samples(self):
        module=load("completion_benchmark",Path(__file__).parents[1]/"completion-benchmark.py")
        stats=module.summarize([10.]*998+[50.,100.])
        self.assertAlmostEqual(stats["one_percent_low_fps"],1000/23.)
        self.assertEqual(stats["point_one_percent_low_fps"],10.)
        self.assertEqual(stats["median_frame_ms"],10.)
        for bad in [[],[0.],[-1.],[float("nan")],[float("inf")]]:
            with self.assertRaises(ValueError):module.summarize(bad)
