# ArgenLARP V3 — 3.0.0-rc.1

Current changes, measurements, package identity and limitations are in
`V3_RELEASE_NOTES.md`, `V3_PIPELINE_REPORT.md`, `V3_BUILD_VALIDATION.md` and
`V3_KNOWN_LIMITATIONS.md`. The continuation record below describes preserved
features; its earlier validation is historical.

Start `argenlarp-launcher.exe`. It verifies the exact source-bound
`runtime/argenlarp.exe` and dependencies before creating the child process.
Engine base: VODKA 0.7.0 `ad61e45734ef790fe2de3f16e425eb566e48fc2d`.
The final runtime/launcher hashes and source trees are in VERSION-MANIFEST.json.

IMPLEMENTED: launch-time resolution ordering repair; active-monitor resolution
selection; explicit restart and successful-present confirmation; startup rollback;
recovered native ArgenLARP F9 Runtime Monitor; native F10 autosave, host VSync/
tearing controls, independent informational visibility, capability-aware backend
selection and actual output/NGX-evaluation reporting. Existing named profiles,
cache data and launcher-first startup are preserved.

Prior reviewed Whiskey/Aexis adaptations remain separately hashed and attributed.
Incompatible static-binding/shader ABI changes remain deferred. No blanket fork
import, automatic texture reduction or unmeasured new threading policy is added.
NVIDIA DLSS/Streamline components install separately from their publisher under
their terms; missing DLLs are an availability failure, not an enabled DLSS mode.

See BUILD_VALIDATION.md for exact TESTED and VERIFIED IN GAME results.
Gameplay/performance acceptance remains BLOCKED until that record supplies
final-build evidence. There is no claimed native-FPS, 1%/0.1%-low, VRAM or visual
parity gain from a successful build. Frame Generation is measured separately.

Exclusive fullscreen, refresh/monitor switching and dynamic resolution remain
UNSUPPORTED. Experimental title fields require visual validation. Windows AMD
and Linux/Proton soak are outstanding; no stable tag is issued.

Requirements: Windows x64, x86-64-v3 CPU, supported D3D12 GPU/driver, Microsoft
VC++ x64 and Edge WebView2. Agility, matching shaders, SDL3 and FidelityFX have
their notices. No game files, saves, caches or user profile data are included.
The Release and Developer archives use the same Release executable pair;
SHA256SUMS.txt and per-file manifests verify extracted content.
