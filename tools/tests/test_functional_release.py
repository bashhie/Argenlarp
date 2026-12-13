import importlib.util
from pathlib import Path
import tempfile
import unittest

spec=importlib.util.spec_from_file_location("functional_release",Path(__file__).parents[1]/"functional-release.py")
release=importlib.util.module_from_spec(spec);spec.loader.exec_module(release)


class FunctionalReleaseTests(unittest.TestCase):
    def test_manifest_paths_cannot_read_unrelated_files(self):
        with tempfile.TemporaryDirectory() as t:
            root=Path(t)/"stage";root.mkdir()
            (root/"valid.dll").write_bytes(b"fixture")
            self.assertEqual(release.checked_member(root,"valid.dll"),root/"valid.dll")
            for name in ["../private", "/private", "C:/private", "D:private", "sub\\file", "sub//file", "./valid.dll", "absent"]:
                with self.subTest(name=name),self.assertRaises(ValueError): release.checked_member(root,name)

    def test_inventory_hashes_exact_content(self):
        with tempfile.TemporaryDirectory() as t:
            root=Path(t);(root/"file.txt").write_bytes(b"abc")
            got=release.inventory(root)
            self.assertEqual(got["file.txt"]["bytes"],3)
            self.assertEqual(got["file.txt"]["sha256"],"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")

    def test_validation_cannot_certify_another_pair_or_hide_unverified_gameplay(self):
        runtime=dict(runtime_sha256="runtime",renderer_patch_sha256="patch")
        launcher=dict(launcher_sha256="launcher")
        gate=dict(status="BLOCKED",runtime_sha256="runtime",renderer_patch_sha256="patch",launcher_sha256="launcher")
        with self.assertRaisesRegex(ValueError,"explicit"):release.validate_pair(gate,runtime,launcher)
        release.validate_pair(gate,runtime,launcher,True)
        gate["runtime_sha256"]="older-runtime"
        with self.assertRaisesRegex(ValueError,"identity"):release.validate_pair(gate,runtime,launcher,True)
        gate.update(runtime_sha256="runtime",status="VERIFIED IN GAME")
        with self.assertRaisesRegex(ValueError,"25-row"):release.validate_pair(gate,runtime,launcher,True)
