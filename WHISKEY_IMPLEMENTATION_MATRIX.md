# Complete feature disposition matrix

This is a complete disposition list for the requested areas, **not** a claim
of complete engine integration. Source identities and hashes are in the file
inventories; exact candidate source paths are in the additional-patch provenance.

| Requested area | Source evidence | ArgenLARP disposition | Validation and measurement |
|---|---|---|---|
| Native 4K | VODKA settings/output plane and Whiskey README | IMPLEMENTED in VODKA base | Candidate native-4K gameplay NOT TESTED |
| Hardware RT | VODKA ray-query/BLAS/TLAS implementation; Whiskey inherited code | IMPLEMENTED in base | No new RT speedup or quality result |
| Direct heap indexing and root CBVs/SRVs | VODKA `emit/mod.rs`, host/draw | IMPLEMENTED in base | Inherited; not counted as new port |
| Unified static binding promotion | Whiskey `emit/abi.rs`, lower/host/draw/descriptor, VSH5 | DEFERRED | Complete ABI and cache migration plus GPU/visual A/B needed |
| Compact SRV/UAV tables | Whiskey ABI and four shader sidecar sets | DEFERRED | No incompatible shader activation |
| 95 advertised replacements | Release claim; actual archive has 108 HLSL files | TESTED for 108 source builds | 104 match VODKA; active count depends on retirement and validation |
| Four changed compute replacements | Hashes `2dc364df5d3278b8`, `34fb51b8a0312e82`, `940c2635dc1312f4`, `f0c91b4d2578f5bf` | DEFERRED | All compile; missing target host ABI/visual/timing validation |
| Volumetric froxel rewrite | `volumetric_froxel_march.hlsli` arithmetic changes | DEFERRED | Finite-input assumptions and rounding need image/temporal validation |
| Fog tile bounds | LarpCity PR #2998 via Whiskey | IMPLEMENTED | Unsigned encoded guards and partial-grid coverage regressions; gameplay NOT TESTED |
| Sun tile shadow flags | Whiskey `by_hash.rs::SUN_TILE_PACK` | DEFERRED | Distinct from fog; no claim of complete black-square cure |
| WaveAnyTrue fast skips | Whiskey optimizer wave masks, lowering and profile rules | DEFERRED | Whole-wave semantic/partial-wave GPU tests needed |
| Per-hash RTX compiler profiles | Whiskey `by_hash/profiles.rs` and extensive optimizer | DEFERRED | Ada publisher measurements do not establish Blackwell occupancy |
| Unsigned scale zero guards | Aexis `emit/bitcode/opt.rs` | IMPLEMENTED | <=32-bit domain narrowed; signed/NaN/negative/subnormal counterexamples excluded |
| True async compute | VODKA `queues.rs` | IMPLEMENTED in base | Queue separation alone is not a critical-path result |
| Upload/compute dependency boundary | Whiskey `sends_boundary`, host coalesced sends | IMPLEMENTED | Preserves final lifetime fence/title marks; target timing pending |
| Narrower readback/resource waits | Whiskey host resource-touch heuristics | DEFERRED | Full fence/resource dependency audit needed |
| Barrier coalescing/scoping | Whiskey `barriers.rs`, host pending barriers | DEFERRED | Every recording path must flush correctly; GBV and timing needed |
| GPU_UPLOAD / direct VRAM writes | VODKA OPTIONS16, mapped heaps and fallback | IMPLEMENTED in base | Policy unchanged; no new upload claim |
| Alias pool packing | VODKA poolheap plus Whiskey layout changes | DEFERRED for new delta | Existing common-page/opaque-format restrictions retained |
| Live DXGI budgets | VODKA host/cardmem | IMPLEMENTED in base | F10 extends actual local/shared reporting |
| Pressure classification | ArgenLARP current-budget classification | IMPLEMENTED | Unit boundary checks; sustained runtime behavior pending |
| Idle scratch release | Aexis `Spare` low-water trim | IMPLEMENTED | Synthetic 6 MiB release; no gameplay VRAM claim |
| Committed frame surface priority | Aexis residency/resource | DEFERRED | Avoid placed-resource misuse and texture starvation |
| Texture quality under pressure | VODKA automatic band thinning reviewed | IMPLEMENTED correction in candidate | User choice preserved; pressure stability needs gameplay |
| Pipeline worker RAM/commit floors | VODKA existing make queue | IMPLEMENTED in base | No arbitrary worker increase/E-core default |
| EcoQoS | Whiskey/Aexis placement | DEFERRED | Windows 10 homogeneous 5700G; no relevant measured bottleneck |
| Cache free-space reserve | Whiskey `cache_space.rs` | IMPLEMENTED adaptation | Per-volume quota/rounded charges/hysteresis/unknown quota tests |
| Successful shader on publication error | Whiskey shader cache | IMPLEMENTED reimplementation | Failed destination, preserved old entry, real translation error tests |
| Cache compatibility | VODKA VSH1/version 2 | TESTED | Existing hits retained; compiler source change gets new keys; originals preserved |
| Pipeline fallback | VODKA host root/PSO retry | IMPLEMENTED in base | Retained; rejected replacement uses original translation |
| Low-space installation | Existing ArgenLARP transactions plus quota preflight | IMPLEMENTED | Expanded-member/download/backup staging preflight; failure rollback tests |
| Signed update manifest | Whiskey trust boundary; independent Ed25519 implementation | PARTIALLY IMPLEMENTED | Signature/identity/hash/size tests; publisher key provisioning BLOCKED |
| Atomic product self-update | Whiskey/Aexis installer reviewed | NOT IMPLEMENTED | Existing manual activation retained; catalog runtime rollback remains |
| Bourbon/Aexis launcher/theme/runner | Product-specific source | EXCLUDED BY DESIGN | ArgenLARP launcher remains authoritative |
| Work graphs/replay experiments | Whiskey extra modules/scripts | EXCLUDED BY DESIGN | No demonstrated production bottleneck; no new experimental API dependency |
| F10 pipeline/FG visibility, resolution restart, autosave | Existing 34-file ArgenLARP foundation | IMPLEMENTED | Independent UI flags preserved; focused regressions |
| F10 replacement/queue/memory facts | Candidate center rows | IMPLEMENTED | Read-only actual capability/state; no unsupported experimental switches |
| A/B/C/D native gameplay comparison | Required controlled workload | BLOCKED pending successful scene capture | No numbers inferred from builds, publisher claims or generated presents |
| Visual and sustained memory A/B | Required exact scenes/session | BLOCKED pending successful gameplay | No SSIM/PSNR/leak result fabricated |
| Both verified release ZIPs | Required exact tested pair | BLOCKED pending validation gates | No stable-ready declaration |

Status vocabulary applies to implementation/validation state. Text saying
**NOT TESTED** means there is no performance/gameplay measurement; it is not
silently converted into a successful test status.
