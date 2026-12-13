# AMD/NVIDIA benchmark comparison

## Matched-test design

The supplied AMD capture is an observation, not a reproducible full workload description. It cannot be compared to a new NVIDIA run until its exact driver, GPU, CPU, settings, cap, upscaler/FG state, game build, scene/camera and cache state are available. Preserve the existing cache seed; use isolated copies for warm/cold cohorts.

| Arm | Definition | State |
|---|---|---|
| A | VODKA 0.7.0 + AMD, supplied screenshot; recover original configuration if available | AMD vendor and runtime version accepted from caller; exact card/driver/system/settings unknown |
| B | Identical upstream VODKA 0.7.0 build and equivalent settings on RTX 5060 Ti 8 GB | Not run; same-scene test recipe and full rendering state not yet available |
| C | Current ArgenLARP-derived VODKA 0.7.0 runtime on RTX 5060 Ti 8 GB | Source tests/front-end tests only; no game run |

## Reference image values

60 headline FPS; 16.7 ms; 1% low 46 FPS / 21.8 ms; 0.1% low 40 FPS / 25.3 ms; longest 27.9 ms; GPU 100%; CPU 70%; busiest thread 41%; RAM 8.4 GB; VRAM used 12.2 GB; target 13.8 GB; DXGI budget 14.3 GB. Render 1968×1104 to output 2560×1440. The output resolution is not native render resolution. The capture does not show FG state or a sustained average. All are screenshot-only, not independently verified.

## Workload matrix / results

| Test | A: AMD reference | B: VODKA/NVIDIA | C: ArgenLARP/NVIDIA |
|---|---|---|---|
| Native, FG off, upscaler off | Unknown | Not run | Not run |
| Upscaled, matched tier and output | Screenshot render size known; backend/tier unknown | Not run | Not run |
| RT, same scene/settings | Screenshot reports 510 MB RT pool only; exact RT settings unknown | Not run | Not run |
| Cold/warm pipeline and shader preparation | Cache state unknown | Not run | Not run |
| 120 s sustained gameplay | Screenshot metrics only; no capture file | Not run | Not run |

`PERFORMANCE_BEFORE_AFTER.csv` contains machine-readable statuses. There is no measured ArgenLARP delta yet. NVIDIA/native, generated/displayed FPS, 1% and 0.1% lows, frame-time distribution, VRAM pressure and image parity must stay unclaimed until runs are complete.

## NVIDIA hardware available for a later run

This machine reports an RTX 5060 Ti 8 GB, driver 621.47, Ryzen 7 5700G, 32 GB DDR4-3200, Windows 10 Pro 22H2/build 19045, x64 and 1920×1080 desktop mode. These are host facts, not a measurement. The screenshot's 12.2 GB used / 13.8 GB target must not be copied as an 8 GB GPU requirement; do not lower quality to force it to fit. Measure the actual D3D12 budget and resource behavior.

## Stop conditions

No run may be labeled a comparison if game build, effective settings, scene/camera, cache cohort, runtime identity or FG state differ or are missing. A run with FG active cannot be used to claim a native FPS increase. Per-queue GPU durations are overlapping spans, not additive wall time. Check image regions and temporal stability in addition to scalar image metrics.
