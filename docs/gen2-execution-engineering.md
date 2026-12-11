# Generation 2 execution and memory engineering

This continuation changes the active renderer paths in the existing dirty
checkout. It preserves the earlier VODKA adaptations, immediate recording as
the default, shader outputs, provider settings, caches and user data.

Base: `feat/argenlarp-runtime-center`,
`73bf4ab2060b9b1b0f05a7a65ff1d315be9ab6a0`.
The initial 288 modified/untracked files and both Git diffs were copied to
`C:\Users\Nico\AppData\Local\Temp\opencode\argenlarp-gen2-20261210-184623`.
The earlier 277-file snapshot was also found at the path recorded in
[the VODKA continuation](vodka-v052-engineering.md).

Other work continued in this shared checkout, including PSO scheduling, storage
scratch, RT preparation and mip-copy changes. Tests describe the combined
checkout; those independent edits are not attributed to this session.

## CPU execution

| Status | Original and bottleneck | Integrated implementation and files |
| --- | --- | --- |
| TESTED | Snapshot/merge workers wrapped each boxed job in a second boxed closure, locked a completion counter for every job and scanned/retained the batch vector at every claim. A caller could keep executing unrelated work after its own batch finished. | `crates/larp-gpu/src/shadow.rs`, `shadow/worker.rs`: one completion account per batch, four-job claims, atomic completion, round-robin batches, a bounded 64-batch backlog and caller assistance restricted to its own batch. Worker panic/cancellation drains ownership and propagates failure to the caller after completion. |
| TESTED | Deferred submission assistance searched and removed recordings from a global queue. Translated word streams stayed allocated until close; colliding recent-reference entries could acquire duplicate COM pins. | `crates/larp-gpu/src/list/thin.rs`, `list/thin/tests.rs`: atomic exclusive runner claims, 256 queued tokens, four chunks per turn, producer backpressure at 1 MiB, per-recording reference deduplication and immediate bounded recycling of words/reference/upload metadata after replay. Enhanced-barrier headers use bounded stack arrays. |
| TESTED | Every removal from the held operation vector shifted all later operations. Each drain pass allocated a new copy of the waiting queue list. | `crates/larp-gpu/src/queue.rs`: FIFO deque and reusable pass storage. Native submission boundaries, fence rewinds, PIX ordering and queue destruction synchronization remain intact. |
| TESTED | Each mip upload submission allocated vectors/maps for resolution, barriers, owners and dependency waves. | `crates/larp-gpu/src/host.rs`, `host/mip_batch.rs`: thread-local leased scratch with retained capacity, independent storage on reentrancy, reset dependency state and capacity limits after large loads. Cached scratch retains no resource or `Hosted` owner. |

Completion uses acquire/release ordering and a mutex-paired final notification
to prevent lost wakeups. Queue and driver locks are released before guest COM
destruction. Deferred chunks transfer uploads to the native list and pins to
recording ownership before their storage is recycled. Every split native part
still receives its own shared pin owner; dropping a later part cannot release
objects referenced by an earlier part.

Regression coverage includes concurrent callers executing each job exactly once,
blocking completion, worker panic, dropped claims, cancelled queued batches,
exclusive recording claims, colliding COM references, copied barrier arguments,
chunk abandonment, independently retained split parts, reused dependency waves
and reentrant scratch.

## GPU allocation and memory

| Status | Original and bottleneck | Integrated implementation and files |
| --- | --- | --- |
| TESTED | Placed-buffer heap selection scanned each heap's address-ordered holes. Even a single free range required tree operations. Concurrent creators could install heaps after another creator supplied room. | `crates/larp-gpu/src/heaps.rs`, `heaps/ranges.rs`: inline single-range storage, address map for fragmented coalescing, size index after eight holes, best-fit selection for indexed heaps, stable heap indices, free-index reuse, constant-time spare tracking and a recheck after driver allocation. Invalid overlapping/overflowing returns leave both indexes unchanged. |
| TESTED | Placement reservations consumed the snapshot even when allocation failed; refreshing the snapshot erased in-progress reservations. Copy placement and texture growth did not share all other local allocations. DXGI was queried at least once per frame. | `crates/larp-gpu/src/cardmem.rs`, `hostmem.rs`, `shadow.rs`: RAII placement reservations, commit/rollback, pending reservations retained across refreshes, observed growth across local backing allocations and a 50 ms system query cadence. Pressure classes use budget-relative thresholds, hysteresis and shared-memory growth. |
| TESTED | Reusing a full upload arena searched all arena slots; retaining spares depended only on idle time. | `crates/larp-gpu/src/staging.rs`: fence-ordered reusable arenas, generation validation for recycled indices, free-slot stack and retention of at most two completed spares beyond the current arena. Pressure can release completed spares immediately. Allocation remains outside each owning subsystem lock. |
| IMPLEMENTED | One empty heap of every kind and all idle matching frame-generation copies could remain retained during pressure. | `heaps.rs`, `dlssfg.rs`, `dlssfg/copies.rs`, `host.rs`: the existing sweep reclaims empty heap spares and duplicate idle frame-generation copies under pressure. One idle frame-generation input remains warm. Busy copies retain recording/GPU/presenter owners and are never overwritten. |

Required resources are not refused by the new budget policy. No texture-detail,
resolution, ray-count, upscaler or frame-generation setting is changed. The
existing explicit copy-placement fallback remains available. No fixed hard cap
is imposed on uploads that are still needed by queued work.

Allocator tests exercise 128,000 randomized allocation/return steps, overlap and
overflow rejection, coalescing and fragmentation. Budget tests cover concurrent
reservations, rollback, commit, double-count avoidance, cross-pool growth and
refresh during allocation. Upload tests preserve waiting pieces and delayed
fences under pressure. Frame-generation tests preserve all busy owners.

The explicit native test is
`heaps::hardware_tests::placed_buffer_reuse_preserves_gpu_copy_data_and_alignment`.
It copies patterned data through placed upload, local and readback buffers over
three reuse cycles, waits on a fence, checks both results and alignment, and
checks D3D12 debug-layer errors. The test and the upload tests use the existing
Agility SDK 620 fixture through `host/wait_test_support.rs`.

## Shaders and pipelines

| Status | Original and bottleneck | Integrated implementation and files |
| --- | --- | --- |
| TESTED | All shared shader-container requests took one exclusive mutex, including hits from parallel PSO workers. | `crates/larp-gpu/src/pipeline.rs`, `pipeline/interner.rs`: 32 shards with concurrent readers, a second lookup under the write lock on misses, full 256-bit content identity plus shader stage, one shared container and one set of translation cells. Inspection samples the shards without waiting. |
| TESTED | Blob publication bounded payload bytes but could retain arbitrarily many tiny entries. Shutdown polled a separate queue counter. | `crates/larp-gpu/src/pipeline/blobs.rs`, `pipeline/blobs/queue.rs`: a 4,096-entry bound in addition to the byte budget, reservation-owned job counts, and a condition-variable drain using the same account and original two-second shutdown deadline. |

Translation, replacement fallback, compiler configuration and binary identity
remain as implemented before this batch. The shader interner does not introduce
an alternative translation/cache path. Concurrent hit/miss tests check pointer
identity, full-digest distinctions, stage separation and bounded inspection.
Publication tests cover tiny jobs, flush completion and timeout without
releasing live reservations.

This batch is **Cache: NONE**. It changes neither translator sources nor shader
cache encoding/keys nor native blob scope. The PR #376 per-adapter, per-driver,
per-PIX invariant remains covered by
`legacy_windows_blobs_are_ignored_and_incomplete_identity_reuses_only_memory`.
No cache files, settings or saves were deleted or migrated.

## Measurements

`tools/gen2-cpu-bench.rs` compiles with `rustc --edition 2024 -O` and includes the
production interner and range allocator directly. CSV evidence is retained
outside the repository with the snapshot. These are synthetic CPU metadata
workloads on the local Ryzen 7 5700G, not frame-time or FPS measurements.

| Same workload | Previous ms | Current ms |
| --- | ---: | ---: |
| Shader lookup, 1 thread, 40,000 requests | 1.468 | 1.969 |
| Shader lookup, 8 threads, 320,000 requests | 66.254 | 5.381 |
| Shader lookup, 16 threads, 640,000 requests | 114.024 | 9.246 |
| Free-space miss, 16 holes, 100,000 requests | 1.913 | 0.164 |
| Free-space miss, 1,024 holes, 100,000 requests | 137.395 | 0.259 |
| Single-hole allocate/return, 100,000 cycles | 5.702 | 0.556 |
| Held FIFO drain, 4,096 operations | 8.613 | 0.021 |
| Held FIFO drain, 16,384 operations | 373.661 | 0.071 |

Single-thread interner hits regress slightly; the benefit is parallel lookup
throughput. The original two-index allocator experiment regressed single-hole
reuse; the retained implementation uses inline storage and was remeasured.
No claim is made about native FPS, generated FPS, GPU execution time, p99 frame
time, dedicated/shared memory reduction or process peak memory from these tests.

The existing CSV profiler gains deferred handoff/claim/backlog metrics, refresh
claim/job counts and memory target/observed-growth/reservation/pressure/snapshot-age
fields. Missing snapshots remain empty values. Counters in job paths are enabled
only when profiling is enabled; sampling uses nonblocking locks.

## Validation and remaining scope

Hardware found: Ryzen 7 5700G (8 cores/16 threads), approximately 32 GiB RAM,
RTX 5060 Ti 8 GiB, driver 621.47, Windows 10 Pro 19045, NVMe SSD and SATA HDD.
SSE4.2, AVX, AVX2 and FMA were detected; no new ISA requirement was introduced.
No second test machine is connected.

The fresh initial GPU baseline passed **498 tests, 0 failed, 35 ignored**.
After the first execution rewrite: **511 passed, 0 failed, 35 ignored**.
The completed workspace run passed, including **551 GPU tests**, **55 format
tests**, **353 HLE tests** and the shader source-registration test. Both prior
retirement failures and the native root-signature fixture passed in that run.
The subsequent GPU run passed **554 tests, 0 failed, 42 ignored**. The native
placed-buffer test passed, and an explicit rerun with `LARP_D3D12_DEBUG=1`
confirmed the debug layer was active with no error/corruption messages. Both
ignored upload-arena hardware tests were then explicitly executed and passed.
Native queries reported resource binding tier **3**, DXR **1.2**, shader model
**6.9**, approximately **7.71 GiB** physical VRAM and a **6.96 GiB** DXGI local
budget at the test's snapshot. Ignored tests that were not explicitly run remain
unverified.

Static/build checks completed:

- **TESTED:** `cargo check --workspace --locked --features diagnostics,deferred-lists,xess`.
- **TESTED:** `cargo clippy --locked -p larp-gpu --features diagnostics,deferred-lists,xess --lib --tests`. Existing warnings remain; this is not a warning-free workspace.
- **TESTED:** `cargo build --release --locked -p larp --features deferred-lists,xess`.
- **TESTED:** rustfmt checks on this session's Rust files and `git diff --check`.
- **BLOCKED:** workspace-wide `cargo fmt --all -- --check` reports formatting differences in independently edited XMA, resource migration, module-list and reset-test files. Those unrelated changes were preserved.

The validated release was copied outside the source tree for game testing;
SHA-256 `F1AA8EEE25267C89E9FABAC9F72F2D481C37D4243E3D237239B676BDAE8878FD`.
The immediate run initialized the D3D12 renderer on the RTX 5060 Ti. It uses a
copy of existing test saves/settings and the existing compatible cache directory.
Gameplay validation is recorded separately from renderer initialization.

**PARTIALLY IMPLEMENTED:** the broad Generation 2 mission. These changes improve
specific execution, allocation, preparation and reuse paths; they do not replace
every renderer subsystem. True compute-queue conversion, predictive streaming,
new DXIL transforms, new DXR algorithms and XeSS frame generation are
**NOT IMPLEMENTED** here. The independent PSO/RT/storage work in the shared
checkout remains preserved. Two-machine compatibility and game performance
comparison remain **BLOCKED** without controlled workloads on those machines.
Deferred recording remains **IMPLEMENTED**, opt-in via `deferred-lists` and
`LARP_DEFER_LISTS=1`; automated tests alone do not enable it by default.
