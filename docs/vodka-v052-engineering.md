# VODKA v0.5.2 integration in the existing ArgenLARP checkout

Target: `feat/argenlarp-runtime-center`, base `73bf4ab2060b9b1b0f05a7a65ff1d315be9ab6a0`.
VODKA v0.5.0 is `6185e400f38e35ee6d71060fb584735675ac58ee`;
v0.5.2 is `9ce1d887eb00ee79cb7f100540f69634b7e74a04`.
DropItLikeItsHot reference: `2d97f5b4600522871d0618af9b9720270e475aa7`.
All adapted source remains GPL-3.0-or-later, with provenance in its source header.

The checkout already contained substantial uncommitted interface, renderer,
shader, decoder and cache work. It was preserved. A byte-for-byte initial
snapshot of 277 modified/new files, the Git diff and a formatting-normalized
review are retained outside the repository under
`C:\Users\Nico\AppData\Local\Temp\opencode\argenlarp-v052-20261210`.
Other sessions were also building and modifying this shared workspace; validation
describes the combined checkout, not an isolated upstream merge.

## Implementation batches

| Status | Files | Before | Integrated behavior and source |
| --- | --- | --- | --- |
| IMPLEMENTED | `crates/larp-gpu/src/list.rs`, `list/thin.rs`, `list/thin/tests.rs`, `queue.rs`, `draw.rs`, `tablefill.rs`, `descriptor.rs`, `dlssfg.rs`; `apps/larp/src/hooks.rs`; GPU/application Cargo features | Title render workers performed translation synchronously; no deferred front/back list path | Adapted VODKA `list/thin.rs`: copy immediate arguments into pooled chunks, translate independent lists on bounded workers, and let the submitter claim queued recordings. Captures thread-local table-fill/root-size information at the originating call. Hooks submission, external RT/upscaler calls, persistent-table rewrites and PIX forwarding. Immediate recording is the fallback/default. |
| IMPLEMENTED | Same deferred-list files | VODKA v0.5.0 carried raw COM pointers; v0.5.2 added references but omitted resources embedded in copied target-view records | Pins COM pointers, including copied RTV/DSV resources, until every split native list has completed. Owned upload records are freed on abandonment. Pools discard native ownership before caching list shells. This adapts and strengthens the v0.5.2 lifetime fix rather than enabling the v0.5.0 implementation unchanged. |
| IMPLEMENTED | `crates/larp-gpu/src/pipeline/blobs.rs`, `pipeline/blobs/queue.rs`, `pipeline/make.rs` | Unbounded writer channel retained blobs faster than one low-priority writer could save them | Adapted v0.5.2 byte-based backpressure: 16–256 MiB, derived from commit headroom; oversized entries go alone. Foreground calls do not wait for space; speculative workers may wait up to five seconds. RAII jobs release map entries, counters and reservations on normal completion, failed sends and receiver shutdown. Catalog saves move ahead of queued entries, and writer priority follows bulk compilation. Native Windows adapter/driver/PIX scoping is retained. |
| IMPLEMENTED | `crates/larp-gpu/src/pipeline/make.rs`; `apps/larp/src/translate.rs` | RAM tiers set initial concurrency; offline workers recreated a D3D12 device/stub for each input file | Adapted v0.5.2 commit-pressure throttling with 4/6 GiB hysteresis, keeping two workers active without holding cache/queue locks. Offline pipeline checking shares one free-threaded device and stub across all files/workers; zero requested jobs still starts one worker. Existing worker-priority ownership is preserved. |
| IMPLEMENTED | `crates/larp-gpu/src/host.rs`, `host/mip_batch.rs` | Every mip operation searched a growing texture vector and repeatedly consumed/reallocated its barrier vector | Adapted v0.5.2 indexed resolution and compatible copy waves. Resolve each logical texture once, batch transitions with compatible access, and flush before upload-to-read or read-to-write dependencies. Preserve copy order, submission fencing, staging ownership and descriptor publication. Same-resource copies use isolated subresource transitions instead of contradictory whole-resource states. |
| IMPLEMENTED | `crates/larp-gpu/src/pipeline.rs`, `pipeline/host.rs`, `pipeline/make.rs` | Every PSO rebuilt the immutable binding plan; an invalid replacement could leave all affected draws without a pipeline | Adapted v0.5.0 shared binding plans and v0.5.2 original-shader retry. Plans belong to each exact translation and use shared ownership. A replacement rejected for an interface/bytecode error retries once with separately cached original translations and their actual bindings. Device loss, allocation failures and disk-warm skips keep their failure paths. PSO identity still includes the actual root description and code. |
| IMPLEMENTED | `crates/larp-gpu/src/dlssfg.rs`, `dlssfg/copies.rs`, `slfg.rs`, `cardmem.rs`, `dlss.rs` | One shared depth/vector copy could be overwritten while still owned; Streamline defaulted to four back buffers; invalid pre-exposure reached NGX | Adapted v0.5.2 input-ring intent and two-buffer default, using ownership-based slot reuse instead of blind rotation. At most twelve lazy slots, also bounded by 64–256 MiB (one oversized frame can go alone). Saturation skips capture while native presentation continues. Idle incompatible sizes are reclaimed. Small-card placement leaves 512 MiB of additional room when generation is enabled. Finite positive exposure is required. |
| IMPLEMENTED | `crates/larp-gpu/src/rt.rs` | An in-place update could erase the full build's compaction eligibility | Adapted v0.5.2/#154: retain compactability and the original size record through updates; a fresh rebuild replaces eligibility. Native build flags and required synchronization are retained. |
| PARTIALLY IMPLEMENTED | `crates/larp-gpu/src/xess.rs`, `dlss.rs`, `lib.rs`; `crates/larp-game/src/settings.rs`; `apps/larp/src/run.rs`; GPU/application Cargo features | No XeSS provider in this checkout | XeSS **SR** adapter from VODKA's SDK 3.0.2 integration: checked ABI layouts, restricted library loading, device probe, preparation, context lifecycle, input/output states, quality flags, exposure/jitter validation, dispatch, state invalidation and GPU ownership. Reachable as `upscaler=xess` in the existing settings system when built with `xess`. Context-creation failure selects another prepared provider. XeSS frame generation and its swap-chain proxy are not integrated. |

`crates/larp-gpu/src/overlay/painted.rs` also received the missing
`presented_fps: None` initializer in its existing test fixture after a concurrent
overlay change. Retirement-test waiting blocks briefly instead of spinning at
normal priority and starving the below-normal release worker; its deadline and
completion assertions are unchanged.

The DropItLikeItsHot crate architecture, descriptor mirroring, slot reclamation,
residency/alias-pool and safe-copy paths were inspected against this checkout.
The useful BCPack AVX2 import was **already present**, as was the stamped
descriptor-free cursor. They were preserved, not counted as new integrations.
See [the earlier provenance record](performance-integration.md). No wholesale
renderer or shader replacement pack was copied.

## Compatibility and cache behavior

This batch is **Cache: NONE**: it does not change translator source, replacement
HLSL, shader-cache encoding, shader-cache keys or native blob namespaces. Existing
compatible translations and native blobs remain reusable. The replacement retry
uses the actual original code in its existing cache. Earlier uncommitted work
already had separate shader-cache implications; this batch does not erase them.
No cache, user configuration, save, log or installed executable was deleted.

Two experimental build features are explicit: `deferred-lists` and `xess`.
Deferred recording additionally requires `LARP_DEFER_LISTS=1`, matching upstream's
name. It stays opt-in until full game/hardware validation demonstrates correct
rendering and a net frame-time benefit; then promote the path or remove the
experiment. No tuning flags for worker count, allocation sizes or memory budgets
were added. XeSS uses the existing upscaler setting and `xess\` runtime directory.
Immediate recording, existing vendor/platform gates and existing providers remain
available. True COMPUTE-queue conversion, additional shader compiler transforms,
VODKA's weather hooks and XeSS FG are **NOT IMPLEMENTED** in this batch.

## Build and launch

```powershell
cargo test --workspace --locked --features deferred-lists,xess
cargo check --workspace --locked --features diagnostics,deferred-lists,xess
cargo build --release --locked -p larp --features deferred-lists,xess
```

Prepare Agility, the existing upscaler DLLs and compiled replacements as described
in [building](building.md). To select XeSS SR, put Intel's redistributable runtime
in `target\release\xess\` and choose `xess` in the existing upscaler setting.
The DLLs are not included or committed. Use the existing data/cache paths.

```powershell
$env:LARP_DEFER_LISTS = '1' # experimental; omit for immediate recording
& .\target\release\larp.exe run (Join-Path $env:LARP_GAME_DIR 'game_scarlett_master.exe') --execute --console series-s
```

No FPS improvement, p99 improvement, GPU power reduction, or end-to-end VRAM
reduction is claimed without comparable game measurements. Native and generated
frame rates must be measured separately. **VERIFIED IN GAME** is not claimed:
the user's existing VODKA game process was using the RTX 5060 Ti and was left
running. The final verification results are recorded below after execution.

## Confirmed continuation checkpoint

The previously unconfirmed `workspace-tests-final.log` was recovered and read:
the GPU rerun completed with **498 passed, 0 failed, 35 ignored**. The two
retirement waits and the Agility root-signature fixture no longer failed in
that run. GitHub still reported v0.5.2 / `9ce1d887` as VODKA's latest release
and default-branch head when checked during the continuation.

Further PSO scheduling, DXR preparation, streaming coverage, fence indexing,
same-resource barrier batching and allocator reclamation, together with final
build/test results and measured tradeoffs, are recorded in
[Generation 2 performance continuation](gen2-performance-20261210.md).
Concurrent execution/memory work is recorded separately in
[Generation 2 execution and memory engineering](gen2-execution-engineering.md).
