# Native source-frame measurements

Use `series-baseline.json` with `prepare.py --series` and
`build-experimental.ps1 -SeriesPath` for profiling with the unchanged pinned
translator and compatible existing shader/PSO entries. The default `series.json`
also includes the independently tested shader correctness fix; its translator
source identity changes. Neither path deletes an existing cache.

The runtime implementation is applied to a separate derived VODKA workspace,
starting at v0.5.4 plus the exact ArgenLARP F10 integration. Do not build the
historical runtime in this product checkout for this experiment.

`prepare.py` verifies the integration and ordered performance-patch SHA-256s,
applies them in a new worktree and checks the resulting complete Git source-tree
identity. `build-experimental.ps1` requires that exact clean source tree and
records its commit, release flags and executable hash in a separate target
directory. The experimental executable identifies itself as `perf-dev`; the
production launcher's original hash approval remains intact.

Use the runtime's explicit `run --performance-output <new-directory>` argument.
It keeps graphics configuration and Frame Generation selection unchanged. The
normal runtime path collects nothing. The argument accepts only a new directory
outside the source tree; it never overwrites previous evidence. Optional
`--performance-gpu` reuses existing cardzones queries and fence-completed
readbacks. It adds profiling overhead and is excluded from final FPS acceptance.
There are no new `LARP_*` switches.

`frames.csv` records title PresentX calls with source IDs, origin tokens and QPC
brackets, plus cumulative CPU preparation, host command-list batches, draws,
dispatches, dynamic descriptor requests/slots/refusals and PSO counts. Output
and upscaler render sizes are observed independently. Zero render size means
unknown, never native resolution. A returned host-present result is a
submission milestone; it does not prove a visible or distinct gameplay frame.
The analyzer requires independent ETW correlation and gameplay observation.

The measurement follow-up takes render dimensions from actual upscaler dispatches
and clears them at each source present. A frame with conflicting sizes is
ambiguous. Engine PID, workload QPC frequency and the final runtime hash are also
checked. Complete intervals bracketing both scene-window edges are retained:
the slow final frame cannot be discarded because its next frame is late.

GPU intervals in `gpu-spans.csv` are per host graphics/compute command list,
read only after its existing fence lands. `clocks.csv` retains GPU/QPC clock
calibration. Never add graphics and compute durations to infer frame time:
those queues overlap. A gap between timestamped lists can include uninstrumented
work, queue waits and readback, so it is not automatically idle hardware.
Copy-queue GPU timestamps are unavailable in this patch. RT timing describes
the marked build interval, not all ray traversal or the complete RT pipeline.

The stage-attribution follow-up writes `cpu-stages.csv` and `gpu-stages.csv`
when `--performance-gpu` is selected. CPU stage times reuse the submission
boundaries already present for Tracy. Nested waits and host calls interrupt
their parent stage, and the parent resumes after the nested scope. These are
exclusive times per thread; simultaneous work on several threads can exceed
the scene's elapsed time. Segment counts are timer segments, not API-call counts.
These are QPC elapsed intervals, including descheduling and unmarked waits,
not sampled CPU running time. The CSV's `work_ticks_total` is cumulative elapsed
stage time; the analyzer labels the result `exclusive_elapsed_ms`.
Names refer to existing source boundaries: the `Lock` stage includes work before
the transition to `Plan`; use the separate submission-lock counter for actual
mutex waiting. Cumulative samples include completed segments only.

`series-transfers-tested.json` also records render sizes on the submitted recording,
the title plane's frame token, and sampled memory pools. It includes the
preserved unfinished stage work plus upload attribution. `transfers.csv` records
successful host batches with submission IDs, QPC preparation brackets and
input/output counts and bytes for fed-heap, buffer-object, taken-buffer and
geometry uploads. Copy-queue and graphics scatter routes remain separate.
Overwritten input bytes are not counted as submitted bytes. Scatter counts name
the planner's ranges, not shader dispatches. These records establish neither
PCIe bandwidth nor GPU copy duration. Batches crossing scene edges are excluded
whole by the analyzer; it never distributes their bytes proportionally.

The CPU stages `HeapDrain`, `OwnedDrain`, `CopyPlan` and `CopyAllocator` split
the aggregate `SmallSend` work. They use the existing exclusive scope timers
only with `--performance-gpu`. The transfer export performs no input walk when
profiling is disabled and adds no queue waits or barriers. The analyzer also
reports each DXGI sample against its contemporaneous budget; this is allocation
accounting and cannot establish an eviction or physical residency by itself.

GPU categories partition each fence-completed list's existing query spans into
draws, compute, RT builds, Ray Reconstruction, upscale, copies, preludes,
presentation, other layer work and work preceding the first draw/dispatch.
Draw categories include combined graphics stages; compute includes shader-side
ray queries. Query spans also include work recorded after their named mark.
They cannot isolate traversal, pixel shading or hardware RT-core utilization.
Category totals at scene-window edges use a proportional estimate. Reversed
queries and totals that do not partition a list are rejected by the analyzer.
The same profiling argument also enables the existing `cardzones` named-work
report in the runtime log, including shader hashes, submission gaps and sampled
query-readback cost. It preserves the existing per-list query limit and reports
marks omitted when that limit fills. No environment variable is injected.

The analyzer streams long-session GPU records and uses a binary search for the
nearest queue calibration. It retains only intervals inside the selected scene,
keeps each queue's frequency, and subtracts integer ticks before conversion.
Missing clocks stay unknown. Profiling results remain excluded from final native
FPS acceptance even when source/presentation correlation succeeds.

Reproduce this profiling arm with `series-stages.json`; the original
`series-baseline.json` and `series.json` are retained. The stage arm omits the
shader translator backport and leaves the original cache inputs unchanged.

`memory.csv` samples process working set/private bytes, physical/commit
headroom, local and non-local DXGI usage/budgets on the export worker. A bounded
record channel never waits in a game frame. Lost records invalidate completeness.
A crash or failed write leaves an `INCOMPLETE` marker. Normal shutdown flushes
the files and records completeness in `capture.json`.

Enter the reproducible scene with copied saves and warmed compatible caches.
Call `measure.ps1` with the actual PID, expected image, PresentMon path, settings,
save, route and scenario. It verifies the PID and FG Off, hashes inputs, records
QPC, and captures a 15-second warm-up plus 120 seconds by default. It changes no
settings or inherited environment. Use 300-second measurements for each of the
five final stress runs. `nvprofile_read.py` reads the existing driver profile
without setting it; the pinned runtime otherwise tries to set its shader heap
bit at startup, which this program forbids changing for a benchmark.

`run.ps1` replays an existing production launcher preview with a verified runtime
and a fresh copy of an immutable data template. It records data/settings hashes,
argv, image identity and shutdown logs without modifying the template. This is
explicitly a command replay, not certification of a launcher that rejects its
preserved settings. Candidate binaries require their matching dependencies in
an isolated runtime directory. Do not replace the production launcher's approved
hash or installed executable.

Pass `-LaunchRecord <launch>/process.json` to `measure.ps1` for the actual child
environment fingerprint. The record must match the PID, image hash and settings
path. Data/bindings isolation paths are normalized; rendering and scheduling
switches remain exact. A source-frame report without this identity cannot pass
acceptance or enter the repeated-run comparison.

`measure.ps1 -InputPolicy fixed-camera` invalidates runs with external input,
focus loss, runtime exit or any observed settings change. Five seconds of extra
capture cover tool startup and the complete final interval; these seconds do
not extend the requested analysis window. A preserved baseline lacking engine
telemetry can be analyzed with `--external-baseline`; its result always states
that independent source-frame verification is unavailable and cannot pass native
FPS acceptance.

Record gameplay and visual observations in the workload only after making
them. Then run:

```powershell
python tools/native-perf/analyze.py --capture <engine-capture> --presentmon <run>/presentmon.csv --workload <run>/workload.json --output <new-report.json>
python tools/native-perf/compare.py --before <baseline-1.json> <baseline-2.json> <baseline-3.json> --after <candidate-1.json> <candidate-2.json> <candidate-3.json> --output <new-comparison.json>
python -m unittest discover -s tools/native-perf -p 'test_*.py' -v
```

The report matches the actual DXGI Present QPC (`TimeInQPC`), not
`CPUStartQPC`, to the title's call bracket. Multiple swap chains, missing or
duplicated IDs/tokens, generated/unknown external frames, active FG, incomplete
coverage and changed settings prevent acceptance. Lows use the mean duration
of the slowest 1%/0.1% of frames; percentiles use linear interpolation. Every
frame above 16.667 ms is counted. A single report can be TESTED; five separate
five-minute stress runs and functional/memory validation are still required.

Current limitations: no per-core effective clocks/temperatures, CPU cache-miss
data, resource-eviction counter or copy-engine timeline. Use ETW/WPA and an
installed hardware profiler for these. CPU preparation is cumulative submission
work, excludes earlier lock waits and is not GPU time. Baseline startup captures
remain startup evidence, regardless of an overlay's FPS value.
