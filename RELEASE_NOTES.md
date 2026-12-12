# ArgenLARP engineering candidate

Product version: **2.0.0-rc.1**. Start `argenlarp-launcher.exe`; its approved
manifest selects `runtime/argenlarp.exe` before configuration and initialization.

Runtime source: `ee05228`, on `perf/argenlarp-release-runtime-20261212-r4`.
The source archive includes that exact runtime checkout alongside the product
and its historical pristine integration reference. The manifest separately
identifies the runtime's VODKA v0.6.0 base and the ArgenLARP integration patch.

Gameplay validation: **BLOCKED**. Packaging precedes the mandatory interactive
acceptance test; this archive is an engineering candidate, not a stable release.
The actual package validation record lists observed commands and results. A
build, unit test or launcher configuration child does not certify gameplay.

The preserved predecessor `cff60c3` completed 913 workspace tests with zero
failures and 37 ignored tests. Its strict Clippy gate failed. This successor
fixes the declared Rust minimum, bytecode API naming, typed native exports,
intentional resource ownership and target diagnostics. Its own immutable
validation results must be checked separately; predecessor counts do not
certify the successor.

All source-bound binary hashes, dependency hashes and source trees are in the
runtime manifest and source manifest. Existing cache and history data remain
preserved. Gameplay tests require independent profile/save/cache copies.

Allocator CPU benchmarks remain synthetic. No controlled native FPS gain or
long-session stability is established by them. Frame Generation must be off
for native FPS measurements; warm and cold startup are separate cohorts.

The retained Xbox inventory covers 88,744 creation records, including 86,062
graphics records. The 65-program input corpus includes 31 pixel programs.
Offline wave32/wave64 DXIL validation is separate from hardware execution.
There is no wave64 hardware result and no matching Xbox/PS5 reference capture.
Visual parity and unavailable PS5 pipeline details remain **BLOCKED**.

Windows AMD and Linux/Proton soak coverage is still required before a stable
release. See external continuation evidence for exact remaining blockers.
