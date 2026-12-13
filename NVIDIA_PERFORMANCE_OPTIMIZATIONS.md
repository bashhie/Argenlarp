# NVIDIA performance optimizations and status

Historical pre-continuation report. Current implementation and limitations are
in [NVIDIA_RENDERER_OPTIMIZATIONS.md](NVIDIA_RENDERER_OPTIMIZATIONS.md).

## Implemented without a performance claim

1. **Adapter-scoped pipeline cache namespace.** The ArgenLARP integration derives the Windows scope from the selected adapter's stable DisplayConfig adapter-device path, PCI identity fields, UMD driver identity and PIX/plain mode. A missing/invalid stable path is memory-only. It does not fall back to the common model name. Existing directories/caches are not removed. Regression tests cover two identical-looking adapters with different device paths, driver changes, PIX mode, invalid identity and untouched legacy folders.
2. **F10 policy and instrumentation.** The existing integration exposes capability/status readouts, opt-in source-frame intervals and independent pipeline/Frame Generation visibility preferences. Hidden status does not gate the underlying worker or FG path. The recorder does not provide GPU timestamps, displayed-frame attribution, or an FPS gain.
3. **FOV cancellation with the custom compositor.** A focused bug was found: VODKA's FOV preview cancellation assumed its native menu had created a slider, while ArgenLARP replaces that painter. Cancellation now restores the selected option even if no native slider exists. This is functional correctness, not renderer optimization.

## Not implemented / deferred

- No Whiskey static resource-binding ABI or four associated replacement shader/interface sets.
- No modified DXIL, RT/shadow/fog math, wave width, occupancy, precision or quality tradeoff.
- No GPU-upload/ReBAR default change; upstream capability and safe fallback are not enough to prove benefit on this 8 GB host.
- No async compute/graphics queue, queue/fence, submission batching or extra pipeline preloading changes.
- No cache format change, wholesale PSO invalidation, shader recompilation trigger or pipeline retention change.
- No live renderer reset, resolution switch or setting that exceeds the reported D3D12 budget.
- No unverified driver-profile mutation.

## Performance verdict

Native NVIDIA FPS gain: **NOT TESTED**. 1%/0.1% low gain: **NOT TESTED**. Frame-time reduction: **NOT TESTED**. VRAM reduction: **NOT TESTED**. Visual parity: **NOT TESTED IN GAME**. These must not be inferred from build, code, synthetic benchmarks, the AMD screenshot, or Whiskey's different RTX 4080 system.
