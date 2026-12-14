# Performance hypotheses and evidence gate

This file records candidate explanations, not established bottlenecks. No renderer change is accepted as a speedup until it beats a same-machine, same-scene repeated baseline beyond run-to-run variation and passes visual checks.

| Problem / observation | Hypothesis | Change considered | Evidence required | Current verdict |
|---|---|---|---|---|
| AMD screenshot shows 60 FPS and 100% GPU busy | GPU-limited interval is plausible; cap, FG, upscaler, GPU model and clocks are unknown | None until runtime state and GPU timestamps are recorded | Same scene, source/present split, GPU timestamps, cap, FG/upscaler, adapter/driver | DEFER |
| Screenshot memory 12.2 / 13.8 GB target, DXGI budget 14.3 GB | Source card probably has a larger budget than the 8 GB target, but overlay semantics and physical model are unknown | Do not transfer allocations; profile budget-triggered paging on target | Actual local budget, residency/eviction evidence, same render quality, hitch trace | DEFER |
| RTX 5060 Ti has 8 GiB VRAM | Capacity pressure could cause paging/stalls if source profile consumes >8 GiB | Prefer existing budget-aware eviction/reuse; no global quality reductions | DXGI local budget, active resource lifetime, paging and frame-time correlation | DEFER |
| Native Windows pipeline cache scoping | Adapter-instance, driver and PIX identities must stay independent | Use one hash of the stable adapter-device path plus PCI IDs, driver identity and PIX mode; no stable path means memory-only | Unit cases for identical adapters, driver change, PIX, incomplete identity and legacy directory | Implemented as a narrow compatibility safeguard; zero FPS claim |
| F10 FOV cancellation failed after routing input through custom ArgenLARP panel | FOV cancel assumed the upstream native slider existed | Revert preview via selected option even when custom panel owns input | Regression test with no native slider and failed-save path | Implemented; targeted unit test passes |
| Whiskey static descriptor promotion | Fewer dynamic descriptor reads may lower per-dispatch overhead but changes ABI/cache representation | Do not port without captures | DXIL equivalence, root signature limits, wave32/64 and same-scene GPU timings | DEFER |
| Whiskey graphics/compute overlap | Queue scheduling may overlap independent work; it may also add sync/submission cost | Do not port without queue timeline | D3D12 validation and per-queue timestamp spans | DEFER |
| Whiskey replacement shaders | Some lower descriptor lookups; others alter RT/shadow/fog math | Do not copy without visual parity | Source/algorithm review, DXIL, still-image + temporal comparison, per-shader A/B | DEFER |

## Required record for a future performance patch

For each candidate, record source commit and exact function, unchanged baseline manifest, input/settings hashes, GPU/driver/OS, cache state, scene/camera/simulation state, FG OFF, render/output resolution, repeated warm runs, CPU/GPU timestamps, average/median/1%/0.1% lows, maximum frame time, memory budget/usage and visual review. Retain ineffective experiments for audit only if they add independently useful correctness coverage; otherwise revert them.
