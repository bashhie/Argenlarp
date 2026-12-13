<p align="center"><img src="docs/argenlarp-logo.png" alt="ArgenLARP" width="260"></p>

# ArgenLARP V3 — 3.0.0-rc.1

ArgenLARP keeps its launcher and in-game F10 Graphics Center while updating the
derived runtime to official **VODKA v0.7.0**, commit
`ad61e45734ef790fe2de3f16e425eb566e48fc2d`. The runtime is built from a clean,
separate upstream checkout with a source-hashed ArgenLARP integration patch.

V3 adds gameplay-compatible compute pipeline preparation, bounded offline root
reuse and clear `✓ Visible` / `X Oculto` informational indicators. Install from
`INSTALL-V3.md`; use `V3_RELEASE_NOTES.md`, `V3_BUILD_VALIDATION.md` and
`V3_PIPELINE_REPORT.md` for current evidence. Historical documents below retain
the earlier implementation record. Gameplay performance and visual equivalence
remain explicitly unverified unless the V3 reports say otherwise.

```text
argenlarp-launcher.exe
└── runtime/argenlarp.exe
```

The supplied screenshot is identified as VODKA v0.7.0 on AMD. Its exact AMD
GPU, driver and rendering settings are not known. The screenshot's 1968×1104
render size scales to 2560×1440 output; it is not native 1440p. No sustained
60-FPS result or NVIDIA performance gain is claimed. See
`AMD_NVIDIA_PERFORMANCE_INVESTIGATION.md` and `AMD_NVIDIA_BENCHMARK_COMPARISON.md`.

VODKA Radeon support is experimental and not certified by ArgenLARP gameplay
testing. The primary available NVIDIA target is RTX 5060 Ti 8 GB. No game files,
saves or caches are distributed. Keep GPL and upstream notices with the product.

## Build and verify

See `BUILD_FROM_SOURCE.md` and `BUILD_VALIDATION.md` for the current pinned
source, toolchain, both integration patches, build/test commands and gates.
The full `VODKA-CHANGELOG.md` snapshot and the Whiskey source analysis explain
the upstream work and deferred NVIDIA port candidates.

## Status

The VODKA 0.7 baseline and renderer candidate compile in Release. All 108 Whiskey
HLSL sources passed DXC compilation/validation; four changed shader interfaces
remain quarantined. Agility serialization passed with the original flags.
The complete feature dispositions are in `WHISKEY_IMPLEMENTATION_MATRIX.md`;
exact runtime edits remain a separate hashed patch. Gameplay, controlled native
FPS, image equivalence and sustained memory acceptance are still required.
This is an engineering candidate, not a stable release.

The functional continuation repairs startup resolution ordering, restores the
original native F9 Runtime Monitor, adds an actual monitor-mode selector with
presentation acknowledgement, and wires F10 VSync/tearing to host presentation.
See `RESOLUTION_FIX.md`, `F9_FUNCTIONALITY.md`, `F10_GRAPHICS_CENTER.md` and
`DLSS_INTEGRATION.md`. Initialization, successful upscaler evaluation and verified
gameplay are separate states; supported controls do not imply a measured FPS win.
