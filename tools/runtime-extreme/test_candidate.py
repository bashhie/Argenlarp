import importlib.util
from pathlib import Path
import tempfile
import unittest

spec = importlib.util.spec_from_file_location('candidate', Path(__file__).with_name('candidate.py'))
candidate = importlib.util.module_from_spec(spec)
spec.loader.exec_module(candidate)


class ShaderStagingTests(unittest.TestCase):
    def test_only_current_nonretired_outputs_are_selected_without_deleting_old_files(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source, compiled = root/'source', root/'compiled'
            (source/'crates/larp-gpu/src').mkdir(parents=True)
            (source/'shaders/replace').mkdir(parents=True)
            compiled.mkdir()
            retired, current, stale = ['1111111111111111.compute', '2222222222222222.pixel', '3333333333333333.mesh']
            (source/'crates/larp-gpu/src/shader_replace.rs').write_text('const RETIRED: &[&str] = &["'+retired+'"];')
            for name in [retired, current]:
                (source/'shaders/replace'/f'{name}.hlsl').write_text('source')
            for name in [retired, current, stale]:
                (compiled/f'{name}.dxil').write_bytes(b'preserved')
            self.assertEqual(candidate.shader_members(source, compiled), [compiled/f'{current}.dxil'])
            self.assertEqual(len(list(compiled.iterdir())), 3)
            (compiled/f'{current}.dxil').unlink()
            with self.assertRaisesRegex(ValueError, 'Missing compiled'):
                candidate.shader_members(source, compiled)


if __name__ == '__main__':
    unittest.main()
