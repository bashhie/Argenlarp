# Native performance program: upload attribution

The 60 native-rendered FPS objective is **BLOCKED** pending controlled gameplay
measurements. This cycle extends P1 measurement infrastructure. It does not
claim that instrumentation speeds up rendering or completes the seven-family
engineering program.

## Runtime identity and preservation

The target is the derived VODKA v0.5.4 runtime, upstream commit
`901ec6ca149c3440dbd732abfc98f64d00438ffe`, with ArgenLARP integration digest
`181ada1b6893b5457e3820b719612a6767b2fd78470e5437c73d964ccc5160f6`.
The historical runtime at the product root is not compiled for this cycle.
The pristine reference remains detached at the pin.

Work is isolated under
`D:/ArgenLARP-builds/native-perf-20261211/continuation-r3`. Product branch:
`perf/native-evidence-cycle-20261211-r3`. Derived runtime branch:
`perf/native-evidence-runtime-20261211-r3`. Source identities, unstaged/index
diffs, initial process inventory, original configuration hashes, hardware and
API-search records are retained outside Git in that directory. Original
worktrees, deleted launcher files, untracked engineering work and earlier
experimental artifacts were preserved.

The inherited changes were snapshotted separately: product `f4e6b1e`, runtime
`9359a06`. The latter finishes no performance optimization by itself; it retains
the submitted-list render dimensions, title-plane token and memory-pool export
found unfinished in the previous worktree. Its missing thin-list test initializer
was discovered by the full workspace build and corrected in `8371461`.

## P1C: upload preparation and transfer accounting

| Requirement | Implementation and limit |
| --- | --- |
| Problem | The aggregate SmallSend CPU stage includes heap drains, owned-buffer drains, copy planning, allocator work and host calls. Existing upload log counters reset and do not retain individual batch/QPC identity. |
| Original | Existing copy planner removes overwritten bytes and merges adjacent compatible uploads. Copy and graphics-scatter paths already exist. Their algorithms and GPU order are retained. |
| New implementation | Fixed-size batch records identify host submission number, route, QPC preparation bracket, and input/submitted operation and byte totals by four upload classes. Additional exclusive CPU scopes separate HeapDrain, OwnedDrain, CopyPlan and CopyAllocator. |
| Runtime files | `nativeperf/transfers.rs`, `nativeperf.rs`, `nativeperf/stages.rs`, `host.rs`, `heapfeed.rs`, `submitzones.rs`; test fixture in `list/thin.rs`. |
| Runtime commits | `3d31dd7`: 201 additions / 5 removals. `8371461`: 41 additions for fixture correction and end-to-end transfer-export coverage. These are gross counts; generated patch copies are excluded from implementation size. |
| Activation | The existing explicit `--performance-gpu` CLI option. No new environment variables, settings overrides, barriers, GPU waits or queue dependencies. |
| Default cost | Upload telemetry does not enumerate inputs when profiling is disabled. The bounded export channel retains its existing nonblocking producer policy. |
| Memory | Fixed arrays per upload observation, four additional CPU counters, one buffered CSV writer. Physical memory/VRAM impact requires matched measurements; no measured reduction is claimed. |
| Regression tests | Disabled profiling never consumes the input iterator; overlapping input bytes differ from bytes submitted; CSV schema and values; normal shutdown flushes the transfer stream. The related list fixture compiles with render metadata. |
| Shader/cache impact | No translator, replacement shader, PSO description, blob key or cache-scoping changes. The profiling series omits the earlier translator backport. No cache is deleted. |
| Performance | Before/after native FPS and upload timing remain unmeasured in a controlled scene. |
| Visual/gameplay status | Not certified by compilation or unit tests. |

The analyzer retains routes independently and excludes whole batches crossing
scene-window boundaries. It does not invent a byte rate by spreading a batch
across CPU elapsed time. A copy span may split into several operations, so output
operation count can increase even as overwritten bytes disappear. Submitted bytes
are never labelled measured PCIe traffic, GPU copy time, physical residency or
evictions.

DXGI memory summaries compare each usage sample to that sample's dynamic budget.
Missing samples remain unknown. Per-pool allocation exports supplement these
figures; non-local allocation alone does not prove an eviction.

## Harness and comparison controls

The child launch record now fingerprints the actual inherited runtime
environment, including switches absent from the preview. Only the data/bindings
paths explicitly isolated by the harness are normalized. Measurement records
bind that environment identity to the selected PID, image and settings path.

`compare.py` requires at least three accepted reports in each arm, identical
settings/save/route/scenario/durations/render dimensions/environment, one image
per arm, distinct external evidence and nonoverlapping capture windows. It keeps
every result, including the slowest. Its observed-range comparison is descriptive,
not a confidence interval. It never certifies final acceptance: five consecutive
five-minute stress runs and visual, functional and memory checks remain separate.
The Python suite contains 33 passing checks, including installed-runtime
`--version` isolation. That CLI fixture is not gameplay.

The complete derived workspace passed **733 tests, zero failures, 23 ignored**
across 30 suites at `8371461`, using the application's Agility serializer and
serial test execution. The earlier failure logs remain: first the inherited
fixture did not compile, then Chrome interrupted the native-window focus
assertion. A quiet rerun passed without changing that assertion. GPU-package
Clippy completed with inherited warnings; no warnings were suppressed and none
were emitted for the new transfer module.

The source series is reproduced from the pristine reference with
`series-transfers-tested.json`; complete tree:
`6a6a453e8f3b467eb4dee984b6ae09877424a2d4`. `tested-source-reproduction.json`
records each applied patch hash and reproduced commit. Release compilation uses
x86-64-v3, fat LTO, one codegen unit and the locked dependency graph, with a new
external target directory. Earlier build outputs remain intact.

## Hardware and research

Fresh queries confirm Windows 10 Pro 19045, Ryzen 7 5700G (8 cores/16 threads),
about 32 GiB RAM, RTX 5060 Ti with NVIDIA-reported 8151 MiB, driver 621.47, and
1920x1080 output at Windows-reported 74 Hz. Game content is on `C:` (SSD);
the earlier evidence/cache paths on `D:` are on the HDD. New compilation/runtime
staging is isolated on the SSD. These path facts are recorded, not silently
substituted across an A/B comparison.

Remote identities rechecked: VODKA v0.5.5
`8c65543e1b02bdb7c3c84e28a6f285f5685c7121`, DILIH
`2409bb1a235f0c61b5494c08a32bba0695d637e0`, LarpCity
`94d17b14e66d43a8fc15415f72bb9ee829d32454`, ProjectGTAC
`76130ee3da9954586430e8fa6c31c9b11fa86b13`, public GIMZZY V4.7
`159e75fc49862c3e488ef69a7375acc24438cf82`.

VODKA's warm-manifest source and DILIH's bounded ordered submit-ahead worker were
read alongside the existing pinned implementation. SENDPREP, PLACELINE, CULLFIRST,
mesh-count, interpolation and native-f16 paths already exist in the pin. No new
port or local FPS gain is inferred from their names. Exact original GIMZZY V3
archive provenance remains unverified; no code is copied from that archive.
The earlier detailed comparison remains in `native-perf-upstream-20261211.md`.

Microsoft's [barrier rules](https://learn.microsoft.com/en-us/windows/win32/direct3d12/using-resource-barriers-to-synchronize-resource-states-in-direct3d-12),
[residency guidance](https://learn.microsoft.com/en-us/windows/win32/direct3d12/residency)
and [GPU upload specification](https://microsoft.github.io/DirectX-Specs/d3d/D3D12GPUUploadHeaps.html)
were checked against `Host::copy_send`, `signal_copies`, `behind_copies` and
`card_mapped_supported`. The current GPU-upload path queries OPTIONS16 and falls
back on failure. Windows 11 behavior is not assumed on this Windows 10 machine.

## Gameplay record

The first resumed baseline (`baseline-01`) exited normally, retained the frozen
settings hash `e03ffa4a26ca55042cc9ca5713bdb13399811383e2dd3c8d51f648ae435832dd`,
and closed its capture without dropped records. It did not enter a controlled
gameplay scene: focus attempts were interrupted by Windows task switching and
another application. Its 15,097 source-present records have no observed internal
render dimensions and are excluded from gameplay performance results.

The user subsequently made the desktop available for controlled captures. The
capture series must run after build/test activity has stopped. A menu, startup
pipeline warm-up, source counters alone or a 60-FPS HUD cannot establish the
required baseline.

P2 CPU redesign, P3 submission redesign, P4 residency redesign, P5 RT optimization
and P6 shader execution optimization are **NOT IMPLEMENTED** in this cycle.
P7 is **PARTIALLY IMPLEMENTED** through evidence and cohort rejection tests.
No hardware-bound stopping conclusion, accepted end-to-end speedup, issue, PR,
package, publication or release-readiness claim is made.
