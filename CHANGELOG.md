# 2.0.0-rc.2 functional continuation

- Fix launch edits being saved after child environment construction.
- Add supported-monitor output selection, explicit restart, actual Present
  acknowledgement and last-working startup rollback.
- Recover the original ArgenLARP F9 painter on the VODKA 0.7 sampler.
- Wire F10 VSync/tearing to host presentation; retain independent visibility.
- Validate sidecar values and report NGX initialization versus evaluation.
- Align F10 click and hover geometry with the active sidebar/card painter; share
  the client-to-reference transform and remove obsolete draft buttons.
- Preserve the pinned base, reviewed candidate work and existing user caches.
- See BUILD_VALIDATION.md for tested coverage; no FPS improvement is inferred.

# ArgenLARP changelog

## Unreleased â€” VODKA 0.7.0 integration candidate

- Pin the runtime source to official VODKA v0.7.0 (`ad61e45734ef790fe2de3f16e425eb566e48fc2d`) while retaining ArgenLARP's launcher and product identity.
- Extend the native F10 Graphics Center with engineering status, independent pipeline/FG notification visibility, output-mode discovery and restart-required handling, as recorded in the integration sources.
- Keep rendering/preparation work independent of status-overlay visibility; persist overlay preferences separately and atomically.
- Make the Windows cache scope use adapter-instance path, PCI identity, driver and PIX mode. If the adapter path or other identity fields are unavailable, do not use a shared disk scope. Existing caches are preserved.
- Fix first-person FOV preview cancellation when the ArgenLARP compositor owns menu input rather than the upstream native slider.
- Add source-frame recording only on explicit request. It does not claim GPU timestamps, end-to-end latency or generated/displayed frame totals.
- Investigate VODKA 0.7 and Whiskey source archives. No unmeasured shader, RT, descriptor ABI, ReBAR or queue-scheduling optimization is included.

### Validation status

Launcher frontend checks pass (16 tests, TypeScript, lint and Vite build). Native Rust launcher tests were still running at report time. VODKA-derived larp-gpu tests: 565 passed, 19 ignored, one system D3D12 serializer fixture filtered because the installed OS serializer rejects the mesh/shared root signature; Agility SDK validation has not yet run. The FOV regression passes in isolation after the cancellation fix. Gameplay, AMD validation, actual native FPS, image parity, full release build, cache rehash and release ZIP generation remain unverified/blocked. See `IMPLEMENTATION_EVIDENCE.md`.
