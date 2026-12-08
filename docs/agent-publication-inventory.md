# Completed agent work recovered for fork review

The 2026-12-08 publication audit inspected branches, commits, reflogs, worktrees,
the separate unchanged upstream checkout, both coordination records and the
preserved investigation evidence under `larp-workspaces`. The authorized
destination is `bashhie/larp`. Its current remote default/integration base is
`integration/optimization` at `58f4dfff2863b30f672843e8ecc65922d5b92295`, based on
official `larpcity/larp` `9b3d8db`. During publication GitHub confirmed external
merges of PRs 1–4 and newer upstream changes, advancing integration to
`4344eb13a60549b5626cba19cfca580717634756`. The remaining cache work is published
on that current compatible base. The repository now redirects to
`bashhie/Amerilarp`.

## Publication units

| Work | Branch / recovered source | Review and integration |
| --- | --- | --- |
| Shader miss result ownership, cache tests, synthetic dispatch and fixture corrections | `perf/shader-pipeline-optimization`; runtime correction `6147b6f` republished as `30fd4cd` | The PR containing this document; target `integration/optimization`, Cache: FULL |
| Root description sharing before serialization | `feature/root-signature-sharing`, `5e3cf86` | [Fork PR 2](https://github.com/bashhie/larp/pull/2), target `integration/optimization`, Cache: NONE |
| Resource/pipeline telemetry and summary tool | `feature/resource-profiling`, `4ceab84` | [Fork PR 3](https://github.com/bashhie/larp/pull/3), stacked on root-sharing; merge that first, then retarget to integration; Cache: NONE |
| Atomic VRAM snapshot admission | `fix/atomic-vram-budget-reservations`, `d58d51c` from `7d35581` | [Fork PR 4](https://github.com/bashhie/larp/pull/4), target `integration/optimization`, Cache: NONE |
| Agent 2 bounded DirectStorage scratch reuse and mimalloc replay | `perf/rendering-resource-optimization`, `83eca89` | [Fork PR 1](https://github.com/bashhie/larp/pull/1), target `integration/optimization`, Cache: NONE |

Independent implementations have separate PRs. The profiler consumes root reuse
counters. Agent 2's standalone Windows 10 shader fixtures need the cache PR's
test-runtime correction for full workspace validation. Its CPU scratch changes
have no shader/root/PSO ABI dependency. The profiler's scheduler snapshot merges
cleanly with Agent 2, preserving scratch, staging and completion/fence ownership.
This agent did not merge into the remote integration branch. GitHub confirmed
all four PRs were merged externally. The shared local Git directory, several
worktrees and some evidence were subsequently removed externally. The remaining
cache implementation was copied byte-for-byte into a new clone before commit;
published commits preserve the other four implementations. No reset, deletion
or force push was performed by this agent.

## Complete included file manifest

Shader/cache and fixture PR:

- `crates/larp-gpu/src/shader_cache.rs`
- `crates/larp-gpu/src/shader_cache/tests.rs`
- `crates/larp-shader/src/emit/buffer_tests.rs`
- `crates/larp-shader/src/emit/host.rs`
- `crates/larp-shader/src/emit/lower/perm.rs`
- `crates/larp-shader/tests/page_boundaries/dispatch.rs`
- `docs/shader-pipeline-performance.md`
- `docs/agent-publication-inventory.md`

Root-sharing PR:

- `crates/larp-gpu/src/pipeline.rs`
- `crates/larp-gpu/src/pipeline/host.rs`
- `crates/larp-gpu/src/pipeline/roots.rs`
- `docs/root-signature-validation.md`

Profiling PR, relative to its root-sharing parent:

- `apps/larp/src/main.rs`
- `crates/larp-gpu/src/lib.rs`
- `crates/larp-gpu/src/performance.rs`
- `crates/larp-gpu/src/pipeline.rs`
- `crates/larp-gpu/src/pipeline/blobs.rs`
- `crates/larp-gpu/src/pipeline/make.rs`
- `crates/larp-hle/src/lib.rs`
- `crates/larp-hle/src/modules/dstorage.rs`
- `tools/measure/resources.py`
- `tools/measure/tests/test_resources.py`
- `docs/resource-profiling.md`

VRAM admission PR:

- `crates/larp-gpu/src/cardmem.rs`

Agent 2 streaming PR:

- `Cargo.lock`
- `crates/larp-hle/Cargo.toml`
- `crates/larp-hle/src/modules/dstorage.rs`
- `crates/larp-hle/src/modules/dstorage/scratch_tests.rs`
- `crates/larp-hle/src/modules/dstorage/scratch_bench.rs`
- `docs/dstorage-scratch-validation.md`

## Recovery decisions and limits

No additional completed Agent 1 production change was found for IR/SSA/lowering,
DXC flags, SIMD/AVX2, another native PSO deduplication cache, blob queue bounding,
driver compilation concurrency or scheduling/prioritization. Existing upstream
implementations and unported local prototypes are documented in the architecture
report; they are not published as new validated optimizations. Pipeline duplicate
request/outcome classification and queued blob-byte measurement belong to the
profiler. They do not change deduplication policy or bound the disk writer queue.

The cold-cache change retains the original `HostShader` across best-effort atomic
publication and returns it directly, including on disk failure. Warm decoding,
path-keyed miss coordination and bounded damaged-entry retries are preserved.
The retained original can overlap its encoded buffer for the duration of a slow
write. There is no new persistent in-memory shader cache or peak-RAM saving claim.

The source-based translator fingerprint includes `shader_cache.rs` and the three
edited shader fixture modules even though release DXIL semantics/encoding do not
change. That PR is **Cache: FULL**, assigned to the active fork FULL milestone.
New builds miss old translator-digest entries and repopulate them, so first use
can translate again and retain additional disk entries. Keep old caches intact.
Identical native DXIL/root/graphics inputs retain their PSO blob identities and
Windows adapter/driver/PIX scoping. Other four PRs are Cache: NONE.

Validation reports and PR bodies distinguish the full workspace, package tests,
offline translation equality, synthetic D3D12 root/compute dispatches, CPU file/
zlib replays, unfinished startup captures and actual gameplay. No matched gameplay
performance, AMD/Linux hardware coverage or `VERIFIED IN GAME` claim is made.
Root-sharing's short synthetic CPU saving still needs a matched startup profile
to justify landing; its related upstream review concern is retained in PR 2.
The profiler's timing overhead is unmeasured. Agent 2's retention costs and active
capacity limits are documented with its measured gains.

Only source, synthetic fixtures/benchmarks and documentation are included. Build
artifacts, SDK DLLs, caches, raw captures, derived shader corpora, title assets,
user data and private configuration remain outside the commits. No existing
branch was reset or force-pushed.
