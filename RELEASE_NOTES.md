# ArgenLARP engineering candidate

Product identity: **ArgenLARP**, version **2.0.0-rc.1**.
Executables: `argenlarp.exe` and `argenlarp-launcher.exe`.
The launcher is the normal entry point. Its pinned manifest identifies this
runtime source-built from VODKA v0.6.0 with the ArgenLARP F10 integration.

## Validation

- Runtime source `0edbfb4` passed the full workspace suite: 908 passed, 0
  failed, 37 ignored. Its locked Windows x86-64 Release build succeeded.
- The runtime successor adds bounded Xbox rectangle-shader signature parsing.
  Its full Debug workspace suite passed: 908 passed, 0 failed, 37 ignored;
  Debug build and masked-shader offline DXIL checks for 31 pixel programs at
  wave32 and wave64 also passed. A combined successor Release build remains
  pending.
- D3D12 Debug Layer and GPU-Based Validation were enabled for the real
  copy/compute/graphics queue test. Its fence synchronization, allocator
  retirement, and 256 KiB readback passed without a validation error.
- Xbox inventory covers 88,744 recorded pipeline creations. This counts
  creations, not every drawn permutation. PS5-specific shader, binding, and
  pipeline evidence is unavailable.
- Product, launcher, image-comparison, performance-tool, and packaging tests
  have separate hashed results in the retained continuation evidence.

## Visual correctness and gameplay

`VERIFIED IN GAME`: **BLOCKED**. The exact launcher/runtime pair has not yet
completed an interactive gameplay session. Matching Xbox/PS5 images requires
aligned captures of the same scene, camera, simulation state, resolution,
render settings, temporal frame and color space. A pixel-difference tool is
provided; no console reference capture is currently available, and no 1:1
visual-parity claim is made.

PS5 shader and pipeline parity is **BLOCKED** because neither reference
metadata nor matching console captures are available. Identical console and PC
shader binaries are not a meaningful parity requirement; observable rendering
and compute output are.

## Performance and release status

The five allocator implementations were compared over 7,885 synthetic workload
distributions with 33,000+ oracle-checked allocator operations per arm. The
word-search bitmap substantially reduces synthetic 16/64-page fragmented
cycles while retaining bitmap-sized metadata. The single-page fast-path
candidate recovers common allocation latency. Sorted runs remain faster in
mixed and long churn workloads. These synthetic CPU results do not establish
gameplay FPS or frame-time improvement. No controlled native-FPS gameplay A/B
result or five-run long-session soak is available.

Frame Generation must remain off in any native-FPS comparison. Caches, saves
and settings must use isolated verified copies. This engineering candidate is
not a stable release; AMD and Linux/Proton soak coverage remains outstanding.
