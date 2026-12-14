# Whiskey optimization port matrix

Historical report below predates the 2026-12-13 continuation. Current dispositions
and implemented adaptations are in [WHISKEY_IMPLEMENTATION_MATRIX.md](WHISKEY_IMPLEMENTATION_MATRIX.md).
The original report is retained as history; its "not ported" statements do not
describe the new separate renderer candidate.

| Feature | Whiskey evidence | Status | Reason / acceptance gate |
|---|---|---|---|
| Direct GPU resource binding / unified ABI promotion | `larp-shader` ABI planner; root signature, draw binding, HLSL interface metadata and VSH5 cache changes | DEFER | Cross-cutting ABI and cache migration; validate native and 32/64-lane shader correctness, root limits, cache preservation and images first |
| NVIDIA replacement shaders | 16 HLSL deltas in v0.1.0, four active HLSL file deltas in v0.1.1 plus interface sidecars | DEFER | Requires complete shader/interface port, exact DXC provenance, output/temporal comparison and target GPU measurements |
| RT/shadow source rewrites | Includes inline ray-query and substantial structured shadow changes; comments do not prove parity | DEFER | Preserve ray coverage/shadow quality; require PIX/Nsight and identical scene captures |
| Volumetric froxel rewrite | Shared include differs; arithmetic/accumulation changes | DEFER | Potential numerical/image changes; require HDR/still/temporal comparison |
| Graphics/compute overlap | Queue dependency scheduling and copy/graphics ordering | DEFER | Require D3D12 debug layer, GPU timestamps, fence/barrier audit, queue occupancy and repeated frame-time win |
| Direct VRAM/GPU_UPLOAD heaps | Capability-gated and falls back; direct upload mechanism already exists in VODKA 0.7 | ALREADY PRESENT / DEFER POLICY | No reason to copy machinery; do not change the 8 GB card's default profile without controlled VRAM/timing evidence |
| Persistent descriptor-byte interning | Opt-in, exact immutable bytes, bounded page and pressure checks | DEFER | Must prove descriptor-table hot spot and GPU-mapped bandwidth/capacity benefit on target |
| Pipeline sibling preload and memory floors | Changes retention and background preparation strategy | DEFER | No evidence of current first-use PSO stalls; higher memory/startup pressure could harm 8 GB target |
| Shader cache publish-failure fallback | Successful translation returned despite cache-write failure; translator errors preserved | REIMPLEMENT CANDIDATE, NOT PORTED | Small isolated correctness fix; add cache tests and retain old cache on failure |
| Work graph, replay and sustained measurement experiments | New source modules/tools in v0.1.1 archive | DEFER | Experimental APIs and diagnostics do not directly establish production FPS benefit |
| Whiskey launcher, updater, signer, branding | Separate product implementation | EXCLUDED BY DESIGN | ArgenLARP launcher/product identity remains authoritative |

## Ordered future validation

1. Test the shader-cache publication failure fix in isolation against a read-only/failed destination and prove successful translation still reaches pipeline creation.
2. Establish full VODKA 0.7 baseline on this 5060 Ti and preserve warm cache/hashes.
3. Reproduce the Whiskey prologue test only with its exact game/build/settings and exact 4080 machine if available; otherwise do not claim reproduction.
4. Port any binding or shader change only as an atomic, source-attributed unit with cache-aware migration and image regression artifacts.
5. Keep async queue/reBAR/preload changes separate and require captures/spec validation.
