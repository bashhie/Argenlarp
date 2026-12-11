# Shader and pipeline performance investigation

Agent 1, 2026-12-08. Original fork base: `bashhie/larp`, default branch
`integration/optimization`, `58f4dfff2863b30f672843e8ecc65922d5b92295`.
Official source base: `larpcity/larp` `9b3d8db98e5dfaf9c646808f9e05158765c2f9dc`.
Publication branch: `perf/shader-pipeline-optimization`, recovered onto the latest
remote integration base `4344eb13a60549b5626cba19cfca580717634756` after the other
four PRs were merged externally. GitHub now redirects the requested repository
to `bashhie/Amerilarp`. The original Git directory/worktrees and some local
evidence were removed externally during publication; the completed source was
recovered from the surviving checkout and published branches. See
`agent-publication-inventory.md` for the complete manifest.

## Implemented scope

The cold shader-cache path discarded a successfully translated `HostShader`,
encoded and published it, then immediately read and decoded the new file.
Publication failure propagated as translation failure, losing a usable shader.
The converter now retains that object in a request-local `OnceLock` and moves it
to its caller after the existing publication attempt, including on write failure.
Warm hits continue to read and validate the existing encoding.

This removes a file read, a DXIL allocation/copy and metadata reconstruction per
local miss. It does not accelerate driver compilation or change shader code.
There is no new global cache, worker, runtime flag, retained failure or unsafe
production code. A request retains its translation only until `cached` returns;
the existing shader-level `OnceLock` then owns it as before. Atomic publication,
path-keyed miss coordination and bounded damaged-entry retries are preserved.
The original shader now stays alive during the synchronous write beside its
encoded buffer; both already coexist during encoding. It is not a persistent
extra copy, but a slow write lengthens that overlap. No allocator or peak-RAM
gain is claimed from source-level copy removal alone.

**Cache: FULL** under the current fingerprint: `shader_cache.rs` hashes its own
source text. The on-disk encoding and converter version remain the same, but a
new build has a different translator digest. Old entries remain on disk. Batch
with the active FULL transition when integrating upstream; do not delete caches.
Native PSO adapter/driver/PIX namespaces and blob keys are unchanged.

The shared synthetic dispatch fixture also binds a one-entry shader-visible
sampler heap before setting its root signature. That root declares both
directly indexed heaps, so D3D12 requires both bindings even though this test
does not sample. The new debug-layer test reproduced that existing fixture
error; the correction changes test setup only.

The completed shader-library fixture runtime correction from `6147b6f` is also
included, copied from the tested `30fd4cd` working revision during recovery.
Library tests can select the
application's externally supplied Agility 620 runtime before device creation,
including the global serializer. This fixes seven Windows 10 SM 6.6 fixture
failures without lowering their requirements. Its helper is `cfg(test)`; release
translation remains unchanged. Its three existing source modules are already
registered in `larp_shader::sources()` and therefore also affect the fingerprint.

## Input-to-pipeline call graph

```text
pipeline::{create_stream,create_compute,create_graphics}
  -> copy -> shader / shader_hashed -> SHADERS (full BLAKE3, Arc<Shader>)
  -> hand_out -> Pending::new -> GraphicsState::describe -> key_of_described
  -> of_builder (native container inspection)
  -> make::created -> shared -> queue -> worker Queue::pop / title claim
     -> Pending::make
        -> manifest::expected + blobs::on_disk (eligible warm graphics skip)
        -> HostPipeline::new
           -> Shader::{translated,quad_translated} -> timed OnceLock
              -> pipeline::translate -> parse native metadata
              -> shader_cache::{host_shader,host_shader_quad_masked}
                 -> cached -> Cache::get_or_convert
                    hit: read + decode HostShader
                    miss: Translate::convert -> emit::translate -> encode
                          -> atomic file publication -> move HostShader
                 -> emit::translate
                    -> Container::parse -> translated_program -> native_programs
                    -> spill::build -> NativeProgram::patched_code -> ir::build
                       -> gfx10::decode -> control/operand/effect analysis -> SSA
                    -> sites substitution / translate_built
                    -> structure::structure + resource::track + io::raise
                    -> emit -> lower::lower -> bitcode optimization/serialization
                       -> shader/container finish -> HostShader
              -> native_half (used resources, three store classifications)
              -> replacement lookup and interface validation
           -> Plan::of -> per-stage root params/ranges/static samplers
           -> root_signature -> D3D12SerializeVersionedRootSignature
              -> cached_root (device + serialized bytes) -> CreateRootSignature
           -> borrowed DXIL + root bytes + graphics state -> blobs::name
           -> blobs::pipeline -> pipeline_in
              -> read pending/disk blob + header/hash validation
              -> Create{Compute,Graphics}PipelineState / CreatePipelineState
              -> refused blob: retry without it
              -> GetCachedBlob -> pending map -> asynchronous write/rename
        -> keep compute/requested PSO or release unasked graphics PSO after warmup
  -> make::ready -> wait/priority inheritance -> usable HostPipeline
```

The offline `larp translate` path separately walks shader sources, skips duplicate
native programs by full code hash, distributes jobs, runs IR/analysis/emission,
and optionally validates DXIL and creates test PSOs. It does not exercise this
runtime shader-cache return path. Timing it alone cannot measure this change.

## Work, ownership and measurements

| Operation | Frequency / size | Allocation, locks and lifetime | Failure / critical path |
| --- | --- | --- | --- |
| Container hashing/interning | Each title stage request; bytes supplied by title | Full hash; shader map mutex, one container copy on insertion, shared immutable Arc | Container retained for process; hash collisions not byte-checked by current code |
| Graphics state description/key | Each PSO request, plus host description | Allocated text, input-element strings; shared Pending registry mutex | Needed before deduplication; existing manifest avoids host-side description on eligible warm skips |
| Native parsing/decompression | Builder classification, pipeline metadata, translator | Owned code and metadata; independent worker-local buffers | Malformed input fails conservatively; repeats across these callers |
| Decode / IR | Each uncached translation and classification | Reachability slot array, per-instruction word Vec, control lists, SSA blocks/phis | Must preserve far jumps, literals and embedded data; no speculative pass fusion |
| Structurisation/resources/IO | Each translation form; wave64 retries may repeat | Program-local graph/set/BDD structures | Unsupported forms retain existing retry rules and errors |
| Lowering/DXIL | Each emission form | Per-translation IR and byte buffers; exact cleanup passes | No flags or generated bits changed |
| Shader disk hit | Once per shared shader variant | Key concat, filesystem read, decoded DXIL and metadata; no miss-registry lock | Damaged/unreadable entry retries remain bounded |
| Shader disk miss | Once per shared shader variant | Existing path flight mutex across conversion/publication; encode buffer plus original shader | Direct return now survives write failure; independent keys still run concurrently |
| Root serialization/creation | Each described PSO on fork base | Parameter Vecs and boxed ranges; bytes cache RwLock scoped to device | Concurrent equivalent roots can serialize/create redundantly on base; original workspace already has separate description-sharing commit |
| Blob naming/read | Each actual described PSO | Borrowed DXIL; hash; pending map mutex only for lookup; read and Arc payload copy on disk hit | Header/length/hash check; adapter/driver/PIX scoping preserved |
| Native PSO driver call | Cache load or compile; refused load retries | Driver-private memory; application queue lock is not held through driver call | Driver cost is separate from translation; failure returns no usable PSO |
| Blob extraction/write | Successful cold native PSO | Driver blob copied into Arc; pending map/channel; disk worker below normal priority | Failed writes do not invalidate live PSOs; base disk queue is unbounded, unlike capped memory-only fallback |
| Scheduling/prewarm | Unique Pending, requested or catalog work | Existing 2–24 worker/RAM policy, queue mutex, Condvar, per-key state; title can claim work | Existing priority inheritance and watchdog feeding; no worker policy changes here |

Allocation/copy counts above describe source-level operations, not measured
allocator call totals. Temporary compiler memory and driver-private allocation
stacks need separate heap/ETW evidence. Existing Tracy zones distinguish IR,
structurisation, resource tracking, emission, cache lookup/read/encode/write and
driver create/load. Existing blob timers separate disk I/O, extraction and driver
calls. The original integration branch adds time-based resource/queue/latency
telemetry; this PR does not duplicate that profiler.

A read-only snapshot of the existing instrumented integration run at 835.493 s
contains 2,070 completed driver calls, 2,069 completed unique pipelines and
58,559 pending pipelines (12 active). Cumulative native driver time is
7,719.370 thread-seconds, pipeline latency 9,760.789 thread-seconds, translation
work 2,055.419 thread-seconds and translation dependency wait 0.033 s.
Blob disk reads total 0.303 s, asynchronous disk writes 11.481 s and blob
extraction 4.783 s. Root counts are 165 serializations and 1,917 description
reuses. This capture contains the original workspace's extra profiling/root
sharing commits, not this PR. Its executable identifies itself as `dev`, so an
exact source SHA is not asserted. The sampled CSV SHA-256 is
`215da979b6a3e61670455d14af0e256a0b5dbd658f30710a0c7ac0152192087d`.
Scopes overlap and counter reads are not an atomic snapshot; these figures are
not additive, a completed-startup measurement, or an A/B. They identify driver
work as the larger measured component and do not establish a benefit from
changing worker counts. Full driver stack profiling remains a separate task.

A later read-only census of that run's experimental shader cache found 2,640
entries and 329,137,214 DXIL bytes, with median/p95/max sizes
51,132/386,408/1,390,856 bytes. There were 2,520 distinct complete encodings;
120 entries repeated an entire translation. This justifies investigating native
description duplication, but does not prove duplicate PSOs: root signatures,
graphics state and device identity must also agree. The census does not justify
adding another global object cache without per-description measurements.

DXC is not on the normal GFX10 translation path: LARP emits DXIL bitcode directly.
`apps/larp/build.rs` runs DXC for replacement HLSL during builds, with a bounded
pool (four default, configurable up to sixteen), size-prioritized jobs and
per-file profile/heap/optimization variants. The offline validator is a separate
per-worker COM object. Built-in HLSL helpers also use D3DCompile. Driver PSO
compilation is another independent operation.

## Coordination and remaining opportunities

The shared local `larp-workspaces/AGENT-COORDINATION.md` and
`next-phase-20261208/coordination/agent-{1,2}.md` record ownership and handoff. No
direct peer messaging channel was available and no Agent 2 approval is claimed.
Agent 2's current `83eca89` branch was inspected: its synchronous CPU source and
intermediate scratch never cross shader/PSO interfaces or GPU fence ownership.
This cache branch changes no production rendering, RT, streaming or scheduling
files. Root sharing and resource profiling are separate fork PRs; the latter's
read-only DirectStorage snapshot merges cleanly with Agent 2's scratch changes.

Open official PRs were searched after reading backlog issues 2714 and 2704:
single-pass classification (#1700/#3291), root sharing, blob writer/packfile
(#1413/#1684/#2884), shader key scoping (#1875/#3310/#3683/#3875), warm manifest
(#3699/#3860), background translation (#3240) and BDD improvements (#3426) overlap
potential follow-ups. In particular #3310 also introduces shader_cache/tests.rs;
integrating both requires preserving both test modules. This change addresses
successful miss-result ownership and publication failure, independently of keys.
Issue larpcity/larp#2470 identifies missing shader-cache regression coverage;
this PR covers that part without claiming to fix its unrelated rendering issues.
Later searches also found #3941's VSH2/async cache redesign and #3491's structural
root cache. Neither is imported; the root-sharing PR documents #3491's review
concern about unproven end-to-end benefit.

No SIMD, AVX2, worker-count change or compiler-flag change is justified by this
cache-path evidence. The next major optimization needs measured driver/compiler
stacks and matched PSO workloads. Original caches, configuration, executables,
archives and saves are read-only throughout these experiments.

## Validation and benchmark results

`IMPLEMENTED`, `STATICALLY REVIEWED`: request-local shader return and the test
fixture correction. An independent read-only review found no production
correctness or final benchmark-control defects.

`TESTED`: eight new cache regression tests pass, including 16 concurrent
requests producing one conversion, recovery/retry and all-metadata equality.
The publication release GPU library suite passed 437 tests (0 failed, 32 ignored).
The PR #376 Windows blob-scoping invariant passed in that suite. The pipeline
library suite passed 5 tests (0 failed/ignored). With the external application SDK
beside debug test executables, the full workspace rerun passed 1,078 tests with
0 failures and 52 ignored, including 61 shader-library tests (4 ignored), 437 GPU
tests (32 ignored) and 306 HLE tests (8 ignored). Workspace diagnostics passed.
This replaces the earlier workspace run's seven system-runtime fixture failures;
the failed run remains preserved in local evidence. Ignored benchmarks and
hardware fixtures are not counted as passing by the default suites.

`RUNTIME VERIFIED`: the new ignored hardware test passed on Windows 10 Pro
19045, Ryzen 7 5700G, RTX 5060 Ti, NVIDIA 621.47, with Agility 620 and the D3D12
debug layer active. Cold, warm and write-failure paths each produced
`[0xa0003fff, 0xb0000000]` for the synthetic boundary load. The test requires the
debug interface, examines its message queue, rejects every error/corruption
message and checks device removal. This is a synthetic translated compute PSO
and dispatch check, not `VERIFIED IN GAME`. The publication rerun also passed
this test alone, with the active debug layer and all three readbacks checked.

The wave-bit unit test checks cache identity separation; it does not claim
wave64 lowering coverage. Actual host-wave-mode corpus checks use offline
processes with `LARP_HOST_MAX_WAVE=32` and `64`. AMD hardware, gameplay and FPS
are not claimed.

Reproduce the isolated benchmark with:

```powershell
cargo test --release --locked -p larp-gpu --lib shader_cache::tests::benchmark_cold_and_warm_return -- --ignored --exact --nocapture --test-threads=1
```

It alternates the old/new path in the same process, uses identical synthetic
HostShader payloads and 201 measured samples after 10 warmups, and reports
median/p95/p99/throughput. Cold runs use identical keys and hash buckets in two
fresh cache directories. A separate warm-only phase reads the exact same 16
existing files through both implementations, alternating AB/BA and priming
through the same helper and closure used for timing. This separates file layout
and cold allocation/write history from the warm comparison. Cold timing includes
encoding and atomic publication; it is not a physically cold OS cache or
driver-cache measurement. The library harness uses the system allocator; the
application uses mimalloc, so allocator-sensitive conclusions are limited to
this harness.
Only its newly created temporary cache directories are removed. This measures
cache return overhead with a cloned payload in place of translation; it does
not measure translation, DXC, driver PSO creation, GPU time or gameplay startup.

The test/build/benchmark counts above describe the original `58f4dff` base plus
this implementation. The first publication release rebuild exited with compiler
code 1 and no Rust diagnostic; a single-job retry passed. Clippy completed with
warnings. The new cache test module passes a focused rustfmt check, while the
workspace formatting check reports broad existing differences. The recovered
branch on `4344eb1` includes the merged other-agent/upstream changes and requires
its own combined-source verification; previous counts are not represented as a
test of that newer base.

Three publication repetitions passed. The table takes the median of each run's
reported statistic, not percentiles pooled across runs. Windows 10 Pro 19045,
Ryzen 7 5700G, 32 GB RAM, Rust 1.98.1 release/ThinLTO; system allocator. Other
compiler/runtime activity was present, so this is not a quiet-machine result.

| Payload / path | Median µs, before → after | Change | p95 µs | p99 µs | Mean-throughput samples/s |
| --- | ---: | ---: | ---: | ---: | ---: |
| 4 KiB / cold | 1,577.5 → 1,476.1 | -6.43% | 2,097.7 → 2,017.8 | 2,336.3 → 2,622.7 | 625.9 → 563.8 |
| 4 KiB / warm | 111.2 → 102.5 | -7.82% | 174.2 → 173.3 | 194.5 → 205.8 | 8,298.6 → 8,448.7 |
| 300 KiB / cold | 2,061.6 → 1,784.1 | -13.46% | 2,763.7 → 2,304.0 | 3,820.1 → 3,567.4 | 354.7 → 430.8 |
| 300 KiB / warm | 220.8 → 222.0 | +0.54% | 345.6 → 361.4 | 394.5 → 407.5 | 4,327.6 → 4,347.4 |
| 2 MiB / cold | 5,753.0 → 4,178.4 | -27.37% | 9,339.6 → 6,384.4 | 13,812.3 → 7,628.2 | 134.2 → 197.5 |
| 2 MiB / warm | 1,672.0 → 1,640.4 | -1.89% | 2,088.5 → 1,972.2 | 2,364.5 → 2,281.9 | 609.8 → 613.6 |

The 4 KiB cold aggregate p99 and throughput regress despite its lower median.
One repetition had a 79,956.8 µs 4 KiB after p99, and the 2 MiB cold before/after
p99 reached 182,647.3/189,521.6 µs in that repetition. The 300 KiB warm median
also regresses slightly. These outliers and mixed warm results remain part of
the evidence; no uniform tail-latency/throughput improvement is claimed. The
stable conclusion is removal of the immediate cold read/decode and preservation
of the successful result when publication fails.
