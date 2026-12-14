# AMD/NVIDIA performance investigation

## Screenshot forensics

The caller identifies this as **VODKA v0.7.0 on AMD**. Runtime version is therefore established, not an investigation question. The missing source system data remain unknown: exact Radeon, architecture and VRAM capacity, driver, Windows, CPU, RAM, clocks, preset, RT state, upscaler/tier, FG state, cap/VSync, cache and exact runtime configuration. The image itself cannot recover them.

The overlay shows 60 FPS / 16.7 ms, 1% low 46 FPS / 21.8 ms, 0.1% low 40 FPS / 25.3 ms, longest 27.9 ms, GPU busy 100%, CPU 70%, busiest thread 41%, RAM 8.4 GB, VRAM 12.2 GB / target 13.8 GB / DXGI budget 14.3 GB, texture objects 3.1 GB, free heap 2.4 GB, title copies 1.7 GB, streamed textures 1.7 GB, unnamed pool 1.5 GB, geometry 964 MB, RT 510 MB, bind scratch/tables 188 MB, fed heap 174 MB and 23,741 pipelines / 1.6 of 14.7 GB shared. Render is 1968×1104, output 2560×1440. This is an upscaled workload, not native 1440p.

The headline alone proves neither sustained average 60 FPS nor generated-frame state. A 14.3 GB local budget suggests a capacity mismatch with an 8 GB 5060 Ti but does not establish the AMD card's nominal VRAM or explain the reported live usage. The overlay values are not proof of paging, fragmentation, or a GPU stage bottleneck.

## Why might VODKA reach the screenshot result?

Not yet answered causally. VODKA 0.7.0 does contain relevant renderer changes: corrected shadow sample/mask handling (including 32-lane GPUs); revised Blackwell shadow shader; memory-aware SR fallback with Ray Reconstruction; fewer repeated command/descriptor/preparation operations; size-reused scratch buffers; more budget-aware texture blocks and bounded upload/compile work; altered RT/Ultra GI/4K lighting coverage. VODKA itself says some Radeon effects may be missing and gameplay still needs community testing. These are implementation hypotheses for the image's observed configuration, not proof that any single technique explains its FPS.

## Hardware actually observed for the NVIDIA target host

RTX 5060 Ti 8 GB (nvidia-smi 8,151 MiB), driver 621.47 (`32.0.16.2147`), Ryzen 7 5700G (8C/16T), 32 GB DDR4-3200, Windows 10 Pro 22H2 build 19045, D3D12, current display mode 1920×1080, SSD workspace. This identifies host hardware only; it does not constitute an in-game run. AMD reference card/system/settings: UNKNOWN.

## Code-path comparison and disposition

VODKA upstream v0.7.0 at `ad61e45734ef790fe2de3f16e425eb566e48fc2d` includes the experimental RDNA path, AMD shader compiler guard, texture-copy ordering safeguards, bounded pipeline work, shadow/RT/Ultra GI changes and shader translations. The derived ArgenLARP integration adds identity, F10 panel, UI visibility policies, resolution-next-launch persistence, opt-in source-frame logging, and a native Windows cache scope. No shader, compute, RT, async queue or quality settings were changed to claim faster rendering. The cache-scope integration was strengthened to require an unambiguous adapter device path and to include device identifiers, driver and PIX/plain mode; missing identity uses memory only.

Whiskey is separately inventoried in `WHISKEY_TECHNICAL_INVESTIGATION.md`. The four 0.1.1 shader/interface changes are deferred; no Whiskey optimization has been transplanted.

## Verdict

The answer to “why does the AMD reference achieve the observed performance?” remains **NOT ESTABLISHED**. No ArgenLARP native FPS or frame-pacing improvement is measured. See `AMD_NVIDIA_BENCHMARK_COMPARISON.md`, `NVIDIA_PERFORMANCE_OPTIMIZATIONS.md`, `GPU_PROFILING_FINDINGS.md` and `PERFORMANCE_HYPOTHESES.md` for the reproducible next steps and blockers.
