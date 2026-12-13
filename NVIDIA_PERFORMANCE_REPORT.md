# NVIDIA measurements and hypotheses

Target confirmed: RTX 5060 Ti 8 GB, NVIDIA driver 621.47, Ryzen 7 5700G
(8 cores/16 threads), 32 GB, Windows 10 Pro build 19045. Initial baseline sample:
97% GPU utilization, 7221 MiB device memory used, 9.7 GB process working set,
19.5 GB process private allocation. These quantities have different meanings;
physical VRAM capacity is not the current DXGI budget.

The active session was preserved during source changes and automated validation.
A 60-second external PresentMon observation captured 1845 application-present
intervals: mean 28.46 FPS, median 30.33 FPS, 1% low 12.12 FPS, 0.1% low 8.68 FPS,
p99 71.40 ms, mean reported GPU execution 34.53 ms. **BLOCKED as an A/B baseline**:
input occurred during its declared fixed-camera interval. These values describe
that observation only; they are not a speedup, matched route or acceptance result.

The source already reports preparation and fence waits. Sampled baseline logs
showed roughly 14–17 ms preparation and 0 host-pipeline misses per frame in the
warm scene. Full GPU utilization and memory pressure support testing GPU/memory
critical paths first; they do not support arbitrary worker-count increases.

Retained focused candidate hypotheses are listed in `PERFORMANCE_HYPOTHESES.md`
and `WHISKEY_IMPLEMENTATION_MATRIX.md`. No new speculative command replay,
descriptor ABI, upload ring, transient pool or unsynchronized barrier removal was
added. The source-bound renderer patch retains prior tests and changes; target
before/after testing is required before attributing native FPS, lows, frame time
or VRAM improvements to any of them.

New functional fixes restore correct launch resolution, real presentation
controls and backend availability reporting. They are not reported as renderer
FPS optimizations. Generated FPS is never substituted for native FPS. No AMD,
4K NVIDIA, visual-equivalence or long-duration leak claim is made from this
observation. Final comparative results, if obtained, are recorded in
`BUILD_VALIDATION.md` with build identities and cohort limitations.
