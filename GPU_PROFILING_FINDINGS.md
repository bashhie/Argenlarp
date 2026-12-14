# GPU profiling findings

## Actual observations

- The supplied reference is identified by the caller as VODKA v0.7.0 on AMD. The image itself does not identify a card, driver, CPU, RAM, preset, FG state, upscaler or exact runtime configuration.
- The image overlay reads 60 FPS / 16.7 ms, 1% low 46 FPS / 21.8 ms, 0.1% low 40 FPS / 25.3 ms, longest frame 27.9 ms, GPU 100%, CPU 70%, busiest thread 41%, RAM 8.4 GB, VRAM 12.2 GB, target 13.8 GB, and DXGI budget 14.3 GB. These are observations displayed in the supplied screenshot, not an independently captured trace.
- Render size reads 1968×1104 and output reads 2560×1440. This is not native 1440p rendering.
- An FPS cap, a single overlay sample, or generated frames could affect the headline. The screenshot does not expose the state needed to separate these.
- No PIX, Nsight, ETW/GPUView, PresentMon or game-run trace for this scene is present in the preserved inputs. There are no GPU timestamps for the screenshot.

## Current ArgenLARP runtime instrumentation

The opt-in `--performance-output` recorder samples host source-frame callback intervals and writes a bounded CSV asynchronously; it is not a GPU timestamp query, scan-out measurement or independently verified native-present series. The `presented_count` is cumulative and cannot by itself establish generated or displayed frame counts. F9 has additional diagnostics but no calibrated end-to-end FG latency source. The launcher label explicitly states GPU timestamp profiling is unavailable in this candidate.

The working directory includes reusable PresentMon comparison/analyzer tooling in `tools/native-perf/`. Its own gates require independent source frames, foreground/focus validity, settings hashes, fixed-camera input policy, runtime identity and a preserved cache manifest. The analyzer source tests passed, but no run passed those gates here.

## Attribution

Without a same-process GPU timeline, no diagnosis among shader-bound, RT-bound, bandwidth-bound, VRAM-residency-bound, submission-bound, compilation-bound, synchronization-bound or presentation-bound is justified. 100% utilization indicates a busy interval, not which GPU stage owns it. CPU aggregate and busiest-thread percentages do not exclude a CPU/driver submission bottleneck.

## Next capture

1. Pin the reference scene, camera, weather/time, game build, quality values, internal/output sizes, cap/VSync, upscaler and FG state.
2. Preserve the existing AMD and NVIDIA cache seeds; record manifest hashes and warm/cold cohort. Do not clear a user's cache.
3. For NVIDIA, log exact adapter, driver, local DXGI budget/usage, clocks, power and temperature alongside PresentMon and the runtime source-frame trace.
4. Use PIX/Nsight for GPU queue spans, PSO stalls, residency/paging and copies. Do not sum overlapping queue durations as wall-clock frame time.
5. Capture five repeated 120-second runs after a fixed warm-up. Keep native source FPS distinct from generated/displayed FPS.
6. Capture identical output and internal render size and all image-quality options. Review frame sequences, not only SSIM/PSNR.

No GPU profiling session or gameplay execution was performed in this continuation.
