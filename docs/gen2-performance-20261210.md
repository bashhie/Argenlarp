# Generation 2 performance continuation — 2026-12-10

This batch continues the existing working tree on `feat/argenlarp-runtime-center`,
HEAD `73bf4ab2060b9b1b0f05a7a65ff1d315be9ab6a0`. It is a partial advance across
six execution subsystems, not completion of the entire performance backlog.

## Starting point and references

- **TESTED**: Git branch, exact HEAD, staged/unstaged changes, untracked files,
  processes, existing artifacts, hardware and previous logs were inspected.
  The index was empty. The preserved starting tree had 290 modified/new files.
- The earlier 277-file snapshot exists at
  `C:\Users\Nico\AppData\Local\Temp\opencode\argenlarp-v052-20261210`.
  The additional preservation snapshot, SHA-256 manifest, diffs, benchmark
  harnesses and verification logs for this continuation are at
  `C:\Users\Nico\AppData\Local\Temp\opencode\argenlarp-gen2-sol-20261210-185348`.
- GitHub's latest VODKA release and default-branch head were checked directly:
  [v0.5.2, `9ce1d887eb00ee79cb7f100540f69634b7e74a04`](https://github.com/skuza-oss/vodka/releases/tag/v0.5.2).
  Its deferred recording, owned pins/uploads, bounded PSO publication, shared
  bindings, replacement retry, FG copies and compaction fixes are already in
  this checkout; see [the integration record](vodka-v052-engineering.md).
- DropItLikeItsHot has advanced from the previously reviewed `2d97f5b` to
  [1.3.1, `39c04ba7b2cabd6971f32f08efd8ad11f4d40781`](https://github.com/RicerBoy/DropItLikeItsHot/commit/39c04ba7b2cabd6971f32f08efd8ad11f4d40781).
  The new BC7 BMI2 source and mip-submission diagnostics were inspected.
  Its experimental BC7 decoder was not imported; the existing AVX2 rANS decoder
  remains the integrated implementation. No unvalidated shader pack was copied.
- The earlier GPU rerun did finish: `workspace-tests-final.log` reports
  **498 passed, 0 failed, 35 ignored**. The three earlier failures are documented
  in the preceding log: two retirement waits and the missing Agility fixture.
- Other sessions were editing this working tree and using its build directory.
  Their memory budgeting, deferred recording, upload arenas, heap pooling and
  shader-interner work was preserved. Combined-suite totals include their tests;
  those implementations are not attributed to this batch.

## CPU — scheduler, worker system and PSO preparation

**IMPLEMENTED**: `crates/larp-gpu/src/pipeline/make.rs` and new
`crates/larp-gpu/src/pipeline/make/queue.rs` replace the actual queue used by
`start`, `bump`, foreground `claim` and worker `next`.

Originally three `VecDeque<Arc<Pending>>` lanes retained obsolete entries after
promotion/foreground claims, and every urgent bump added another Arc. The queue
had no generation to distinguish a stale token from a newly queued warmup cycle.
Pressure-throttled workers slept even when active rendering needed another PSO.

The final implementation keeps contiguous FIFO lanes with generation-checked
tickets, one urgent ticket per pipeline generation, geometric compaction of dead
tickets and release of oversized idle queue capacity. Repeated urgent bumps keep
their existing urgent order. Work still runs requested first, then compute, then
graphics; normal lane insertion stays FIFO. The existing mutex orders all state
changes, and only one worker or foreground claimant owns a compilation.

Paused speculative workers can take requested work immediately through the same
condition variable. A shared 100 ms Windows commit sample replaces repeated
system queries from compiler workers and blob publishers. Existing pressure
hysteresis and background concurrency limits remain in force. No new environment
variables or worker-count switches are introduced.

Rust preparation panics are caught per job. Failure is published and waiters are
woken only if the same maker still owns that generation's active work. A warmed
pipeline's successor cannot be failed by a departing worker. Foreground claims
clear the old maker's priority identity. Native device-removal/error handling
continues through the existing paths; this does not catch arbitrary driver SEH.

Regression coverage includes bounded repeated promotions, stale-generation FIFO,
queue capacity reclamation, a 16-thread worker/foreground claim race, requested
work during pressure, old-maker identity, shared commit-sample expiration and
failure notification to a blocked render waiter. A first linked-node design was
discarded after its microbenchmark showed excessive common-path overhead.

## GPU — mip barriers and submission preparation

**IMPLEMENTED**: `crates/larp-gpu/src/host.rs`,
`crates/larp-gpu/src/host/mip_batch.rs`, new
`crates/larp-gpu/src/host/mip_batch/self_copy.rs` and
`crates/larp-gpu/src/host/mip_batch/self_copy/hardware_test.rs`.

The earlier same-resource path transitioned/restored two subresources for each
copy, issuing each transition separately. The new recorder groups adjacent copies
whose subresources have compatible source/destination roles. A write-to-read or
read-to-write dependency ends the group before its transitions move. Small mip
indices use bit masks; large array/plane indices use sparse metadata. Identical
source/destination copies remain no-ops. Every changed subresource returns to its
original state before the next group or outer whole-resource transition.

The recorder is integrated into the existing submission and its reusable scratch,
not a second command path. Scratch capacity is bounded, and cached barrier
records are cleared before their native resources can be released. Texture and
upload ownership, queue ordering and retirement stay with the existing mip drain.

**TESTED**: exhaustive short copy sequences, actual data-dependency equivalence,
high subresource indices, source-transition deduplication and oversized metadata
reclamation. A 32-destination repeated-source example needs **2 barrier calls and
66 transitions**, versus **128 calls/transitions** in the earlier path when both
roles require transitions. This is a structural example, not measured GPU time.

**TESTED**: the native D3D12 test copied real six-slice texture data through both
COPY_DEST and COPY_SOURCE resting states. All **384 pixel bytes** matched the
sequential reference; the debug layer reported no error/corruption messages and
the device remained valid. This is hardware validation, not gameplay validation.

## GPU — ray-tracing preparation and uploads

**IMPLEMENTED**: `crates/larp-gpu/src/rt.rs` and new
`crates/larp-gpu/src/rt/prepare.rs`.

Each build previously scanned the complete batch for its next scratch address:
quadratic work at the existing 4,096-build limit. Scratch addresses are now sorted
and deduplicated once, then searched for their strict successor. The algorithm
preserves duplicate/zero-address behavior, alignment checks and clamping to the
owned buffer's end. Complexity changes from O(n²) to O(n log n).

Every TLAS previously allocated and copied both arrays of the same immutable
BLAS mapping. Consecutive TLAS preparations now reuse an upload for the exact same
`Arc<Live>` snapshot. Each distinct snapshot places its mappings and offsets in
one checked, aligned upload allocation; partial allocation failure never publishes
addresses. Empty tables have initialized placeholder storage. A changed BLAS
snapshot always gets new data. GPU upload storage still belongs to the native
list, while each TLAS retains its existing BLAS resources, ranges and holds.
No cross-list or cross-queue upload reuse is introduced.

**TESTED**: all short scratch-address sequences against the original search,
overflow/buffer-end boundaries, table layout bounds, exact-identity reuse and
failed-upload isolation. Existing compaction eligibility and build synchronization
were preserved. End-to-end DXR timings/visual validation remain outstanding.

## GPU — streaming completion accounting

**IMPLEMENTED**: `crates/larp-gpu/src/mips.rs` and new
`crates/larp-gpu/src/mips/coverage.rs`.

Every storage completion previously built a temporary Vec of intersecting tree
nodes under the global mip lock, removed them, then inserted a merged node. The
new coverage representation stores the contiguous completed prefix inline and
allocates tree nodes only for fragments ahead of a gap. Ordered completions need
no coverage-node or temporary-vector allocation. Out-of-order completions merge
nodes directly. Added bytes and true overlap remain distinct from mere adjacency.

The existing `landed` path still validates request bounds and failure state,
holds the destination buffer and detiles only after every byte has landed.
No speculative prefetch, dropped request, texture-quality change or early upload
was introduced. Tests compare 65,024 arbitrary completions with a byte oracle,
plus ordered, overlapping, adjacent, duplicate and maximum-address cases.

## CPU/GPU — fence synchronization

**IMPLEMENTED**: `crates/larp-gpu/src/fence.rs` and new
`crates/larp-gpu/src/fence/waiters.rs`.

Each signal previously scanned/retained all registered event waiters. A min-heap
now indexes events by threshold: an unreached signal checks its minimum once,
and reached events are removed individually. Existing fence locking still orders
registration, value publication, Win32 event delivery and null-event waits.
Fence rewinds, repeated event handles and duplicate registrations are preserved.
Registration costs O(log n), versus amortized O(1) for the earlier Vec; signals
that reach no event cost O(1), versus the earlier O(n) scan.
No event is delivered after releasing the registration lock, so callers cannot
re-register/close a completed handle ahead of its actual notification.

**TESTED**: duplicate handles, threshold boundaries, rewinds and 20,000 mixed
registrations/signals against the previous Vec behavior; the existing native
Win32 event and null-event concurrency tests remain enabled.

## Memory — command allocator reclamation

**IMPLEMENTED**: `crates/larp-gpu/src/allocators.rs`, new
`crates/larp-gpu/src/allocators/cache.rs`, and the existing sweep in `host.rs`.

The free allocator pool previously retained its maximum command-storage count
until exit. Reset allocators now have idle timestamps, reuse the most recent
entry of the correct kind, expire after five idle seconds, and expire after
250 idle milliseconds under existing card-memory pressure. The sweep runs at
its existing cadence and skips a contended pool. It extracts values before
destroying COM objects; it never resets or destroys under the pool mutex.

Only allocators already reset and returned by the existing lease protocol enter
this cache. Recording/in-flight lists and allocators still held by thread-local
frame ownership remain protected. This does not reclaim active/TLS allocators or
claim a measured byte saving for driver-private command storage.

**TESTED**: kind isolation, LIFO survivors, out-of-order return timestamps, normal
and pressure expiry, clock boundaries, preservation of leased/taken values and
deferred destruction outside the cache extraction.

## Measurements and limits

Optimized CPU microbenchmarks ran once per implementation revision on Ryzen 7
5700G (8 cores/16 threads), 32 GB RAM, Windows 10 Pro 19045, RTX 5060 Ti 8 GB,
driver 621.47. The machine also runs other applications/sessions. They compare
the same synthetic input in one executable and are not frame-time/FPS results.

| Operation and workload | Previous | Final algorithm |
| --- | ---: | ---: |
| Ordered storage completions: 10,000 buffers × 64 chunks | 43.647 ms | 2.218 ms |
| DXR scratch: 64 addresses × 1,024 batches | 1.665 ms | 0.851 ms |
| DXR scratch: 256 addresses × 256 batches | 6.559 ms | 0.675 ms |
| DXR scratch: 1,024 addresses × 64 batches | 23.808 ms | 0.755 ms |
| DXR scratch: 4,096 addresses × 16 batches, including sorting | 94.465 ms | 0.819 ms |
| Unreached fence events: 4,096 waiters × 20,000 signals | 39.004 ms | 0.010 ms |
| PSO queue: 4,096 pipelines × 128 rounds, no bumps | 3.745 ms | 4.703 ms |
| PSO queue: same, one bump per promoted pipeline | 10.537 ms | 16.349 ms |
| PSO queue: same, 16 bumps per promoted pipeline | 28.121 ms | 15.413 ms |

The PSO queue has a measured tradeoff: generation validation/compaction costs
more in the simple/promotion-only cases and bounds retained tickets/repeated
bumps. No universal scheduler throughput gain is claimed. The fence case
deliberately stresses a large set of unmet waiters; it does not represent typical
per-frame savings. Dedicated/shared VRAM, peak process memory, GPU utilization,
shader compile time, p99, native FPS and generated FPS have no comparable game
A/B measurements for this batch.

## Cache, compatibility and remaining scope

**Cache: NONE** for these edits. Translator sources, replacement shaders,
shader-cache keys/encoding and native adapter/driver/PIX blob namespaces were not
changed. Existing compatible shaders, blobs, catalogs, game saves, settings,
snapshots, logs and build artifacts were preserved. `pipeline.rs` only received
missing diagnostics-gated imports needed by the concurrent interner change.

Deferred recording remains opt-in with `deferred-lists` plus
`LARP_DEFER_LISTS=1`; immediate recording remains default. Split native parts
retain their independent pins. DLSS, FSR, Streamline, Reflex and XeSS SR paths
were retained. **NOT IMPLEMENTED**: XeSS frame generation, conversion to native
compute queues, compiler transforms, cross-frame DXR upload caching, new residency
policy and predictive asset streaming. **PARTIALLY IMPLEMENTED**: the overall
Generation 2 mission; additional game profiling is required before selecting
further architectural changes.

## Final validation

Intermediate combined GPU suite: **541 passed / 0 failed / 40 ignored**;
later intermediate suite: **554 passed / 0 failed / 42 ignored**. The native
same-texture readback test passed separately. Three optimized CPU microbenchmarks
and 12 standalone algorithm tests passed.

- **TESTED**: `cargo clippy --workspace --locked --features
  diagnostics,deferred-lists,xess --all-targets` completed with exit 0.
  Existing warnings remain; this is not a warning-free claim.
- **TESTED**: `cargo build --release --locked -p larp --features
  deferred-lists,xess` completed with exit 0. Release SHA-256:
  `F1AA8EEE25267C89E9FABAC9F72F2D481C37D4243E3D237239B676BDAE8878FD`.
- **TESTED**: targeted rustfmt checks for the files in this batch passed.
  Whole-workspace formatting has unrelated existing/concurrent differences,
  recorded in `format-check.log`; they were not broadly rewritten.
- **TESTED**: renderer initialization in another session's immediate-mode test
  process, whose executable SHA-256 exactly matches this release. Its launch
  record and logs at `argenlarp-gen2-20261210-184623\game-immediate` show the
  RTX 5060 Ti device, wave32, DXR tier 1.2, resource tier 4, mesh support,
  1920×1080 presentation and pipeline warmup. This process and its isolated
  save/config data were left untouched. A white startup capture alone does not
  establish correct world rendering.
- **BLOCKED**: independent immediate/deferred gameplay comparison while the
  other session owns the active game. **VERIFIED IN GAME** is not claimed.
- **BLOCKED**: a second physical machine and wave64 AMD gameplay validation are
  unavailable in this session. WARP is not a second hardware machine.

- **TESTED**: the final `cargo test --workspace --locked --features
  deferred-lists,xess -- --quiet` completed with exit 0: **1,250 passing tests,
  0 failures, 66 ignored**, plus 6 passing isolated child-process assertions.
  This includes **555 GPU**, **55 format**, **353 HLE**, **61 shader** unit tests,
  the shader source-registration check and the formerly failing retirement/root
  fixture tests. Ignored tests are not counted as passing.
- **TESTED**: `native_same_texture_copy_waves_match_sequential_bytes` was rerun
  explicitly after strengthening its two resting-state inputs; it passed with
  correct bytes, no debug-layer errors and no device removal.
- **TESTED**: `native_windows_compute_blob_dispatch` passed explicitly. Cold and
  warm PSO dispatch readbacks matched all **64 words** and the warm PSO accepted
  its scoped disk blob on the first attempt. Only the fixture's own new cache
  directory was removed by that test.
- **TESTED**: `cargo check --workspace --locked` without experimental features
  completed with exit 0, covering the default build as well.

| Subsystem | Implementation | Automated validation | Game validation |
| --- | --- | --- | --- |
| PSO scheduler, priority and failure handling | IMPLEMENTED | TESTED | BLOCKED |
| DXR scratch and table uploads | IMPLEMENTED | TESTED | BLOCKED |
| Mip copy barrier waves | IMPLEMENTED | TESTED, including D3D12 readback | BLOCKED |
| Streaming completion coverage | IMPLEMENTED | TESTED | BLOCKED |
| Fence event indexing | IMPLEMENTED | TESTED | BLOCKED |
| Idle command allocator reclamation | IMPLEMENTED | TESTED | BLOCKED |
| Renderer initialization, exact release hash | IMPLEMENTED | TESTED | PARTIALLY IMPLEMENTED |
| End-to-end performance and long-session stability | PARTIALLY IMPLEMENTED | PARTIALLY IMPLEMENTED | BLOCKED |

No subsystem is marked **VERIFIED IN GAME**. There are no comparable native/
generated FPS, dedicated/shared-memory or GPU-time deltas for this batch.
