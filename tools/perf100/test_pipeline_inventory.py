import importlib.util
from pathlib import Path
import struct
import tempfile
import unittest

SPEC = importlib.util.spec_from_file_location("pipeline_inventory", Path(__file__).with_name("pipeline-inventory.py"))
tool = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(tool)


class InventoryTests(unittest.TestCase):
    def parse(self, body):
        with tempfile.TemporaryDirectory(dir="C:/Users/Nico/AppData/Local/Temp/opencode") as directory:
            path = Path(directory) / "history.bin"
            raw = b"VICPSOS1" + struct.pack("<I", len(body)) + body
            path.write_bytes(raw)
            result = tool.inventory(path)
            self.assertEqual(path.read_bytes(), raw)
            return result

    def test_shader_stages_and_sample_state_remain_distinct(self):
        body = b"\x02" + struct.pack("<BQ", 0, 11) + struct.pack("<BQ", 1, 12) + b"\x01"
        body += struct.pack("<IIII", 17, 8, 4, 2)
        result = self.parse(body)
        self.assertEqual(result["stage_combinations"], {"pixel+vertex": 1})
        self.assertEqual(result["sample_configurations"], {"4:2": 1})
        self.assertEqual(result["variants"][0]["shaders"][0]["hash"], "000000000000000b")

    def test_truncated_state_never_reports_complete_inventory(self):
        with self.assertRaises(ValueError):
            self.parse(b"\x00\x01" + struct.pack("<II", 9, 4) + b"\x00")


if __name__ == "__main__":
    unittest.main()
