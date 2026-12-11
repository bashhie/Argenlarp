# Native frame program: stage attribution cycle

The native 60 FPS target is **BLOCKED**. No performance improvement or hardware
limit has been established by this cycle. This record supplements the inherited
`native-perf-session-evidence.md`; earlier work is not presented as newly implemented.

## Source and preservation

The implementation target is the separate derived runtime at
`D:/ArgenLARP-builds/native-perf-20261211/continuation-r2/runtime`, branch
`perf/native-stage-attribution-20261211`, starting at `dfbbb9a` (complete tree
`c38ce57101dab4cd3bae350f3820fcbba98c75dd`). It reproduces VODKA v0.5.4,
`901ec6ca149c3440dbd732abfc98f64d00438ffe`, plus the F10 integration and inherited
baseline instrumentation/read-only driver inspection. The inherited shader
correctness backport is excluded from this profiling arm to preserve shader inputs.

The product branch is `perf/native-stage-program-20261211`. Its initial commit
`862a99a` snapshots the existing untracked performance tools and reports in a new
worktree. The original worktrees, untracked files, deleted launcher files, builds,
caches and running baseline were retained. The F10 integration patch digest is
`181ada1b6893b5457e3820b719612a6767b2fd78470e5437c73d964ccc5160f6`.

Initial snapshots are outside Git under
`D:/ArgenLARP-builds/native-perf-20261211/continuation-r2`. They include original
Git status, worktree identities, process identities, tool/patch copies and hashes.
Original settings and launcher preferences matched their earlier recorded hashes.
No issue, PR, package, publication or release approval is part of this work.

## Measurements and blockers

Independent queries confirm Windows 10 Pro 19045, Ryzen 7 5700G (8C/16T), about
32 GiB RAM, RTX 5060 Ti (8151 MiB reported by NVIDIA), driver 621.47 and
1920x1080 output at Windows-reported 74 Hz. Win32's truncated AdapterRAM field is
not used as the VRAM capacity. No clocks, power, policy, BIOS or driver changes
were made.

The existing instrumented baseline process is PID 16236, executable SHA-256
`2555c99086623bc8ba1dcccb290644349433ada00680ea64c0a58fb3984ff58a`. Its settings
hash is `e03ffa4a26ca55042cc9ca5713bdb13399811383e2dd3c8d51f648ae435832dd`:
FG off, DLSS Balanced, 1080p, 60 FPS cap, unchanged texture/RT options. Observed
dispatch samples include 1120x624; missing per-present dimensions remain unknown.
This is upscaled rendering, not native-resolution rendering.

The first 15-second warm-up / 120-second capture completed with PresentMon exit 0
and unchanged runtime/settings/save hashes, but input and focus monitoring
invalidated it. It is an uncontrolled presentation diagnostic, not an accepted
native baseline or an A/B result. Its average was 48.68 presented FPS, 1% low
19.24, p50/p95/p99 16.70/34.34/43.49 ms, maximum 142.42 ms and 3815 of 5843
intervals over 16.667 ms. Raw CSV, GPU telemetry, monitor samples, workload and
rejected report are retained in `profile-bridge-1`.

WPR CPU/GPU recording failed before capture with `0xc5585011`, "Failed to enable
the policy to profile system performance." The installed recorder/exporter does
not establish an available trace. The policy was left unchanged. PIX and Nsight
were not found in the inspected installations. This motivates extending the
runtime's existing profiling boundaries instead of guessing at a bottleneck.

## P1B: submission and GPU stage attribution

| Field | Result |
| --- | --- |
| Status | IMPLEMENTED; independent source reproduction TESTED; build and in-game validation pending |
| Problem | Aggregate preparation/list timing cannot identify the expensive stage; large GPU logs were loaded in full and rescanned calibration samples for every list. |
| Original | Source-frame/cumulative counters and per-list GPU/RT spans; optional Tracy CPU stage boundaries and environment-controlled named GPU reporting. |
| Implementation | Reuse existing CPU boundaries with exclusive nested timers; fixed-size GPU category totals after fence completion; reuse named GPU reports with the explicit profiling argument; stream GPU records and binary-search calibrations. |
| Runtime files | `nativeperf.rs`, `nativeperf/stages.rs`, `submitzones.rs`, `cardzones.rs`. |
| Product files | `tools/native-perf/analyze.py`, `test_stages.py`, `README.md`, performance patch/series and this report. |
| New switches | None. Detailed attribution uses the existing `--performance-gpu` profiling argument. |
| Synchronization | No GPU waits, queue order, barriers, resource ownership or rendering algorithms changed. Timers are confined to their creating thread. |
| Cache compatibility | Translator sources, shader inputs, PSO descriptions and blob keys unchanged; no cache deletion or migration. |
| Memory | Fixed CPU counters and per-event category array; two buffered exports. Analyzer retains measured-window GPU intervals instead of all session dictionaries. Hardware memory impact not yet measured. |
| Regression coverage | Nested CPU attribution, GPU category partitioning/reversed queries, large timestamps, per-queue frequency, missing clocks, overlapping queues and counter resets. Python: 20 passed, zero skipped, including the installed runtime's `--version` isolation fixture; Rust checks pending. |
| Performance | Before/after native FPS unavailable. Instrumentation and analyzer changes are not claimed as sustained gameplay optimizations. |
| Visual/gameplay | Pending compiled candidate execution. |
| Limitations | GPU draw stages are combined; compute includes ray queries; marked intervals include following work. Missing copy-queue/per-core/eviction traces and profiling overhead prevent final acceptance. |

## Research continuation

Direct remote checks still identify VODKA v0.5.5 at
`8c65543e1b02bdb7c3c84e28a6f285f5685c7121` and DILIH at
`2409bb1a235f0c61b5494c08a32bba0695d637e0`. Their submission/manifest sources and
DILIH's alternating fixed-save benchmark script were inspected. DILIH's script
changes environment switches and replaces runtime/data paths; it is not run here.
Its measurements cannot substitute for this machine's baseline.

LarpCity's current remote HEAD is now `6827bce9a3dcdfbc93f66ce824aa47deab1ad6b9`.
Its new guarded-use shader pass is opt-in and is not imported without workload
and correctness evidence. ProjectGTAC HEAD `76130ee3da9954586430e8fa6c31c9b11fa86b13`
still supplies architectural descriptions without a verifiable implementation.
The original GIMZZY V3 archive provenance remains unverified; no source is copied
from an unverified archive.

Microsoft's timing, resource-barrier and residency rules were checked. GPU clock
frequency is queue-specific; absolute GPU/QPC values are calibrated before
comparison. Decay occurs at completed ExecuteCommandLists boundaries. GPU-upload
support is feature-queried in the existing runtime; Windows 11 behavior is not
assumed on Windows 10. No barrier/residency rewrite is accepted without profiling.

The baseline process subsequently exited with code 0 after a window-close
request. Its capture covers 20:29:45–21:02:22 UTC and reports zero dropped
records. The title's suspend callback did not finish within its existing
timeout; capture completion is not a claim of complete functional shutdown
certification. Three subsequent 120-second fixed-camera attempts all had input;
one also lost focus. Their unchanged-settings records and rejected data remain
available. No repeated fixed-camera baseline is claimed.

P1B runtime commit is `242696d804b17ec08583b835ff81b8794020bab2`, four files,
299 additions / 16 deletions (gross lines). Independent application from the
pristine pin reproduced complete tree `8ce491885de36e59cbcf67e80b52d46fa0e1c3d9`.
The ordered patch and digest are recorded in `series-stages.json`.

## Correlated diagnostic windows

These are three changing gameplay windows from the inherited instrumented
baseline, **not** repetitions of the same scene and **not** before/after arms.
Every engine source bracket matched exactly one external Application present:
2995/2995, 4926/4926 and 3522/3522. Engine FG counters were zero. Source interval
statistics retain complete intervals bracketing the requested 120-second window.
The screenshots establish observed driving/exterior/interior gameplay separately;
they do not establish complete visual correctness or audio validation.

| Measurement | Window 1 | Window 2 | Window 3 |
| --- | ---: | ---: | ---: |
| Source-present average FPS | 24.90 | 41.04 | 29.33 |
| Median FPS | 27.38 | 60.00 | 29.75 |
| 1% low FPS | 7.60 | 12.58 | 9.34 |
| 0.1% low FPS | 3.59 | 8.43 | 6.26 |
| Frame p50, ms | 36.52 | 16.67 | 33.62 |
| Frame p95, ms | 74.41 | 53.14 | 58.32 |
| Frame p99, ms | 99.10 | 68.86 | 78.55 |
| Maximum interval, ms | 474.50 | 179.76 | 179.23 |
| Intervals over 16.667 ms | 2868 / 2994 | 3813 / 4925 | 3218 / 3521 |
| CPU preparation work/source interval, ms | 19.08 | 7.06 | 12.77 |
| PresentMon GPU busy mean, ms | 31.61 | 16.66 | 26.78 |
| Timestamped graphics-list coverage/source interval, ms | 29.15 | 14.14 | 24.22 |
| Marked RT builds/source interval, ms | 1.53 | 0.35 | 0.90 |
| Local usage peak, GiB | 7.20 | 7.13 | 7.17 |
| Non-local usage peak, GiB | 0.82 | 0.83 | 0.83 |
| Process private bytes peak, GiB | 20.73 | 20.54 | 21.07 |
| Working set peak, GiB | 13.48 | 13.45 | 13.28 |
| New PSOs | 3 | 1 | 1 |
| Draws/source interval | 6918.71 | 2598.50 | 4136.78 |
| Host graphics lists/source interval | 120.06 | 59.63 | 102.81 |

Source correlation establishes measurement agreement, not acceptance. Input,
focus in window 2, GPU profiling overhead, incomplete per-present render-size
observation and missing full visual certification keep these reports **BLOCKED**.
GPU busy, GPU query coverage and CPU work have different definitions and must
not be added. Uncovered timestamp intervals are not proven hardware idle.

DXGI samples exceeded their contemporaneous local budget by as much as 275,
384 and 322 MiB. Local budget minima were 6.82, 6.74 and 6.84 GiB. The PCIe link
was observed at generation 3, width 8 throughout the hardware samples. Maximum
sampled GPU temperatures were 66.1, 67.5 and 63.16 C; mean graphics clocks were
about 2772, 2754 and 2754 MHz. Raw clock-event masks were `0x400`; this report
does not infer a thermal/power limitation from an undecoded mask. Hardware samples
include warm-up/guard time; DXGI summaries use the measurement windows.

Non-local allocations can include intentional upload/readback resources. Shared
usage alone does not prove WDDM evictions or a PCIe bandwidth bottleneck. Pool,
eviction and transfer attribution remain necessary before a residency rewrite.

## Ranked next hypotheses

| Rank | Evidence and confidence | Ceiling / predicted gain | Next falsification |
| --- | --- | --- | --- |
| 1 | Required GPU work/dependencies dominate demanding windows: 24–29 ms of timestamped list coverage and 27–32 ms external GPU busy. Medium confidence in GPU relevance; precise shader stage unknown. | Local frame-time gain unknown; a hardware lower bound is not established by an instrumented, changing scene. | Use named GPU/category reports from P1B in an immutable scene; measure query overhead separately. |
| 2 | Local residency pressure: usage exceeds dynamic budget by 275–384 MiB. High confidence in over-budget accounting; low in attribution to a specific pool or stall. | Memory headroom needed is measured; frame-time benefit unknown. | Attribute inactive allocations, pool slack and actual copies; reclaim only safe unused resources and repeat matched A/B runs. |
| 3 | Serial submission preparation contributes 7–19 ms of work. Medium confidence that work exists, low that all of it is on the dependent frame chain. | Work is not a recoverable wall-time estimate; predicted gain unknown. | Exclusive CPU stages plus queue gaps determine whether preparation overlaps required GPU work. |
| 4 | AS construction is the principal RT limitation. Existing marked builds account for only 0.35–1.53 ms. Low confidence in this as the leading bottleneck. | Removing the entire marked interval could recover no more than its measured duration before accounting for overlap. | Separate ray-query shader/RR cost from builds; reject an AS rewrite if builds remain small. |
| 5 | Demand PSO creation explains sustained low FPS. Only 1–3 new PSOs in each two-minute window. Low confidence for average FPS; possible contribution to individual hitches. | Steady-state gain unknown and likely small for these windows. | Repeat a fully warmed route and correlate remaining misses with long frames. |

The first workspace attempt reached application build preparation and stopped at
the integration guard because its test environment lacked `ARGENLARP_PATCH_SHA256`.
The original failure log remains. The rerun supplies the unchanged integration
digest and current performance commit; no guard or source was weakened.

P2 CPU redesign, P3 submission redesign, P4 allocator/residency redesign, P5 RT
optimization and P6 shader execution improvements are **NOT IMPLEMENTED** in
this cycle. P7 is **PARTIALLY IMPLEMENTED** through capture rejection/regression
coverage; no validated performance comparison, final stress series or release
certification exists. There is no accepted before/after FPS table yet.
