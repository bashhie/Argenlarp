# ArgenLARP — Native UI Redesign & Runtime Integration

ArgenLARP brings together an integrated runtime and launcher with a redesigned native interface.

Product version: **2.0.0-rc.1**. Runtime CLI: `argenlarp 0.5.4+argenlarp.f10`.
Runtime source: VODKA v0.5.4, commit
`901ec6ca149c3440dbd732abfc98f64d00438ffe`, with the ArgenLARP integration patch.

## Highlights

- Redesigned F9 diagnostics interface.
- Improved F10 settings interface.
- Modernized pipeline compilation status overlay.
- Native animation and transition improvements.
- Improved panel lifecycle and input-focus handling.
- Improved telemetry consistency and resource management.
- F10 capsule drawing now supports vertical bars.
- Regression coverage for long lists across five window sizes.
- Preserved existing settings behavior and Apply/Cancel semantics.

## Validation

Successful builds:

- The final launcher release build passed with the Cargo lockfile enforced.
  The retry fixes the PowerShell/pnpm argument forwarding error that caused
  Tauri to reject `--locked` before compilation.
- The existing successful integrated runtime release build was preserved and
  reused. Its executable hash, build record, source files, integration marker
  and dependency manifest were checked against the current integration patch.
  No runtime patch regeneration or runtime release rebuild was needed.

Automated checks passed on the delivered source:

- Launcher: **73 native tests**, **14 frontend tests**, TypeScript checking and lint.
- Integration/packaging: **13 Python tests**.
- Native UI: **16 tests**, covering F9 sampler lifecycle, F10 open/close,
  Apply/Cancel and failed-save transactions, input focus recovery, animation
  interruption, cached compositor behavior, resize, minimize/restore, shutdown
  and worker recreation. The five-size long-list regression passed at
  **640×360, 1264×681, 1920×1080, 2560×1080 and 1024×768**.
- Compilation telemetry: **3 tests**, including coherent concurrent producer
  updates and dynamic/unknown batch totals.
- Protected Windows PSO-scoping regression: **1 test** passed in the retained
  parent ArgenLARP source tree. That test is not present in pinned VODKA and
  does not certify equivalent scoping in the delivered runtime.
- The production launcher discovered its adjacent runtime, verified every
  manifest dependency, started the real `argenlarp.exe config` child, checked
  its Windows image path and parent PID, observed exit code zero, shut down
  and relaunched. Two launcher generations passed using isolated preferences
  and relocated folders containing spaces.

Native renderer inspection:

- The exact retained painter rendered 91-row fixtures at the start, middle
  and end of the list across all five sizes: **15 frames**. Inspection found
  no overlapping rows or drawing outside the panel. These are native renderer
  fixtures, not gameplay screenshots or a general proof for every setting.

## Remaining limitations

Gameplay validation: **BLOCKED**. This retry did not perform actual in-game
movement, camera, audio, F9/F10 interaction, settings persistence or normal
gameplay shutdown/relaunch on this executable pair. Native fixtures, config
subprocesses and successful builds do not establish gameplay correctness.

Only the listed test selections are reported as passing. The full workspace
suite was not rerun. Earlier full-suite evidence recorded a Windows system
root-signature serializer failure:
`Unsupported bit-flag set (root signature flags d1e).` That separate GPU test
remains unresolved by this retry; no test was disabled or suppressed.

No comparative performance measurements were made and no FPS, frame-time,
latency or memory performance improvement is claimed. Frame Generation should
remain disabled for this candidate. Windows AMD and Linux/Proton gameplay soak
testing remains outstanding; this package does not constitute a stable tag.

The portable package requires Windows x64, an x86-64-v3 CPU, Direct3D 12,
Microsoft Visual C++ x64 and Microsoft Edge WebView2 Runtime. Agility, SDL3,
FidelityFX and matching shader assets are included with their notices.
Optional DLSS/Streamline components are separate publisher downloads.

`SOURCE-MANIFEST.json` identifies the common source snapshot, product version,
runtime/launcher hashes and integration patch in both archives. Keep
`ArgenLARP-Source.zip` with `ArgenLARP-Release.zip` when redistributing.
