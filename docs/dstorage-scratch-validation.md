# Bounded DirectStorage scratch reuse

## Scope and provenance

Fork base: `bashhie/larp` default branch `integration/optimization` at `58f4dff`,
on official `larpcity/larp` main `9b3d8db`. This integrates eyyun's reviewed
[upstream PR 1544](https://github.com/larpcity/larp/pull/1544), preserving the
three original authorship records. The only rebase conflict was the appended
tests; the fork's newer tests and scheduler remain present.

The additional checks exercise actual file reads, a partial EOF, corrupt zlib,
short decoded output over a dirty buffer, nested checkout, concurrent budget
admission, full-budget progress and thread-exit accounting. Borrowed source
lifetimes are tied to the request. The imported allocation-only benchmark was
replaced with the replay below.

This is a fork integration of the existing scratch owner. It does not compete
with upstream PR 1544. PRs 3470 and 3906 also touch streaming buffers; their I/O,
worker, scheduler and other renderer changes are not dependencies of this diff.

## Relevant architecture and invariants

The layer translates the title's command lists (`list`, `draw`, `indirect`) and
preserves its render passes and barriers. `queue` resolves title dependencies;
`host` submits to graphics and compute host direct queues, plus a dedicated copy
queue for eligible immutable uploads (`queues.rs`). Copy completion, holds and
deferred retirement are separate from CPU buffer ownership.

Native mesh pipelines already exist in `pipeline/host.rs`; unsupported devices
are refused there. A compute fallback would need an actual geometry/shader ABI.
Native DXR already uses title geometry descriptions, packed-index/quantized-vertex
decoding, instance transforms, host-sized acceleration structures, sparse backing
and leases (`bvh.rs`, `rt.rs`). No replacement BVH format is needed for this work.
Depth twins, upscaler inputs and title pass tracking do not establish a universal
normal/material G-buffer contract. No new mesh, visibility, Hi-Z or AO pass is
justified by the available startup capture.

Memory already has distinct DXGI local/nonlocal figures, purpose-based lifetime
accounts (`hostmem`), budget policy (`cardmem`), D3D12MA texture heaps (`texheap`),
pageable title resources, and fence-aware upload arena reuse (`staging`). The
original worktree separately contains atomic reservation and profiling changes;
this branch preserves those without duplicating their interfaces.

Streaming follows `dstorage` enqueue/submit, bounded worker admission, source
read, optional zlib stage, BCPack decode or decoded-store lookup, destination
write, mip landing/upload and ordered completion. BCPack outputs remain BCn.
GPU copies use the existing upload buffers and fences. Source/intermediate CPU
scratch is no longer referenced after the synchronous decode/copy returns.
Returning that scratch therefore does not recycle GPU-visible staging memory.

Two independent TLS slots keep up to **4 MiB each**, with a checked CAS limiting
all workers' **idle retained capacity to 64 MiB**. A checkout removes its capacity
from that idle count; thread exit subtracts capacities still in TLS. Outliers
allocate for the request without evicting a warm slot. Full-budget admission
failure drops the returned allocation and never waits for space.

The 64 MiB ceiling is not a limit on all DirectStorage memory. Active source and
intermediate *lengths* are covered by the existing scheduler's staging gate
(32 MiB default, one oversize request permitted when empty). Reusable capacities
round up to powers of two, so active capacity can exceed charged length. The
decoded-store reader has its own up-to-8-MiB slot per worker; its writer queue,
BCPack record scratch, zlib state, validation output and GPU staging have separate
ownership. None is included in the 64 MiB idle-scratch claim.

Shader and pipeline ownership remains with Agent 1. There are no changes to
shader sources, DXIL, root layouts, blob keys, PSO scoping, queue synchronization,
DLSS/FSR/FG, configuration or menus. Cache impact: **NONE**. No new flags.

## Reproducible replay

After implementation and static review, run alone in an optimized build:

```text
cargo test --release -p larp-hle --lib benchmark_worker_scratch_file_reads -- --ignored --nocapture --test-threads=1
```

The test generates private synthetic files under the test process's temporary
directory and removes only those exact files. Set `TEMP`/`TMP` to an isolated
directory before running. It never opens the installation or user caches.

There are plain file reads and file reads followed by the actual zlib stage used
before BCPack. The latter uses valid RFC 1950/1951 stored blocks over known
synthetic bytes; no claim is made about title compression ratios. Both arms run
the same `read_into`/`inflate` routines, lengths and payloads. The fresh arm
matches the pinned parent's allocation and truncation behavior. The reuse arm
calls production `unpacked_source`. Every size's full output is compared before
timing, and every timed result is passed to `black_box` before being dropped.

Sizes cycle through 512 KiB, 1 MiB, 2 MiB and 768 KiB. One and eight workers run
128 measured requests each, following eight verified warmup requests per worker.
Fresh/reuse/reuse/fresh order is repeated twice on fresh worker threads. Workers
synchronize after warmup; wall time is the slowest worker's measured loop and
excludes file creation, warmup and thread launch. CSV rows report request p50,
p95, p99, variance and the sum of idle slot capacities sampled before thread exit.
The aggregate idle counter must return to zero after every arm.

For process-memory comparisons, run the same binary in separate processes with
the `benchmark_worker_scratch_fresh_memory` and
`benchmark_worker_scratch_reuse_memory` filters. Each repeats its arm four times
per workload/worker count. The existing external Windows process sampler records
private committed bytes and working set; these differ from vector capacity and
from DXGI residency. The library test uses Rust's system allocator, while the
application uses mimalloc, so gameplay performance still needs separate evidence.

These are warm OS-cache source/decompression replays, not storage-device
throughput, BCPack throughput, scheduler contention, GPU timings or game FPS.
There is no GPU submission in the replay. Native/upscaled/generated FPS and
gameplay frame-time changes remain unmeasured until a comparable scene is run.

## Validation results

Pending the post-review build, tests and replay. Raw results remain outside Git
in `evidence/agent2-*`. No game files, logs, caches or compiled artifacts belong
in the proposed commit.
