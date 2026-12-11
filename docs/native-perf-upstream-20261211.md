# Native frame program: upstream investigation, 2026-12-11

Status: TESTED for source comparison; gameplay performance remains BLOCKED pending a baseline.

The shipped runtime is VODKA v0.5.4, `901ec6ca149c3440dbd732abfc98f64d00438ffe`,
plus integration patch SHA-256
`181ada1b6893b5457e3820b719612a6767b2fd78470e5437c73d964ccc5160f6`.
The retained `argenlarp-visible-20261211` worktree matches every integration
source hash. The older `vodka-f10-901ec6ca-worktree` does not: its overlay inputs
and build record belong to an earlier integration. Neither worktree was edited.

## VODKA update check

GitHub and `git.gtahub.st/skuza/vodka` independently advertise HEAD
`8c65543e1b02bdb7c3c84e28a6f285f5685c7121`. Annotated tag `v0.5.5`, tag object
`c745ad43fe04955bda06e6125869c5193999fa0c`, peels to that commit. There is
exactly one commit after the product pin, touching 39 files (+3995/-220 lines),
and no commit after v0.5.5 at the time of checking. The commit is dated
2026-12-11 05:02:07 UTC. Source was inspected in a separate clone; the pristine
product reference remains detached at v0.5.4 and clean.

Source: https://github.com/skuza-oss/vodka/commit/8c65543e1b02bdb7c3c84e28a6f285f5685c7121

| Change | Implementation inspected | Disposition |
| --- | --- | --- |
| Warm pipeline manifest | `pipeline/manifest.rs`, `make.rs`, `blobs.rs`, `samplers.rs`, `shader_replace.rs` | Candidate for a separate cache patch, after native Windows scoping is secured. Startup improvement only. |
| Dead select corrupts a live operand | `larp-shader/src/emit/bitcode/opt.rs`, upstream regression | Relevant correctness backport; reproduce the failure, preserve the cache's source identity, and compare generated code. No sustained-FPS claim. |
| Ray Reconstruction back-facing normals | `rr/convert.rs` | Small independent visual fix; signed dot retained and absolute value saturated in BRDF. Needs RR scene comparison. |
| XeSS setting and DLSS-G rearm | `dlssfg.rs`, `xefg.rs`, `streamline.rs` | Product compatibility candidates; no contribution to the FG-disabled performance target. |
| 16:10, language and input changes | hooks, settings, ultrawide, controls, launcher | Keep separate from this 1080p performance experiment; preserve ArgenLARP's F10 owner. |
| Retired replacement packaging | release script | Runtime already rejects these retired shaders. Do not delete user assets or caches. |

No new VODKA changes affect `draw.rs`, `list.rs`, `host.rs`, `queue.rs`,
`queues.rs`, `rt.rs`, the heap allocator, release Cargo profile, or dependency
versions. The submission/AVX2/GIMZZY features described in older VODKA releases
are already in v0.5.4 and cannot be counted as new work.

The manifest hashes executable bytes, translation settings, replacements,
sampler identity, D3D12 module bytes, environment inputs and the blob directory.
It ignores incomplete trailing records and writes through a temporary file.
However, v0.5.5's `blobs::entries()` still selects plain `blobs` on native Windows,
without per-adapter/per-driver directory scoping. The manifest's comment assumes
that directory provides such identity. A driver upgrade could therefore reuse
a warm entry and bypass description despite a driver-incompatible blob. The
driver still checks a blob when it is actually loaded, but this is insufficient
for ArgenLARP's protected isolation invariant. Do not port this path wholesale.
The historical parent tree has the stronger scoping and its named regression;
a passing parent test does not certify the derived V2 runtime.

Upstream warm-start times and cache-preservation percentages are upstream
observations, not measurements of this computer.

## Other research

DILIH source checked at `2409bb1a235f0c61b5494c08a32bba0695d637e0`
(1.3.2). Its `submitahead.rs` detaches command-list host state on the game
thread, then prepares submissions and ordered queue signals/waits on one bounded
worker. Present, blocking fences, suspend and queue release drain previous calls.
Its optional merge requires consecutive calls on the same queue with no waits or
signals between them. The changed time at which title memory is read is an
explicit assumption, requiring validation against this runtime's flights and
SENDPREP. This is a hypothesis until this computer shows submission-bound frames.

DILIH's December 9 benchmark used an RTX 5080, 1440p DLSS Quality, no RR/FG,
60 FPS cap, one five-minute camera-pan run per change. Its own reported noise is
about +/-2 FPS. Combined average was 38.7 -> 38.9, 1% low 24.3 -> 33.3; those
single-run results do not establish a gain on the 5060 Ti or satisfy this
program's repeated A/B requirement. GPU_UPLOAD writes have a capability-gated
copy fallback. Windows 10 support must be checked on the actual device.

Source: https://github.com/RicerBoy/DropItLikeItsHot/tree/2409bb1a235f0c61b5494c08a32bba0695d637e0

GIMZZY v3 attribution and ports of SENDPREP, PLACELINE, CULLFIRST, exact mesh
counts, high-half interpolation and native f16 are visible in pinned VODKA.
The original `GimzzyLarpSrcV3.0.0` archive and its exact hash/license have not
been independently recovered; the original archive's provenance is BLOCKED.
VODKA's GPL-3.0-or-later attribution alone is not independent archive verification.

A subsequent direct check finds GIMZZY's public V4.7 tag at
`159e75fc49862c3e488ef69a7375acc24438cf82` on `git.gtahub.st/gimzzy/GimzzyLarp`.
Its `docs/COPYRIGHT-GIMZZY.txt` states GPL-3.0-or-later and retains upstream/Darner
attribution. The currently listed public tags are V4.7, v4.5.2 and v4.5.1. This
verifies the later source's existence and notice, not the original V3 archive.
XSEmu's historical PR 694 records that its V3 binary package had no source
entry; that secondary record does not supply the missing source archive.

LarpCity's current main was checked at
`6c5788a79aa0fedc66a32874d0248e0f55edca60`. Its current
`crates/larp-gpu/src/pipeline/blobs.rs` retains `WindowsIdentity`, native scoped
folders and memory-only fallback for missing identity. Recent main also contains
`3bd694ac6c02faa6c41365a827ec89f997c7b80a` (terminal texture barrier scopes),
which is a correctness candidate requiring dependency review, not a measured
FPS optimization for the VODKA pin. No LarpCity runtime code was imported.

ProjectGTAC currently exposes only `README.md` in its public tree. LLVM, oneTBB,
DXR, persistent uploads and profiling descriptions supply research directions;
there is no public implementation or reproducible performance evidence to port.

Source: https://github.com/SIRMaxis/ProjectGTAC

Microsoft references inspected: [resource barriers](https://learn.microsoft.com/en-us/windows/win32/direct3d12/using-resource-barriers-to-synchronize-resource-states-in-direct3d-12)
and [residency](https://learn.microsoft.com/en-us/windows/win32/direct3d12/residency).
In particular, decay occurs at completed ExecuteCommandLists boundaries, not
between lists in a single call; promotion is resource/state dependent. Copy and
graphics ownership cannot be changed solely to reduce barrier counts.

## Measured environment and baseline status

Ryzen 7 5700G: 8 cores/16 threads. Windows 10 Pro 19045, approximately 32 GiB RAM.
RTX 5060 Ti: 8151 MiB dedicated memory, driver 621.47. Output: 1920x1080,
reported refresh 74 Hz. Idle PCIe generation is not the active-load link speed.
No relevant game/build process was active when the initial snapshot was taken.
PresentMon 2.6.1 was fetched from its official release and its published SHA-256
verified. WPR and WPA are installed; PIX/Nsight executables were not found in
the initial tool/path inventory.

The installed launcher selects historical `larp.exe`, not the V2 product.
Its settings request DLSS Balanced, 1080p, 60 FPS cap and textures one level down.
All are preserved in a separate byte-copy of data; only `frame_generation = 2x`
becomes `off` in the experiment, as explicitly requested. Original settings,
launcher preferences and integration patch hashes are recorded externally.

The exact delivered V2 pair was copied to a fresh baseline installation:
runtime SHA-256 `73a2f2721af8b463f776ff16c6d0458cdc016d1b6f52a4629dc5b0fa5d6c03b7`,
launcher SHA-256 `0ef1c33d36118a0c3d0b879066179d95f2b3ec926556fd825d953321dcb243c8`.
Read-only NVAPI inspection confirmed its existing shader-heap setting is
`0x40000000`, so device initialization does not need a driver-profile change.

Actual production launcher execution rejects preserved `language = es` as an
unsupported VODKA setting. This is a recorded launcher blocker. A fallback
replays its exact preview command/environment against the verified V2 binary,
using copied saves and a complete copy of the existing cache. This fallback
does not certify the launcher path. The first observed frame is the title's
profile-selection screen held for pipeline compilation, not gameplay.

No valid gameplay baseline, bottleneck classification, A/B improvement or native
60 FPS acceptance is claimed yet. A settings cap is never silently overridden.
