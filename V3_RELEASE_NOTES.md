# ArgenLARP V3 — 3.0.0-rc.1

ArgenLARP V3 continues the existing VODKA 0.7.0 integration at
`ad61e45734ef790fe2de3f16e425eb566e48fc2d`. It preserves the foundation patch,
reviewed Whiskey adaptations, recovered F9 painter, F10 autosave/pointer repair,
resolution save ordering, DLSS initialization and independent informational
visibility controls. Earlier evidence remains historical evidence.

IMPLEMENTED: F10 shows `✓ Visible` or uppercase `X Oculto` for pipeline and
generated-frame information. Inherited choices show their effective state.
Preference serialization and renderer-setting meanings are retained. Hiding the
compilation banner does not stop workers, progress accounting or cache writes;
hiding FG information does not change frame-generation scheduling.

IMPLEMENTED: offline graphics checks reuse identical root signatures in a
bounded per-worker cache. Compute preparation uses the gameplay pipeline
description and scoped blob store so subsequent gameplay can restore compatible
compute PSOs. Warm preparation checksum-validates existing scoped entries without
recreating disposable host PSOs; gameplay retains driver validation. Atomic publication, incomplete-identity memory-only fallback and
adapter/driver/PIX separation remain required.

Measurements and acceptance are in `V3_PIPELINE_REPORT.md` and
`PIPELINE_PRECOMPILATION_BEFORE_AFTER.csv`. No native FPS, 1% low, 0.1% low,
GPU execution, VRAM or image-quality improvement is advertised without a
controlled candidate gameplay comparison. The observed baseline used DLSS
Quality, FG off and 1920×1080 output; it is not a native-rendering benchmark.

Use `INSTALL-V3.md`. `ArgenLARP-V3-Release.zip` and
`ArgenLARP-V3-Developer.zip` contain the same validated runtime/launcher pair.
Archive verification and build identities are recorded separately from gameplay
acceptance. Optional NVIDIA components remain explicit publisher downloads.
See `V3_BUILD_VALIDATION.md` and `V3_KNOWN_LIMITATIONS.md` before deployment.
