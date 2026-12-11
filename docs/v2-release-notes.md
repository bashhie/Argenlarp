# ArgenLARP V2 — 2.0.0-rc.1 (Windows x64)

ArgenLARP is a Windows compatibility layer based on LarpCity/VIctory. It translates
the supported console title’s system and graphics calls to host Windows and
Direct3D 12. You provide your own game files. This package is a **release
candidate**; it does not certify that the reported water trails or square shadows
are fixed in every supported configuration.

## Included changes

- **Rendering:** guard zero packed object IDs in the decal classification/resolve
  shaders before index subtraction; preserve quad derivatives. Make concurrent
  shared shadow-wave flags atomic. Handle signed HDR/negative luminance in the NIS
  sharpener and reset temporal histories across presentation discontinuities.
- **Memory/lifetimes:** prevent page/window mirror refreshes from reading stale
  CPU allocations inside GPU-owned buffers. Preserve placed-heap allocation,
  pending-budget reservations, fence-ordered upload reuse and bounded FG input copies.
- **CPU/GPU execution:** consolidate the existing bounded recording/PSO workers,
  shader metadata sharing, reusable mip preparation, indexed fences and compatible
  copy-barrier batches. Immediate recording remains the default; deferred recording
  is explicitly experimental.
- **Cache continuity:** keep compatible translated shaders and adapter/driver/PIX
  scoped PSO blobs. Product versioning does not bump the GPU library’s existing
  translation identity. Changed shader replacements require their own new PSOs.
- **Launcher:** advanced desktop launcher, PC Setup, profiles, validated settings,
  configuration backups, launch history, dependency manager and on-demand storage
  diagnostics. Reduced/off motion and hidden-page behavior are retained.
- **Saves:** native ZIP export/import with versioned manifest, TitleId, sizes and
  SHA-256, full conflict preview, explicit confirmation, staging, retained original
  backup and recoverable journal. The runtime/launcher share an OS save lock.
- **Reliability:** WM_CLOSE and SC_CLOSE share save/suspend handling for title and
  fallback windows. Shutdown blocks replacement-window creation and returns through
  the runner after callbacks. Game shutdown is not force-killed by a launcher timer.
- **F10:** existing runtime-bound settings and input lifecycle remain integrated.
  Visual verification of every control is still a separate gate.
- **Telemetry:** optional CSV reports native title FPS separately from
  multiplier-based generated/displayed estimates and records bounded-histogram
  native-frame interval statistics. CPU/GPU frame-time columns stay empty when
  no per-frame timing source is available.

## Validation and performance

Release-profile core and launcher builds completed successfully. This delivery
continuation reran 564 GPU, 359 HLE, 84 CLI, 71 native launcher and 14 frontend
tests, TypeScript/build/lint, shader guards and an explicit native Agility
root-signature test, all with exit zero. The workspace retains 68 ignored tests.
See `v2-delivery-validation.md` for new process-level and archive checks;
`v2-validation.md` retains earlier engineering/HDR/Save Games evidence.

The actual current runtime reached device/presentation setup and rendered an
overlay; F10 opening was observed during pipeline compilation. Gameplay was not
reached in that observation. A requested exit completed save callbacks but then
terminated with **0x80000003**. Normal game shutdown is **BLOCKED**; the launcher
now reports nonzero game exits even after a stop request. This candidate is
delivered for diagnosis and evaluation with that limitation documented.

Synthetic CPU A/B on Ryzen 7 5700G / 32 GiB showed 8-thread shader metadata lookup
64.557 → 5.352 ms for 320,000 identical requests, and single-hole allocate/return
4.826 → 0.556 ms for 100,000 cycles. Single-thread lookup regressed
1.396 → 2.687 ms. These are metadata workloads, not game frame-time/FPS gains.

A native D3D12 timestamp A/B copied the same 160 MiB workload per sample on
RTX 5060 Ti 8 GiB / driver 621.47. Previous/batched samples were
1.0584/0.9198 ms and 0.9214/0.7806 ms. All six texture slices matched after
readback. This small synthetic copy test does not establish whole-game GPU gains;
CPU recording samples varied and do not support a universal CPU claim.

Native game FPS and displayed FPS with generated frames are separate quantities.
The earlier reported 23–31 native / approximately 45–57 displayed FPS is a baseline
observation, not an improvement demonstrated by these changes.

## Installation

1. Extract the complete Windows x64 ZIP into a **new** folder outside your game.
2. Install Microsoft Visual C++ 2015–2022 x64 Redistributable and WebView2 if absent.
3. Start `argenlarp-launcher.exe`. Select your own supported game executable and
   existing runtime data/cache directories. The current product core is
   `runtime/argenlarp.exe`, built from VODKA v0.5.4 plus ArgenLARP F10; historical
   results in this report do not validate that build.
4. Use **Runtimes** to install optional vendor libraries, or select existing ones.
   Provider presence is not proof of active dispatch. DLSS requires compatible RTX
   hardware; FSR and FG depend on their runtime and capabilities.
5. Start with Series S and immediate recording on an 8 GiB card. Wait for pipeline
   preparation. Use F10 for supported runtime settings.

## Updating and data preservation

Keep the previous installation. Extract this candidate separately, then reuse your
existing **data** and **cache** paths. Neither extraction nor startup deletes saves,
settings or caches. Export saves first for a portable backup. Save imports replace
the selected title’s complete save tree only after preview/confirmation and retain
the previous tree. Persistent `storage` is separate from XGameSave and is not part
of the ZIP save format. Never distribute your personal caches or saves.

## Supported scope and limitations

- Windows x64, D3D12; current physical testing is RTX 5060 Ti 8 GiB, Ryzen 7 5700G,
  32 GiB RAM, Windows 10 19045, driver 621.47. No second PC/AMD wave64 validation.
- Deferred recording and XeSS SR remain experimental. XeSS FG is not implemented.
- The supplied dock screenshot's fragmented blue water reflections remain
  unresolved: no water shader/intermediate capture identifies their source.
  Square shadows still require visual comparison in the original scene. Repeated
  rendered restoration, complete F10 control coverage, long-session VRAM pressure
  and same-scene immediate/deferred comparison are not certified here.
- Configuration options without a confirmed runtime consumer remain blocked.
- ZIP schema 1 supports committed `xgamesave-v1` containers. Legacy/no-manifest ZIPs
  are preview-only; encrypted/unsafe/oversized archives are refused.
- This unsigned candidate is not an official LarpCity stable release.

## Build and integrity

Core: `cargo build --release --locked -p larp --features deferred-lists,xess`.
Launcher: `pnpm --dir launcher desktop:build`, pinned Rust 1.98.1 / Windows MSVC,
`x86_64-pc-windows-msvc`; native TLS uses clang-cl file/macro path mapping.
See `building.md` for the portable build environment. The files are
`ARGENLARP-SOURCE.zip` and `ARGENLARP-RELEASE.zip`. Source/build inventory and
hashes are in `SOURCE-MANIFEST.json`, `release-metadata.json`,
`BUILD-PROVENANCE.json` and the release payload's `SHA256SUMS.txt`.
`ARGENLARP-SHA256SUMS.txt` and individual `.zip.sha256` sidecars identify the
archives themselves. Corresponding source accompanies the local delivery.

## License and attribution

Compatibility-layer and launcher source: GPL-3.0-or-later. Preserve LarpCity, CNF,
VIctory, VODKA and community provenance. Selected fixes reference the existing
ZerefDragnee1l branches; the integrated BCPack work retains DropItLikeItsHot
attribution. NIS is NVIDIA MIT-licensed source; Archivo is SIL OFL. Optional
runtime DLLs retain their own licenses. No game files, game saves, personal logs,
driver cache, proprietary developer tools or unvalidated portable cache seed is
included. See `LICENSE`, `THIRD-PARTY.md`, and the packaged notices.
