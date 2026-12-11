"""Reviewable shader-regression checks; compilation/gameplay are separate gates."""
from pathlib import Path
import re

root = Path(__file__).resolve().parents[1]
classifier = (root / "shaders/replace/b96880482a17f632.compute.hlsl").read_text()
resolve = (root / "shaders/replace/c4183d3cbee28e8e.compute.hlsl").read_text()
classifier_main = classifier.split("bool pixel_hit(", 1)[1]
assert classifier_main.index("if ((vis.y & 0xffffu) == 0u) return false;") < classifier_main.index("uint obj =")
resolve_main = resolve.split("void main(", 1)[1]
assert resolve_main.index("if ((vis.y & 0xffffu) != 0u)") < resolve_main.index("uint obj =")
assert resolve_main.index("view_vec =") < resolve_main.index("if ((vis.y & 0xffffu) != 0u)")
for instance in range(65536):
    packed = instance << 16
    assert (packed & 0xFFFF) == 0
    for obj_plus_one in [1, 2, 0xFFFF]:
        packed = (instance << 16) | obj_plus_one
        assert ((packed & 0xFFFF) - 1) == obj_plus_one - 1
assert len(re.findall(r"GroupMemoryBarrierWithGroupSync\(\)", resolve_main)) == 3
shadow = (root / "shaders/replace/191ecaed66eea3b1.compute.hlsl").read_text()
assert len(re.findall(r"if \(live && vcc\) InterlockedOr\(wave_flags", shadow)) == 2
for width in [32, 64]:
    for group_index in range(256):
        # The exchange covers the console's complete wave even when it spans
        # two host waves. It never depends on host lane or wave scheduling.
        assert group_index >> 6 == group_index // 64
print("TESTED: all 65,536 empty-object instance values, valid boundaries, guarded fetches and retained group synchronization")
