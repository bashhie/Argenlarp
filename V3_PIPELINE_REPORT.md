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

Blank/unavailable operations in the CSV are `NOT VERIFIED` rather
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

TESTED incremental behavior across builds: the final runtime used the earlier
candidate's disposable BALANCED cache, retained all 13 compute blobs, created
zero PSOs and wrote zero pipeline entries. Preparation took 111 ms, including
12 ms of pipeline work and 2.432 ms of checksum reads. The 127 successful
translations remained reusable; one pre-existing unsupported shader was retried.
Driver restores are separately counted as zero in this offline operation.

The final sample's 13 cold compute creations published 13 entries. A normal
warm BALANCED/FULL run retains 13/13 (100%) compatible compute blobs without
creating them. FULL additionally reuses 96 of 114 graphics-check roots (84.21%),
with 18 roots created. Successful shader entries hit 127/127; across all distinct
inputs the warm hit ratio is 127/128 (99.21875%) because the failed translation
does not produce an entry. The extra 13 compute-path shader cache lookups raise
the reported lookup counts to 140 hits/1 miss; they are not 141 distinct shaders.
No new concurrent duplicate-request count is available.

TESTED final comparison: 128 identical extracted containers, one worker, separate
disposable cache per implementation/profile, alternating before/after order.
Five warm FAST pairs and fifteen warm BALANCED/FULL pairs are retained alongside
the six first-run samples: 76 measurements. No game was launched. The first five
pairs overlapped the bounded launcher build; ten follow-up BALANCED/FULL pairs
ran after builds finished, retaining every earlier sample. Both builds translated
127/128 inputs and retried the same unsupported input. Driver-global caches were
preserved, so disposable cold means application-cache cold only.

| Profile | Baseline warm median (range), ms | V3 warm median (range), ms | Median preparation reduction | Pipeline worker median, baseline → V3 |
|---|---:|---:|---:|---:|
| FAST | 111 (107–116) | 109 (100–115) | 1.80%; within variation | 0 → 0 ms |
| BALANCED | 125 (110–142) | 113 (102–128) | 9.60% | 15 → 12 ms |
| FULL | 256 (249–298) | 241 (236–308) | 5.86% | 157 → 145 ms |

The paired median preparation reduction is 10 ms for BALANCED and 16 ms for FULL.
A seeded 10,000-resample paired bootstrap gives 95% median intervals of 8–16 ms
and 15–18 ms respectively; pipeline-worker intervals are 3–5 ms and 11–16 ms.
BALANCED improves in all fifteen pairs; FULL in fourteen, with the earlier 308 ms
V3 outlier retained. These support a small sample-level offline improvement,
not a significant full-game startup or FPS claim. Whole-process medians are
1,813.742 → 1,813.058 ms for BALANCED and 2,012.073 → 1,911.808 ms for FULL;
100 ms OS sampling/poll cadence limits those process-wall measurements.

Single disposable-cold preparation samples (baseline → V3): FAST 7,742 → 7,426 ms;
BALANCED 7,506 → 10,874 ms; FULL 7,852 → 8,148 ms. V3 cold compute preparation
does additional gameplay-compatible publication work. These single runs have no
cold-cache speedup acceptance. Standalone shader compilation, DXIL validation,
descriptor preparation, runtime warmup, peak VRAM and first-gameplay hitches
remain NOT VERIFIED. No total-game pipeline precompilation speedup is established.
