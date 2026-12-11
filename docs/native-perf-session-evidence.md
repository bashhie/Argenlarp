# Native performance engineering evidence

The native 60 FPS objective is **BLOCKED**, not achieved. This record distinguishes
visible gameplay, presentation samples, source-frame verification and accepted
performance improvements. No package, issue, PR or publication is produced.

## Preserved identities

- Product: `22c75a97849749f9ee02b40baaf4ea82b98bbb74`, isolated branch
  `perf/native-frame-program-20261211`.
- Upstream: VODKA v0.5.4, `901ec6ca149c3440dbd732abfc98f64d00438ffe`.
  The original `upstream/vodka` reference remains clean and detached at this pin.
- F10/identity patch SHA-256:
  `181ada1b6893b5457e3820b719612a6767b2fd78470e5437c73d964ccc5160f6`.
- Shipped baseline runtime SHA-256:
  `73a2f2721af8b463f776ff16c6d0458cdc016d1b6f52a4629dc5b0fa5d6c03b7`.
- Existing three-patch experimental release: commit `15d0498`, SHA-256
  `206d7c5d881c09af99828c378a35157e1f3446d37c53be766d52fcd762c2e075`.
  Its fat-LTO, x86-64-v3, single-codegen-unit build completed successfully in
  12m24s. This executable is not the instrumented baseline or a verified release.

The original checkout's deleted launcher files, original derived integration
worktrees, existing commits, untracked engineering files and previous outputs
were retained. The continuation's initial files and tool hashes were copied into
the external evidence directory before editing. Original user settings, launcher
preferences and integration-patch hashes matched their initial snapshot.

Hardware was independently queried: Ryzen 7 5700G, 8 cores/16 threads; approximately
32 GiB RAM; Windows 10 Pro 19045; RTX 5060 Ti, NVIDIA-reported 8151 MiB, driver
621.47; 1920x1080 output, Windows-reported 74 Hz. Win32_VideoController's truncated
AdapterRAM value was not used as the VRAM capacity.

## Actual gameplay and the first capture

The preserved executable entered an exterior scene from copied saves after its
startup pipeline batch finished. Screenshots show a controllable vehicle, world,
lighting, foliage, geometry and HUD. Later screenshots show movement to another
location and vehicle. These observations establish visible gameplay only; they
do not certify image equivalence, audio, every effect or a repeatable route.

The production launcher rejects the preserved `language = es` entry. The runtime
itself logs that key as unknown and ignores it. The existing launcher's exact
preview argv/environment was therefore replayed against the verified executable
with isolated data and an existing-cache copy. This remains a launcher-path
limitation; replay is not claimed as production-launcher certification.

One 15-second warm-up plus 120-second PresentMon capture completed writing before
the PowerShell wrapper reported an unavailable exit code. Its raw data remains
useful diagnostic evidence, but the attempt is **BLOCKED** for acceptance.
The settings and route also changed during this setup session. No A/B result
may use this attempt as an immutable controlled baseline.

| Measurement | Diagnostic attempt | Accepted before | Accepted after |
| --- | ---: | --- | --- |
| Presented average FPS | 25.37 | unavailable | unavailable |
| Presented median FPS | 27.99 | unavailable | unavailable |
| Presented 1% low FPS | 7.58 | unavailable | unavailable |
| Presented 0.1% low FPS | 4.96 | unavailable | unavailable |
| Presentation interval p50 / p95 / p99, ms | 35.73 / 64.72 / 96.15 | unavailable | unavailable |
| Maximum presentation interval, ms | 224.53 | unavailable | unavailable |
| Intervals above 16.667 ms | 2995 / 3046 | unavailable | unavailable |
| Long frames over 50 ms per minute | 229.87 | unavailable | unavailable |
| PresentMon CPU busy mean, ms | 38.57 | unavailable | unavailable |
| PresentMon GPU busy mean, ms | 28.69 | unavailable | unavailable |
| PresentMon GPU wait mean, ms | 10.60 | unavailable | unavailable |
| Engine CPU preparation / GPU execution | unavailable | unavailable | unavailable |
| Local budget / shared memory / peak RAM | raw startup/process observations only | unavailable | unavailable |

All external frame types in that selected window were `Application`. The shipped
executable lacks the new engine capture, so one-to-one source-frame correlation
is unavailable. Presented FPS is not relabelled as independently verified native
rendering FPS. PresentMon CPU busy is not engine CPU preparation. The baseline
log's “on the GPU” value measures CPU waiting, not timestamped GPU execution.

The user selected the latest graphics choices for subsequent experiments.
After normal shutdown (exit 0), the frozen data template retains Frame Generation
off, DLSS Balanced, 1080p, 60 FPS cap, one-level-down textures, HDR off, Ray
Reconstruction on and ultra soft shadows. These final choices supersede the
earlier transient HDR-on selection. Frozen settings SHA-256:
`e03ffa4a26ca55042cc9ca5713bdb13399811383e2dd3c8d51f648ae435832dd`.
No original settings file was edited to establish this template.

## Measurement implementation follow-up

The follow-up records actual upscaler-dispatch dimensions per source present,
clears them at the next present, and reports conflicting dimensions. It adds
the engine PID to completed-capture metadata. This prevents settings-derived or
stale render dimensions from establishing native-resolution claims.

The analyzer retains complete frame intervals across both scene-window edges;
a slow final frame cannot disappear because its next frame falls outside the
requested duration. Engine PID, QPC frequency, unchanged runtime hash and actual
dispatch observation are required. Presentation-only baseline export always
states that independent source verification is unavailable.

The capture wrapper keeps PresentMon's process handle until its exit status is
read, records a five-second guard beyond the measurement window, and monitors
settings hashes, runtime lifetime, foreground focus and input activity. A
fixed-camera test with input or a transient configuration change is invalid.
`run.ps1` makes a new data copy per launch and records its hashes. It never edits
the immutable template or the production launcher's runtime approval.

The instrumentation uses no new runtime environment switch, changes no visual
algorithm and makes no FPS-improvement claim. Optional GPU timestamps remain
profiling overhead and cannot establish final production-equivalent FPS.

At runtime commit `e239f0296b580274d8f09de5fce8c1260d037f5f`, the complete
workspace passed **727 tests, 0 failed, 23 ignored**, across 30 suites using
`--test-threads=1` and the application Agility 1.620.2 serializer. The preceding
run's single failure was the native-window focus assertion with a competing game
window; its log remains. Fifteen Python analyzer/launch-harness tests also pass.
The launch test invokes `--version` only and is not a rendering benchmark.
Clippy for the changed GPU package completed successfully with inherited warnings;
the test-module ordering warning was resolved without suppressing warnings.

## Next bottleneck decision

| Rank | Hypothesis and evidence | Confidence and ceiling | Falsification |
| --- | --- | --- | --- |
| 1 | GPU execution and its dependencies exceed the frame budget: diagnostic PresentMon GPU busy averages 28.69 ms, with 10.60 ms attributed waiting. | Medium that GPU work matters; low for the exact stage. No hardware-bound ceiling is established because workload/configuration were uncontrolled. | Repeat from the frozen save, correlate source frames and fence-completed queue timestamps, then attribute expensive shader/RT stages. |
| 2 | First-use PSO creation contributes long frames after startup. The saved runtime log contains demand stalls of 52–66 ms after the warm-up batch. | High that stalls occurred; unknown contribution in a repeated fully warmed route. Cannot explain sustained FPS without measured time share. | Repeat the same route and show whether PSO misses and long frames persist. |
| 3 | Submission preparation contributes serial CPU work. Saved log samples report about 8 ms of preparation, but no matched dependent-chain trace exists. | Low for a local gain from DILIH-style submit-ahead. Estimated improvement is unknown. | Correlate preparation wall/lock time with GPU gaps; reject a rewrite if rendering remains limited by required GPU execution. |
| 4 | VRAM pressure or PCIe activity contributes stalls. NVIDIA samples approach the 8 GB card's capacity. | Low: global allocation is not per-process residency, and budget/evictions are not yet correlated. | Use the new DXGI local/nonlocal samples with queue/copy traces. |

CPU scheduling, barriers, allocator, RT and shader-performance redesigns remain
**NOT IMPLEMENTED** pending that decision. Five consecutive five-minute stress
runs, three accepted matched A/B repetitions, image comparisons, Debug Layer/GBV
and detailed PIX/Nsight captures remain **BLOCKED**. The first instrumentation
patch is implemented; the complete seven-family program is not complete.

Evidence lives outside Git at `D:/ArgenLARP-builds/native-perf-20261211` and
`C:/Users/Nico/AppData/Local/Temp/opencode/argenlarp-native-perf-20261211`.
The first attempt's files are `baseline-controlled-run-1/presentmon.csv`,
`gpu.csv`, `process-memory.json`, `workload.json` and `external-report-reviewed.json`.
The original baseline's complete logs and exit record are under
`baseline-startup-attempt`; continuation tests and preservation snapshots are
under the temporary evidence directory's `continuation` folder.

The subsequent `baseline-approved-reused-cache-01` launch uses the same existing
`baseline-cache` directory and a new data copy with the frozen settings hash.
Its settings remained unchanged and it exited 0 after a window-close request
at startup. It is not a gameplay or performance validation run. Its complete
stdout, stderr, argv, PID and hashes are retained. The simultaneous build/test
activity would have excluded it from FPS comparisons even if it had continued.
