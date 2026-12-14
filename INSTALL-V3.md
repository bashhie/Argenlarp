# Install ArgenLARP V3 (3.0.0-rc.1)

Extract the complete `ArgenLARP-V3-Release.zip` into a new folder on C: or D:. Keep its
`runtime` directory beside `argenlarp-launcher.exe`. Start the launcher, select
your own supported game installation and choose a separate data/cache location
for candidate testing. Never extract over a running installation. Existing
caches can be selected for normal use; do not clear them for this update.

Windows x64, AVX2, a supported Direct3D 12 GPU, Microsoft Visual C++ x64 runtime
and Microsoft Edge WebView2 are required. The validation host is Windows 10
22H2, Ryzen 7 5700G and RTX 5060 Ti 8 GB, NVIDIA 621.47. A driver update changes
PSO compatibility; preserve the old cache and allow new scoped entries.

Agility 1.620.2, SDL3 and FidelityFX redistributables and their notices are
included. Optional NVIDIA DLSS/Streamline and Intel XeSS components remain
publisher downloads under their own terms. To install the NVIDIA components
into this extracted runtime, use PowerShell from the package directory:

```powershell
& .\runtime\scripts\get-runtimes.ps1 -Destination .\runtime -Components DLSS,DLSSRR,Streamline
```

This explicit command downloads only the listed components, checks publisher
hashes/signatures and installs them into the candidate runtime. It does not
install an unlocker. Required DLSS or FG components are **not bundled**; those
features require this step or compatible publisher components selected in the
launcher. The launcher reports missing dependencies. Native and FidelityFX
operation use the bundled components. No game content is included.

F9 cycles Compact → Details → Hidden. F10 opens the Graphics Center. Valid edits
autosave. Informational pipeline and generated-frame controls display
`✓ Visible` or `X Oculto`, with `(heredado)` when the master determines the
state. Hiding information does not disable compilation or Frame Generation.
Output resolution changes require a restart; the launcher saves changes before
constructing the next process environment.

Shader preparation offers FAST (translation), BALANCED (compute plus uncovered
previously drawn graphics shaders) and FULL (all discovered shader checks).
Graphics checks use synthetic companion stages and are not a complete bake of
the title's graphics permutations. V3 compute checks use actual runtime pipeline
descriptions and publish compatible blobs. The pipeline report states measured
coverage and remaining limits.

Verify `SHA256SUMS.txt` and the file manifest before use. Keep
`ArgenLARP-V3-Developer.zip` with the distribution: it contains corresponding
sources, build scripts, diagnostics, public symbol inventories and validation reports. The
archives contain the same runtime/launcher pair. See `V3_KNOWN_LIMITATIONS.md`
for gameplay, image-quality and platform coverage. This is a review candidate;
stable cross-platform soak is outstanding.
