# First performance-program patches

Work in progress. The native 60 FPS target is not verified.

The isolated runtime branch is `perf/argenlarp-native-runtime-20261211`.
Its baseline commit `f75779d` reproduces the unchanged v0.5.4 + ArgenLARP
integration. The product branch `perf/native-frame-program-20261211` retains
the integration patch and an ordered, hashed performance series under
`argenlarp-integration/performance`. Original worktrees, builds and caches remain.

| Identifier | Runtime commit | Resulting implementation | Validation and limits |
| --- | --- | --- | --- |
| P1 instrumentation | `c03554e` | Source PresentX IDs/origin tokens and QPC brackets; cumulative preparation, wall/lock times, draws, command-list batches, descriptor allocation and PSO counters; bounded background CSV export; optional existing fence-completed GPU query spans; memory and clock samples. Eleven files, +603/-9 gross lines. | IMPLEMENTED, TESTED: three Rust regressions. Capture is explicit by CLI; no graphics or `LARP_*` switch changes. No gameplay FPS improvement is attributed to instrumentation. |
| U1 VODKA v0.5.5 select fix | `0ecce6f` | Removes dead demand before backward guarded-select specialization and skips dead select roots. The source-keyed shader cache naturally changes; existing caches are not deleted. One file, +94 gross lines, including two tests. | IMPLEMENTED, TESTED: the local read-only-consumer regression failed before (100 instead of 1), then passed with the fix; full shader package: 155 passed, 7 existing ignored. Wave-specific hardware/corpus and image comparisons remain BLOCKED. The correct fix is smaller than 100 lines; no filler was added. |
| I1 configuration preservation | `15d0498` | Renderer startup reads existing NVIDIA profile values and never creates an application/profile, sets a setting or saves the driver database. The existing explicit `nvprofile` utility remains available and was not invoked. Two files, +301/-86 gross lines, including formatting. | IMPLEMENTED, TESTED: missing application, missing setting, zero value, existing bit and query failure execute no mutation callbacks and close every session. Gross line count includes formatting and is not a meaningful-code count. No FPS gain is claimed. |
| P1 measurement follow-up | `e239f02` | Actual per-present upscaler-dispatch dimensions, expiration and ambiguity tracking; completed capture PID. Moves the NVAPI test module behind production items to resolve the new Clippy ordering warning. Three files, +128/-61 gross lines; module movement is not implementation growth. | IMPLEMENTED, TESTED: four capture regressions pass, including stale/conflicting dimensions. Product analyzer and launch harness: 15 tests pass. New complete-workspace and optimized profiling-baseline builds are recorded separately; gameplay correlation remains pending. |

Product tools add independent PresentMon correlation and repeatable measurements.
Fifteen tests cover duration tails, invalid intervals, duplicated/generated frames,
multiple swap chains, missing timing, GPU overlap, and refusal to accept a menu
fixture even at 100 FPS. Thirteen existing integration/packaging guard tests pass;
running those tests does not package or publish the experiment.

Patches reproduced independently from the pristine pin produce the exact same
complete three-patch Git source tree: `180b7478b1b169b339d045d95aad1be35351aca7`. Commit IDs
differ when reproducing commit timestamps; source-tree identity does not.

The four-patch candidate tree is `9c227315cb371124ab38b7313b2b1966ccd148eb`.
A separate profiling baseline omits U1 and retains the exact pinned shader inputs:
`series-baseline.json`, tree `c38ce57101dab4cd3bae350f3820fcbba98c75dd`.
It was independently reproduced from the pristine pin with identical complete
tree identity. This prevents profiling from introducing translator cache misses.

## Build and correctness status

Cargo check passed. The full workspace passes with `--test-threads=1`, all
targets and `--no-fail-fast`: **726 passed, 0 failed, 23 existing ignored**.
The same Agility 1.620.2 serializer as the runtime was explicitly selected for
the root-signature test; no root flags were removed. The earlier parallel run
found two null-event fence timing failures and one native-window GDI accounting
failure. A second run suffered an external window-focus change; the final run
had no competing capture/focus actions. These failures remain in the evidence,
and default parallel execution is not reported as passing.

The follow-up's first complete-workspace attempt reached application compilation
but exceeded its five-minute execution limit. A rerun passed every GPU test but
failed the native-window foreground-focus assertion with a competing game window.
The final rerun, with no game window, passed **727 tests, 0 failed, 23 ignored**
across 30 suites. All earlier logs remain. See
`docs/native-perf-session-evidence.md` for the current gameplay/capture status.

Clippy completed successfully for the first three patches, with inherited
warnings and one new test-module ordering warning. The follow-up moves that test
module and samples render dimensions from the upscaler dispatch. The optimized
build of the first three commits is recorded independently from that follow-up.
No warning was suppressed.

## Gameplay and performance status

The actual preserved V2 pair was attempted through the production launcher.
It rejected the existing `language = es` setting. Original settings remain
unchanged. Its exact preview command/environment was replayed against the same
verified runtime in a separate installation, data folder and copied cache.
The title reached its profile screen, then input was held while about 100,000
pipeline jobs warmed. This is startup, not gameplay.

| Required result | Before | After | Status |
| --- | --- | --- | --- |
| Average / median native FPS | unavailable | unavailable | BLOCKED until representative gameplay |
| 1% / 0.1% lows | unavailable | unavailable | BLOCKED |
| Frame-time p50 / p95 / p99 / max | unavailable | unavailable | BLOCKED |
| Frames over 16.667 ms | unavailable | unavailable | BLOCKED |
| CPU preparation / GPU execution | unavailable | unavailable | BLOCKED |
| Local / shared GPU memory, peak process RAM | startup observations only | unavailable | BLOCKED for matched gameplay |
| Five consecutive five-minute stress runs | not run | not run | BLOCKED |
| Visual/audio/input regression checks | profile screen only | not run | BLOCKED |

The startup PresentMon file contains application-frame events, but its menu and
compilation workload is excluded from the gameplay table. Original settings and
launcher preference hashes still match their initial snapshot. Experimental
settings differ only by the explicitly requested Frame Generation Off.

No CPU submission, residency, barrier or RT redesign has been accepted as a
performance improvement yet. Those changes require a local measured bottleneck
and repeated equivalent gameplay; upstream results are not substituted for it.
