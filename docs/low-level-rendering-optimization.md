# Low-level rendering implementation, 2026-12-08

The requested optimization program is **PARTIALLY IMPLEMENTED**. This change
removes repeated shader metadata work, revises CPU byte-change scanning, and
lets the GPU supply split-dispatch root constants to one ExecuteIndirect call.
It does not establish an FPS or frame-time improvement.

The working tree is `argenlarp-interface-20261208`, branch
`feat/argenlarp-runtime-center`, based on
`73bf4ab2060b9b1b0f05a7a65ff1d315be9ab6a0`, with existing uncommitted interface
changes. Those changes are not attributed to this implementation. The other
source/archive folders, application installations, historical caches and game
data were not modified.

## Architecture and decisions

| Work | Existing execution and ownership | Decision / status |
| --- | --- | --- |
| Shader content identity | CPU BLAKE3, full-digest registry, immutable shared containers | Keep the existing SIMD-capable hash implementation and cache identities. **NOT IMPLEMENTED**: replacement hashing or assembly. |
| Translation coalescing | Shared `Shader` owns normal/quad `OnceLock` results; disk cache has miss coordination | Preserve it. No additional global bytecode cache or worker pool. |
| Shader write classification | CPU, previously three independent control-flow decodes with owned instruction vectors | **IMPLEMENTED**: one decode and one classification walk per native program. |
| Builder shader classification | CPU parse/decompression repeated at each PSO creation | **IMPLEMENTED**: one `OnceLock<bool>` per shared shader container. |
| Native PSO and root creation | CPU D3D12/driver calls, shared Pending registry, root-description reuse, priority queues | Remains CPU-native. GPU kernels cannot create D3D12 PSOs. Existing deduplication, cache scopes and worker/RAM policy retained. |
| Visibility, classification, meshlets, LOD | The title's translated compute and mesh programs already operate on GPU buffers | Preserve their semantics and GPU-generated arguments. **NOT IMPLEMENTED**: a second scene culler, new scene representation, mesh-shader rewrite, or GPU PSO-demand readback. |
| Split compute dispatches | GPU clamps one record into two argument records; CPU previously set both group bases and issued two ExecuteIndirect calls | **IMPLEMENTED**: optional root-constant + dispatch signature, one ExecuteIndirect call for both GPU-generated records. |
| CPU/GPU memory reconciliation | CPU must merge GPU changes into independently writable title address space | **IMPLEMENTED**: stream exact ranges to the existing merge scratch; disjoint SIMD masks replace overlapping comparisons. Offloading this CPU-owned merge would add transfers and cannot safely replace title writes. |
| Transfers and synchronization | Persistent per-list scratch, GPU-local budget, existing barriers/fence ownership | Reuse existing allocations and ordering; no new readback, upload, dispatch, queue, fence wait, or worker thread in production. |
| Work Graphs and async compute | SDK symbols exist; application has separate direct/compute queues | **NOT IMPLEMENTED**: scheduling redesign. Actual capabilities are probed in the hardware fixture; API availability alone does not demonstrate a benefit or correct inter-queue dependencies. |

There is no native pipeline library redesign, queue backpressure redesign,
shader decompressor rewrite, GPU sort/compaction subsystem or general-purpose
runtime-dispatch framework in this patch. The existing pipeline work queue can
still hold the unique startup catalog; a worker-count limit is not a bound on
that catalog's queue length. These limitations must not be reported as completed.

## Shader and pipeline implementation

`pipeline.rs::program_writes` decodes reachable GFX10 instructions once instead
of separately decoding buffer, raw-address and image writes. The old predicates
are preserved, including unknown opcodes in relevant memory classes, scratch
exclusion, indirect jumps, malformed code and unreachable embedded data. It
avoids opcode-name lookup for instruction classes that cannot affect any result.
It does not use a linear scan that could interpret embedded data as instructions.

Builder classification now belongs to the shared `Shader`, whose immutable
container already survives duplicate PSO requests. Initialization is shared
across concurrent requests, including negative results, with no second registry.

**Cache: NONE**: no translator source, shader cache encoding/key, shader
replacement file, native PSO identity or Windows adapter/driver/PIX namespace was
changed. The built-in clamp shader is compiled at runtime and is not a translated
title shader cache entry. Existing cache files remain in place. No new `LARP_*`
variable or options.ini switch was added.

## CPU implementation and machine-code evidence

Toolchain: Rust 1.98.1, LLVM 22.1.8, `x86_64-pc-windows-msvc` on Windows 10 Pro
19045; CPU reported by Windows as AMD Ryzen 7 5700G. Runtime AVX2 detection
succeeds. The x64 baseline remains SSE2; no `target-cpu=native`, AVX-512, FMA,
optional BMI instruction requirement, global target feature or compiler-flag
change was introduced.

The original scanner was already using `vmovdqu`, `vpcmpeqb`, `vpmovmskb` and
`vzeroupper`. Handwritten assembly would not remove its main issue: on short
alternating runs it reloaded overlapping vectors and walked individual bytes.

`shadow/diff.rs` uses safe slice chunking and unaligned intrinsics to compare
disjoint 32-byte blocks, then enumerates exact changed-byte ranges from each
mask. Equal and fully different stretches use tight loops; runs cross SIMD
blocks and the scalar tail without fragmentation. Runtime feature selection is
outside those loops. SSE2 is exercised directly even on the AVX2-capable host;
short slices and other architectures have the scalar reference path.

The merge visitor writes into the caller's existing result scratch instead of
allocating an intermediate vector. Callers requiring a full range list before
modifying the reference retain a collecting wrapper; their ownership and
all-or-settle budget behavior are preserved.

Optimized assembly and LLVM IR were emitted from isolated copies of the exact
before/after scanner source using `rustc -C opt-level=3 --emit=asm,llvm-ir`.
The new AVX2 loop emits vector compares and bit-mask extraction; SSE2 emits
`pcmpeqb`/`pmovmskb`. Intrinsics inline into the specialized scan, with no
per-block indirect call or per-byte CPU feature query. Bounding the block loop
by both chunk counts eliminates its bounds-check panic calls in optimized IR.
Compiler-generated Windows unwind/stack and register handling is retained. Assembly is
**NOT IMPLEMENTED** because the compiler already supplies these instructions
and no ABI-safe assembly advantage was demonstrated.

Release configuration already uses optimization level 3 (Cargo default) and
ThinLTO, with line-table debug information. **NOT IMPLEMENTED**: PGO, fat LTO,
codegen-unit changes or aggressive math flags without representative evidence.

## GPU-generated command layout and lifetime

The new argument layout is four little-endian u32 words:

| Offset | Meaning |
| --- | --- |
| 0 | Root constant: first group in x |
| 4 | Dispatch groups x |
| 8 | Dispatch groups y |
| 12 | Dispatch groups z |

The clamp writes two records, with group bases 0 and 65,535, into the existing
device-local per-list indirect scratch. This needs 32 bytes instead of 24 for
the two plain dispatch records. Existing scratch-capacity policy and list
lifetime apply. No argument/result buffer is downloaded for submission.

The command signature contains one CONSTANT argument targeting exactly the
existing group-base dword, followed by DISPATCH, with byte stride 16 and the
pipeline's own root signature. A `OnceLock<Option<ID3D12CommandSignature>>` in
`HostPipeline` retains it per pipeline/device, including a failed attempt.
There is no global cache keyed by reusable raw device/root pointers. A failure
selects the existing plain argument layout and separate ExecuteIndirect calls.

The fallback signature lookup is now lazy: ordinary draw/mesh/unsplit compute
indirect execution no longer fetches and AddRefs an unused split-dispatch
signature on every call.

The CPU still restores the group-base dword to zero and invalidates its cached
root-constant values after execution. Other root words are untouched. The
existing clamp-to-indirect barrier covers root-constant argument fetches as well
as dispatch arguments; no required synchronization is removed. This change
does not attempt device-loss recovery for the renderer's existing process-wide
host/clamp singletons.

The signature layout, matching root-signature requirement and modified-root
reset behavior follow Microsoft's [Indirect Drawing specification](https://learn.microsoft.com/en-us/windows/win32/direct3d12/indirect-drawing).

Layout checks reject unsupported kinds, short/misaligned strides, misaligned
offsets, oversized clamp dispatch dimensions, invalid split combinations,
source/count reads beyond buffer capacity, undersized destinations and
overflowing destination GPU addresses before recording commands. Validating
buffer dimensions/capacities adds resource-description queries on clamp calls;
their net CPU cost has not been measured.

Disassembly of the actual `cs_5_1` clamp with `D3DCompile`/`D3DDisassemble`
reports 325 instruction slots before and 331 after. Both declare eight temporary
registers, the same two 64-word group-shared arrays and four shared words, and
64 threads per group. The six additional slots implement group-base output;
they are a cost, not a shader instruction-count improvement. DXBC temporary
register counts are not final driver register-allocation or occupancy data.
The title translator emits DXIL directly; it was not rewritten or recompiled
under different math/optimization rules in this change.

## Hardware validation and capability limits

**RUNTIME VERIFIED**: the new synthetic D3D12 fixture ran on NVIDIA GeForce
RTX 5060 Ti, driver reported by Windows as 32.0.16.2147, on Windows 10 Pro.
It uses DEFAULT/UPLOAD/READBACK heaps, explicit barriers and fence completion,
so it does not depend on CPU-writeback UAV heaps on a discrete GPU.

Both layouts execute real commands for 0, 1, 65,535, 65,536, 115,200, 131,070
and u32::MAX requested groups. The fixture checks GPU-written arguments,
bounded output, budget accounting, the reset of the modified root word and
preservation of adjacent root words. It also rejects out-of-bounds source and
destination ranges before recording. It preserves the existing clamp's behavior
for an oversized compute request rather than changing its output policy.

The system-runtime run passed, but OPTIONS12/OPTIONS21 queries returned
E_INVALIDARG, `ID3D12Device9` was unavailable and the SM6.6 mesh probe returned
false. With the supplied application Agility 620 runtime selected before device
creation, the same fixture passed and reported enhanced barriers, mesh SM6.6,
`ID3D12Device9`, and Work Graphs tier 1. The final Agility debug validation
window contained 42 messages and zero error/corruption messages. A deliberately
invalid root dword was rejected before that window to exercise signature
creation failure; its expected validation message was cleared. The fixture uses
explicit legacy resource transitions; production's existing enhanced clamp
barrier is retained.

This demonstrates runtime-dependent capabilities, not Work Graphs execution,
new mesh-shader output equivalence, AMD hardware behavior, or full renderer
device recreation. The existing renderer requires mesh/barycentric support;
this patch does not supply a software replacement for those requirements.

**NOT IMPLEMENTED**: full game validation in this session. **VERIFIED IN GAME**
is not claimed. No application installation, game cache or saved game was
replaced to run this synthetic fixture.

## Files and verification

Production changes:

- `crates/larp-gpu/src/pipeline.rs`: write classification and shared builder flag.
- `crates/larp-gpu/src/pipeline/make.rs`: initialize that flag in its test fixture.
- `crates/larp-gpu/src/shadow.rs` and `shadow/diff.rs`: visitor and SIMD scans.
- `crates/larp-gpu/src/indirect.rs`: optional GPU-generated group bases,
  signature construction, buffer and layout validation.
- `crates/larp-gpu/src/pipeline/host.rs`: signature lifetime/cache.
- `crates/larp-gpu/src/draw.rs`: combined submission and conservative fallback.
- `crates/larp-hle/src/settings/extra.rs`: convert an existing controls-save
  I/O error to the String error returned by adjacent live setters. This small
  build repair preserves the local settings implementation.

Tests are in `pipeline.rs`, `shadow/diff.rs`, and
`crates/larp-gpu/src/indirect/tests.rs`. The CPU tests compare scalar, SSE2,
available AVX2 and runtime dispatch across independent input alignments,
unequal/empty lengths, every 16-bit change mask, and cross-block runs. The
write tests compare all 20 instruction encodings and opcodes 0..1023 against
the former predicates, malformed/reachable-code cases and concurrent builder
requests. Existing cache-compatibility, failure/retry, PSO scheduling,
concurrency, root-identity and blob-scoping tests are retained.

**TESTED**: `cargo test --workspace --locked --quiet` passed 1,128 tests, with
zero failures and 57 ignored. After the last scanner adjustment, the GPU-library
suite passed 456 tests, zero failures, 33 ignored. The Windows blob-scoping
invariant passed. The explicit ignored hardware fixture additionally passed in
its own process. The existing `clamp_shader_executes_bit_exact_on_hardware`
fixture also passed explicitly, covering multi-group draws, sentinels, budget
overflow, split compute and mesh argument generation. Tests left ignored are
not counted as runtime verification.

**COMPILES**: the release application and workspace diagnostics check passed.
`cargo clippy --locked -p larp-gpu --lib --tests --quiet` completed successfully
with existing repository warnings; this is not a warning-free Clippy result.
The initial workspace check exposed an error-type mismatch in the pre-existing
local controls menu, repaired as described in the file list above.

The actual release `larp-gpu` crate was also compiled with
`cargo rustc --release --locked -p larp-gpu --lib -- --emit=asm,llvm-ir`.
Its `native_half` contains a single GFX10 decode call site in the per-program
loop. The collecting and streaming merge AVX2 specializations contain the
expected SIMD compares and mask extraction, with compiler-generated Windows
unwind and callee-saved register handling. The merge callback is inlined;
its copying, caller range checks and output-vector growth remain real work.

## Targeted CPU measurements

Comparable synthetic measurements **were performed**, using the exact original
and final collecting scan, built together with Rust optimization level 3, on the
same CPU with runtime AVX2 enabled. Inputs, offsets and allocator were shared;
each case used seven alternating-order trials (300 iterations for fragmented
cases, 3,000 otherwise). Medians are nanoseconds per scan, including result
vector construction. These are warm memory microbenchmarks, not stable isolated
core measurements or end-to-end renderer timings.

| Bytes | Pattern | Original ns | Final ns |
| --- | --- | ---: | ---: |
| 4,096 | Equal | 68 | 80 |
| 4,096 | All different | 121 | 120 |
| 4,096 | Alternating | 18,450 | 4,698 |
| 4,096 | Two changed bytes per four | 9,492 | 2,528 |
| 4,096 | Sparse | 111 | 120 |
| 65,536 | Equal | 965 | 1,028 |
| 65,536 | All different | 1,200 | 1,205 |
| 65,536 | Alternating | 308,329 | 75,774 |
| 65,536 | Two changed bytes per four | 157,926 | 48,680 |
| 65,536 | Sparse | 2,048 | 2,714 |

Fragmented cases improve here; uniform/sparse cases include regressions. Actual
frame impact depends on their distribution and the separate removal of the
merge's temporary vector. No universal SIMD speedup is claimed. The workload
does not measure native pipeline creation, translation wall time, GPU execution
time, driver register allocation/occupancy, VRAM at 8 GiB, FPS or p99 frame time.

Evidence is outside the repository at
`C:\Users\Nico\AppData\Local\Temp\opencode\argenlarp-low-level-20261208`:
before/after Rust assembly and LLVM IR, release-crate extracts, clamp DXBC
disassembly, the A/B source and CSV, hardware log, and build/test logs. No
generated binary, game asset or DLL was added to the repository. No PR, issue,
release, cache deletion or deployment was performed.
