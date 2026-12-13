# V3 pipeline preparation

The baseline observed during this task used selective startup, 4,050 previously
drawn keys, seven initial workers and a two-worker in-world cap. It eventually
drained 6,229 jobs, retaining 2,682 compute and 3,538 graphics preloads. The
render-phase hold logged **1,392,255 ms**, 5,861 jobs queued at its start, zero
blob pass-overs and zero manifest skips. This single uncontrolled startup is
not a matched V3 timing comparison.

IMPLEMENTED: compute preparation now calls the existing gameplay pipeline
builder and blob store instead of the generic synthetic host checker. Shader
replacements, fallback behavior, root signature, shader bytes and NVIDIA
sampler-place identity therefore match gameplay. Adapter instance/vendor/device,
driver and PIX scope stay unchanged. Invalid input is rejected before touching
replacement state. PSO and shader outputs are not changed by this preparation
integration. Existing full graphics state remains in graphics blob identity;
generic graphics checks are not represented as cached gameplay graphics PSOs.

The first measured implementation recreated resident compute PSOs on every
offline run. It restored 13 scoped PSOs but regressed warm BALANCED preparation
from 142 ms to 743 ms median and FULL from 307 ms to 869 ms. That behavior was
replaced before packaging. The final offline path hashes each existing scoped
payload and retains it without constructing another resident PSO. Missing or
damaged entries still use the gameplay builder and atomic publisher. A private
thread-local guard confines this decision to offline compute preparation and
restores its state after panic; gameplay still requires driver creation and
fallback. Separate counters distinguish retained blobs from driver PSO restores.

IMPLEMENTED: per-worker graphics checks retain up to 32 roots. The exact key
includes stage visibility, constant counts, the sorted union of root CBV/SRV/UAV
bindings, sampler order and all ten sampler fields with exact float bits. The
worker uses one Host/device throughout its lifetime. Entries are released on
worker exit; no new global lock or gameplay-frame lookup is added. Every generic
graphics check still reaches D3D12. Tests distinguish different sampler, visibility and
binding layouts and equivalent sorted root-view unions.

Existing runtime deduplication remains: immutable shader containers share by
full content hash; pending PSOs share by their existing pipeline key; queue
claims and waiter notifications retain the original ownership. Concurrent
shader discovery already emits each distinct container once. V3 adds no second
deduplication map and claims no new avoided-request total without telemetry.

| Profile | Existing selection retained | V3 additional behavior |
|---|---|---|
| FAST | Translate every discovered distinct shader; no PSO checks | Same shader work |
| BALANCED | Compute and shaders from uncovered prior graphics draws | Validate retained compute blobs or create/publish missing ones; selected graphics roots reuse |
| FULL | Host checks for all successfully translated stages | Same incremental compute preparation; graphics roots reuse |

The worker budget remains bounded by CPU and physical/commit headroom, with
existing AMD compiler gating. The benchmark uses one worker and disposable
caches. It never clears the original cache or the driver's global cache. No
Intel hybrid-core scheduling policy is introduced for Ryzen.

Measurement details and acceptance are appended after the final candidate
benchmark. Blank/unavailable operations in the CSV are `NOT VERIFIED` rather
than zero. Shader translation worker time includes cache decode and translation;
it is not standalone DXC or DXIL validation time. Root/PSO worker durations are
separate, and cumulative worker time is not wall time. Runtime PSO creations,
restores, cache reads, publication and published entries come from the existing
blob counters. OS read/write transfer counters are sampled lower bounds,
including cached I/O, and are not physical SSD traffic. VRAM peaks and first
gameplay hitches need a controlled candidate session.

Shader translation cache identity and format are unchanged by the V3 work.
Unchanged translations remain reusable across product-version and F10 changes.
The existing warm manifest hashes the executable conservatively and is
invalidated by a new binary; compatible content-addressed scoped PSO blobs
remain available. This change does not weaken that identity to fabricate hits.
The original 272,814-file / 16,545,481,379-byte cache's final prior verification
matched all files; this task does not rewrite it.
