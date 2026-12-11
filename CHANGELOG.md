# Changelog

## 2.0.0-rc.1 — ArgenLARP V2 release candidate

### Rendering

- Guard packed decal object identifiers before unsigned subtraction. Preserve
  neighboring view-vector derivatives and all group barriers.
- Handle finite signed HDR color and negative luminance in NIS sharpening.
- Reset temporal context histories on presentation-size/minimize/restore events.
- Blue water trails and square shadows remain subject to scene verification.

### GPU memory and synchronization

- Keep page-rounded CPU mirror refreshes outside GPU-owned buffers.
- Preserve integrated placed-heap range indexing, placement reservations,
  fence-ordered upload reuse and pressure-sensitive idle-resource reclamation.
- Preserve bounded FG input ownership; native presentation survives saturation.

### CPU performance

- Consolidate bounded snapshot/deferred worker queues, shared shader metadata,
  reusable mip scratch, deque submission drains and threshold-indexed fence events.
- Synthetic parallel lookup/free-range/FIFO benchmarks improve; single-thread
  lookup and simple PSO scheduling have measured overhead. No game FPS gain claimed.

### Pipeline and shader caching

- Retain existing cache directories and adapter/driver/PIX scoping.
- Keep internal GPU library version stable across product versioning so compatible
  translated shaders remain reusable. Changed replacement shaders get distinct PSOs.
- Preserve integrated shared translation cells, pipeline retry and bounded blob writer.

### Frame generation and upscaling

- Retain existing DLSS, FSR, Streamline and experimental XeSS SR paths.
- Keep native and displayed frame rates distinct; generation is provider-dependent.
- XeSS FG is not implemented. No supported provider is inferred from a menu alone.

### Launcher

- Consolidate the advanced launcher, PC Setup, profiles, verified runtime downloads,
  configuration recovery, storage diagnostics and finite/reduced-motion behavior.
- Add explicit immediate/default and deferred/experimental recording selection.
- Match executable and launcher product versions at 2.0.0-rc.1.
- Classify invalid executables and unsupported startup options before launch;
  report stalled startup after 180 seconds while retaining child ownership.
- Keep the launcher open until a requested graceful runtime shutdown completes.
- Preserve nonzero game shutdown exits as failures, including after Stop, and
  accept adapter initialization during native runtime setup.

### Telemetry

- Create missing parent directories for new CSV output paths while rejecting
  paths inside a source tree and refusing to overwrite existing reports.
- Record native title FPS separately from provider-multiplier estimates for
  generated/displayed FPS, with bounded native-frame interval mean/tail metrics.
- Leave CPU/GPU frame-time fields empty when the active path has no measurements.

### Save management

- Add native ZIP import/export with schema, TitleId, file sizes and SHA-256 manifest.
- Preview conflicts before confirmation; stage/verify, retain original saves and
  journal recoverable directory swaps. Refuse unsafe/encrypted/unbounded archives.
- Share save ownership across runtime/launcher processes; block recovery-pending Play.
- Legacy ZIPs without a supported manifest are preview-only.

### Reliability and fixes

- Route fallback/title window close through the same save/suspend path.
- Stop replacement HWND creation during shutdown and return through runner cleanup.
- Remove the launcher’s automatic force-kill deadline for game shutdown.
- Stop message pumping on GetMessage errors as well as WM_QUIT.
- Remap build-machine source/debug paths in portable executables; retain source
  marker checks without embedding the builder's absolute workspace path.

### Delivery

- Require successful completed builds and matching source/artifact hashes before
  producing the two delivery archives. Preserve previous outputs.
- Include required redistributable, allocator and dependency notices; cover the
  complete source payload, including generated upstream provenance, in its manifest.
- Independently verify paths, CRC, manifest hashes, clean extraction and PE imports
  with `tools/verify-release.py`. See the delivery validation report for actual runs.

### Known limitations

- This candidate is not a stable V2 certification. See [validation](docs/v2-validation.md).
- Current real-runtime smoke reached presentation/F10 opening during compilation,
  but shutdown then exited 0x80000003 after save callbacks. Normal gameplay/shutdown
  remain uncertified; see [delivery validation](docs/v2-delivery-validation.md).
- Water reflections, square shadows, repeated rendered restores, full F10 controls, deferred
  gameplay, long-session pressure and end-to-end CPU/GPU performance need direct
  validation. AMD/wave64 and a second PC are unavailable.
