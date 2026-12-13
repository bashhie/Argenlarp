# V3 known limitations

PARTIALLY IMPLEMENTED: V3 is a release candidate for review. Automated build,
offline hardware checks and archive integrity do not certify gameplay. No
candidate gameplay was launched in this task. The user's initial game was
observed read-only; its final log records window closed and exit code 0. The
launcher, live binaries, settings and active caches were not replaced or stopped.

NOT VERIFIED: controlled native FPS, 1% and 0.1% lows, GPU timestamp execution,
CPU frame-preparation improvement, queue overlap, memory bandwidth, VRAM delta,
DLSS Quality/Balanced/Performance A/B, FG native/generated FPS separation,
sustained stability and matched SSIM/PSNR/temporal visual comparison.

PARTIALLY IMPLEMENTED: FULL checks all discovered translated shader stages;
BALANCED checks compute and uncovered previously drawn graphics shaders; FAST
translates only. Graphics checks use synthetic companion stages and do not
represent the title's complete graphics PSO permutations. Compute preparation
uses actual runtime pipeline identity. Full title discovery/startup time and
first-gameplay hitch reduction require a controlled session. Offline sample
results cannot be extrapolated to the observed 1,392.255-second startup wait.
The real 128-shader sample contains one translation unsupported by both builds;
all measurements retain it and report 127/128 successful translations. A warm
retained compute blob is checksum-validated preparation, not proof of a driver
load or an in-game hitch reduction. Driver compatibility is checked during
gameplay creation and failures retain the existing fresh-build fallback.

NOT IMPLEMENTED: usage-frequency-weighted pipeline manifest. Existing
`drawn-pipelines.txt` records actual use as a set and already influences
priority. Runtime duplicate pipeline/shader requests already share ownership;
no new frequency relevance or duplicate count is fabricated.

DEFERRED: speculative barriers, queue waits, shader-register rewrites and
descriptor ABI changes without a profiled critical path and visual validation.
No graphical setting is lowered by the new optimization. Windows AMD and
Linux/Proton hardware soak are NOT VERIFIED. No stable tag or merge is implied.

Optional DLSS, Streamline and XeSS components are not bundled. The pinned
publisher installer is included; `INSTALL-V3.md` gives an explicit component
selection and prerequisites. Visual C++ x64 and WebView2 are required system
prerequisites, available on the validation host. Optional FG is not enabled or
disabled by the informational toggle.

Historical recovery remains 330/343 and original runtime Git metadata remains
unresolved. Those are preserved historical limitations, not a substituted
identity for V3's reproducible VODKA pin and hash-bound candidate source.
