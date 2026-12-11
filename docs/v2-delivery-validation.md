# ArgenLARP V2 delivery validation — 2026-12-11

> Historical ArgenLARP `larp.exe` delivery. These results and archives do not
> validate the VODKA-native architecture. See
> [current VODKA-native validation](../argenlarp-integration/VALIDATION.md).

Release: **2.0.0-rc.1**, Windows x64. This report supersedes historical test
counts for the delivery continuation. Archive inspection results and final ZIP
SHA-256 values are recorded outside the archives in
`independent-archive-validation.json` and `ARGENLARP-SHA256SUMS.txt`, avoiding
circular archive checksums. Keep the two archives and their reports together.

## Source and preservation

The product repository root was independently resolved with Git. Active branch:
`feat/argenlarp-vodka-product-integration-20261210`; HEAD:
`73bf4ab2060b9b1b0f05a7a65ff1d315be9ab6a0`. Origin:
`https://github.com/bashhie/Argenlarp.git`. The working tree is dirty: HEAD alone
does not identify the delivered source. `SOURCE-MANIFEST.json` hashes every
payload file and records a source snapshot digest; release metadata repeats that
digest. `BUILD-PROVENANCE.json` binds release commands and executable hashes to
the checked source input inventory. No public release, push or publication occurred.

Checkpoint branch `checkpoint/argenlarp-v2-delivery-20261211-093326`, binary
diffs, Git state and 770 starting files (100,929,473 bytes) were preserved outside
the repository. Original binaries, prior outputs, caches, saves and settings
remain available. There are two nested Git roots: the product and the clean
`upstream/vodka` reference; no submodules or stashes were present. Other Git
worktrees were inventoried without pruning stale records.

VODKA provenance: **TESTED**. Official origin
`https://github.com/skuza-oss/vodka.git`, exact tag `v0.5.4`, clean checkout at
`901ec6ca149c3440dbd732abfc98f64d00438ffe`, no submodules. The source ZIP retains
the separately attributed GPL reference snapshot without its Git directory.
ArgenLARP's native runtime, launcher, filenames and `LARP_*` contracts remain
authoritative.

The prior packaging traceback was recovered. It failed opening
`launcher/src-tauri/target/release/argenlarp-launcher.exe` with `FileNotFoundError`.
The retained previous output directory was empty. The corrected release process
requires successful completed builds, exact executable hashes, architecture and
unchanged source inputs before packaging; packaging is never concurrent with a build.

## Builds and privacy

Both release commands completed with exit **0**:

- Runtime: `cargo build --release --locked -p larp --features deferred-lists,xess`.
- Launcher: `pnpm --dir launcher desktop:build`, including production frontend,
  Tauri release executable, NSIS and the existing source stamp script.

Both executables are PE AMD64 (`0x8664`), nonempty and unsigned. The runtime
reports `larp 2.0.0-rc.1` (exit 0); it has no Windows version resource. Launcher
FileVersion/ProductVersion both report `2.0.0-rc.1`. Runtime release retains the
repository's optimized profile with line-table debug information; PDBs are not
distributed. Personal compiler paths are remapped and the embedded CodeView PDB
reference is relative. Native AWS-LC uses clang-cl macro/file path mapping.
`docs/building.md` records the exact environment recipe. Every member of the
final archives must pass the independent private-path scan.

The marker-based guard against writing game-derived files into any source tree
remains enforced, with a regression test, without compiling an absolute builder
workspace path into the product.

## Tests rerun in this continuation

| Area | Result | Exit |
| --- | --- | --- |
| Complete Rust workspace, deferred-lists/xess | TESTED: 84 CLI, 564 GPU, 359 HLE, 37 core; other workspace suites also pass | 0 |
| Ignored workspace tests | 68 ignored; no hardware coverage inferred from them | 0 |
| Native launcher | TESTED: 71 passed after timeout, lifetime, adapter-order and shutdown-exit regressions | 0 |
| Frontend | TESTED: 14 passed, 0 failed | 0 |
| TypeScript | TESTED | 0 |
| Production frontend | TESTED; verified build-output hashes reused | 0 |
| Frontend lint and formatting | TESTED | 0 |
| Agility-backed native root-signature test | TESTED in isolated child, SM 6.6 and debug layer | 0 |
| Shader guards | TESTED: all 65,536 empty-object values and boundary/barrier checks | 0 |
| Packaging/build-barrier/path regressions | TESTED: 5 tests | 0 |

These are new executions, not copied historical counts. Historical native
launcher counts of 64/67 and older GPU/HLE counts remain in earlier engineering
reports as historical evidence only.

`cargo fmt --all --check` exits **1** solely for `crates/larp-gpu/src/resource.rs`,
`resource/reset_tests.rs` and `slfg.rs`. Their bytes match the starting checkpoint;
the inherited formatting differences were not rewritten. Rust files changed by
this continuation were formatted individually. Existing dead-code and benign
MSVC linker-output warnings remain.

## Operational evidence and limits

Runtime `--version`/`--help` exit **0**. Invalid CLI option/console selections exit
**2** with actionable Clap diagnostics. Actual launcher WebView2 IPC exercises
missing runtime, invalid PE, invalid profile/data paths, missing Agility,
unsupported startup selection, real runtime configuration/exit/relaunch,
malformed-title rejection without false readiness, controlled adapter failure,
nonzero exit, duplicate launch prevention, the actual 180-second startup deadline,
graceful cancellation and stop-and-close ownership beyond six seconds. Controlled
fixture signals establish protocol/lifetime behavior only.

Real current runtime/launcher startup was exercised against the local supported
game. Original game files were read; saves/settings used a separate byte copy,
and the 135,568-file, 7,422,780,065-byte cache was independently copied without
hardlinks/junctions. The original data/cache were not reset or used for writes.
Observed protocol records include INITIALIZATION_STARTED, CONFIGURATION_LOADED,
PROFILE_RESOLVED, ADAPTER_INITIALIZED, ENGINE_INITIALIZED, GAME_INITIALIZED,
RUNTIME_INITIALIZED and SHUTDOWN_COMPLETED. A rendered screen capture shows the
performance overlay and pipeline-loading progress. A second capture shows the
F10 graphics menu. The first F10 input attempt was refused because Windows focus
was not secured; the next attempt opened the menu. Closing and all controls are
not established by that capture.

**BLOCKED: normal shutdown and gameplay certification.** The first real run
completed save/suspend callbacks and returned through runner cleanup, then
reported title breakpoints and exited **0x80000003** (signed -2147483645). A
shutdown-completed stage is therefore not proof of normal process exit. The
launcher was corrected to retain and report a nonzero game exit even after Stop;
it must never label that case as a successful stopped operation. A late adapter
signal during native setup is now accepted before engine hooks finish.

No gameplay scene was reached in the first observation: compilation was still
active. F10 is **TESTED** for automated lifecycle and visually observed opening;
it is not **VERIFIED IN GAME** for complete controls/persistence. Mouse paired-axis
concurrency and stale-latch clearing are **TESTED** in the HLE suite; the real
direct-camera hook was logged as installed, while gameplay camera responsiveness
is unverified. There is no first-frame protocol separate from presentation setup;
screen captures provide the independent rendering observation.

Scheduler: **TESTED** synthetically for RAM caps and physical/commit pressure
hysteresis. The real 32-GB host reports 31 GiB, 16 logical processors and exactly
8 compile workers/8 while held. Smaller/larger-memory boundaries and query
failure behavior pass existing tests. Sustained memory-pressure stability and
other hardware/AMD wave64 are not certified. Existing Windows per-adapter,
driver and PIX blob scoping tests pass; no blob key was weakened.

## Package contents, licensing and verification contract

`ARGENLARP-SOURCE.zip` contains Rust/runtime/launcher/frontend sources, tests,
manifests, lockfiles, build scripts, font/logo build inputs, documentation,
licenses and the separate VODKA source snapshot. `SOURCE-MANIFEST.json` covers
the generated upstream provenance note as well as copied inputs. Build outputs,
Git repositories, node_modules, personal data and caches are excluded.

`ARGENLARP-RELEASE.zip` places `argenlarp-launcher.exe` at its package root and
`larp.exe` under `bin/`, with compiled replacement shaders, controls template,
hash-pinned Agility/SDL3/FSR components, configuration example, documentation and
release/build provenance. Microsoft Agility's distribution list explicitly names
D3D12Core.dll; its license and code license accompany it. SDL3 redistribution
retains zlib notice; FidelityFX retains AMD's binary redistribution notice.
GPL, VODKA, D3D12MA, NIS, Archivo OFL and Rust/frontend dependency notices are
included. Missing crate notices were recovered from their recorded upstream
revisions; MPL source availability is identified. No game data is distributed.

Visual C++ x64 and WebView2 are required system prerequisites obtained from
Microsoft. DLSS, Streamline and XeSS remain optional publisher components obtained
separately. They are not included based on arbitrary DLL discovery.

`tools/verify-release.py` independently reopens both final ZIPs, inventories every
central-directory entry, rejects duplicate/absolute/traversal/invalid Windows
paths, reads every member and checks CRC, verifies exact manifest coverage/hashes,
extracts to separate new folders with spaces, and rehashes every extracted file.
It checks PE architecture/imports, required notices/dependency hashes, source
Cargo metadata and harmless extracted-runtime commands. The adjacent JSON reports
record actual completion; only successful inspection permits archive status
**TESTED**. Archive hashes are computed after final archive mutation.
