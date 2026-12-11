# Advanced ArgenLARP launcher delivery — 2026-12-10

This local development build continues the existing desktop launcher. This file
separates source implementation, compilation, native UI checks and runtime CLI
verification. No result below certifies gameplay.

| Deliverable | Status | Result |
| --- | --- | --- |
| New launcher features | IMPLEMENTED | Play hero/readiness, PC Setup, Profiles, Keybinds, Updates, configuration backup/restore, persistent launch history and a storage dashboard. |
| VODKA-inspired features | IMPLEMENTED | Actual Tauri sources at `9ce1d887eb00ee79cb7f100540f69634b7e74a04` inspected. Existing GPL launcher architecture extended for ArgenLARP paths/CLI/schema. |
| React Bits | PARTIALLY IMPLEMENTED | Independently written TypeScript/CSS behavior adaptations informed by AnimatedContent, FadeContent, GlareHover, GradientText and ShinyText at `c58b18c20c0ef0e22a22b01fec3ae2ff59f5d5e3`. No upstream component source/API is bundled. |
| Animation system | IMPLEMENTED | 120ms press feedback, 180ms dialogs, 220ms staggered content/navigation, 240ms hover glare/version sheen, finite 260ms launch illustration entrance, scan skeletons, preserved saved-setting feedback; reduced/off preferences and hidden-page suspension. |
| Launcher settings | IMPLEMENTED | Accent, system/reduced/off motion, ambient/grid/solid background, panel opacity, persistent shortcut editor, optional dependency paths and pipeline cache override. Existing dark/light themes, UI scaling and launch controls preserved. |
| Configuration | IMPLEMENTED | Serde migration defaults preserve old/unknown JSON. Graphics continue using manifest-scoped runtime INI with revision checks, atomic writes, comment/BOM preservation and supported-value validation. |
| Architecture | IMPLEMENTED | Persistent shell/sidebar/dialog; page-only rendering; existing focus-preserving native-select writes; separate workspace controller/views/motion/shortcuts; blocking workers; startup remains busy until validation settles; Diagnostics and PC Setup share effective library paths. |
| New package dependencies | VERIFIED | None. Existing windows crate gains Direct3D12, Registry and FileSystem feature bindings. No React, GSAP, Motion, WebGL renderer or new browser runtime. |
| Formatting/lint/unit tests | TESTED | Frontend formatting/lint/typecheck and all 14 TypeScript tests pass; all 51 Rust tests pass; Clippy passes with warnings denied. A benign MSVC linker stdout warning reports creation of import-library/object files. |
| Compilation | VERIFIED | Final Windows x64 release build and NSIS bundling succeeded with locked Cargo dependencies. PE product/file metadata reports ArgenLARP V1, version 1.0.0. |
| Native UI testing | TESTED | Native regression suite: 38 checks passed. Final ZIP-extracted release passes all 13 advanced checks, including ten routes, native Windows file selection, profile/backup tools, shortcut conflicts, PC Setup/storage overrides, verified GitHub download, persistence, reduced/off motion and three window sizes. No page exceptions; clean restart/shutdown. |
| Packaging | VERIFIED | Portable executable, NSIS installer, 84 corresponding source/build files, GPL/attribution, validation, manifest and checksums assembled in a ZIP. All 89 checksum entries, ZIP CRCs and archive paths verified. Final isolated installer lifecycle passes all five checks using exact production bytes. |
| Runtime integration | VERIFIED | Production launcher started the actual `larp 0.1.0` core's config command, which exited 0 with captured output, separate argv/environment and persistent history. Synthetic Play tests cover arguments, failure and stopping. No gameplay claim. |
| Automatic replacement updater | NOT IMPLEMENTED | Official release metadata, notes and SHA-256-verified staging are implemented. Upgrades are manual; downloaded files are never automatically executed or extracted over an installation. |
| Shared runtime theme / XeSS | NOT IMPLEMENTED | This runtime has no `LARP_OVERLAY_THEME` consumer or verified XeSS activation path. No fake switch or unsupported runtime variable was introduced. |
| Save migration | NOT IMPLEMENTED | Configuration backup/restore is supported; game-save discovery or migration was not assumed from VODKA's different save contract. |
| Direct React Bits source vendoring | BLOCKED | Current MIT + Commons Clause restrictions are not treated as GPL-compatible plain MIT. Source-informed independent behavior adaptations are used instead; exact references and licensing analysis are in ATTRIBUTION.md. |
| Gameplay validation | NOT IMPLEMENTED | This assignment's test results do not certify gameplay or the effects of every graphics setting on every GPU. |
| New commits | VERIFIED | No new commit, push, PR or release tag has been created. Source is local and uncommitted on `feat/argenlarp-advanced-launcher-20261210`, based on `681c8cd091cbffd179651903aac678005372bfb7`. |

## Source scope

Frontend changes: `launcher/src/{main,views,types,controls,palette,quick-settings,runtime-page,setting-feedback}.ts`;
new `motion.ts`, `shortcuts.ts`, `workspace-controller.ts`, `workspace-pages.ts`,
`workspace.css`. The existing desktop identity and logo remain intact.

Backend changes: `launcher/src-tauri/src/{main,config,compatibility,diagnostics,hardware,process,runtime_install,runtimes,settings,updater}.rs`;
new `pcsetup.rs`, `history.rs`, `toolkit.rs`. The existing runtime package catalog,
verification store and transaction/recovery mechanisms are retained.

Build/tests/docs: launcher Cargo/package/Tauri metadata, existing desktop and
installer tests, new `advanced.mjs`, `real-contract.mjs`, `workspace.test.ts`,
build stamp/source inventory/packaging scripts, attribution, README and
`docs/advanced-launcher.md`. Two missing V1 shared-schema helpers were recovered
in `crates/larp-game/src/settings.rs`; no renderer/shader/PSO-key change was made.
`git diff` includes recovered, previously uncommitted V1 launcher changes as well
as this continuation. Original runtime/F10 worktrees were not reset or cleaned.

## Known boundaries

Windows capability probes use the launcher's OS D3D12 runtime; the game may load
a newer Agility SDK or select another adapter. Shader Model/DXR results therefore
describe that probe. Registry HAGS state is not proof of current activation.
The storage view reports selected volumes and bounded cache samples; it does not
diagnose disk health or bus topology. Hardware-specific graphics behavior and
long-duration gameplay/memory soak testing remain outside the evidence here.

The launcher is unsigned and requires WebView2. Game files and the separately
compiled core runtime are not included in the launcher package. Selected runtime
library overrides remain distinct from the dependency manager's runtime-folder
copies, and the Runtimes page explains that precedence. Existing unsupported
inherited VODKA selections remain visible with blocking compatibility messages;
they are not silently activated.

The shader/pipeline dashboard reports separate bounded samples (4,096 entries /
200 ms each). Pipeline path precedence is launcher override, runtime INI, then
`<cache>/pipelines`; relative INI paths resolve against the runtime working
directory. Samples can overlap and are not summed. Library reports identify
selected overrides and file versions without loading those DLLs. Managed package
hash verification remains separate from presence/version detection.

Source fixes in this continuation include retaining the busy startup marker until
initial validation completes, using host-side waits for persisted child history in
native tests, suspending pseudo-element skeletons while hidden, keeping saved-state
bars out of the way of Play, and compact navigation in short windows. No original
game files, saves, or user caches were deleted or overwritten by these checks.

## Exact build commands

Run from the delivery worktree's `launcher` directory:

```powershell
$env:CARGO_TARGET_DIR = 'C:\Users\Nico\AppData\Local\Temp\opencode\argenlarp-advanced-cargo-target'
pnpm assets
pnpm format:check
pnpm lint
pnpm typecheck
pnpm test
pnpm build
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --locked --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --locked --manifest-path src-tauri/Cargo.toml
pnpm desktop:build
node scripts/package-launcher.mjs
```

For the extracted corresponding-source archive, which has no Git history, use
`pnpm assets` followed by `pnpm tauri build -- --locked` from its `source/launcher`
directory after `pnpm install --frozen-lockfile`. This builds the same application
and NSIS target without the optional Git provenance/packaging stamp scripts.

Native-test builds use the same source/cache with
`VITE_ARGENLARP_TEST_HOOKS=1` and
`node node_modules/@tauri-apps/cli/tauri.js build --debug --no-bundle --config tests/tauri.desktop.json -- --locked`.
Production builds omit this instrumentation. Each native suite uses a fresh
isolated `ARGENLARP_TEST_HOME`; normal user configuration and game content are
not used as test destinations.

Production suite evidence: `launcher/test-results/final-production-r9/results.json`
(13 checks on the final application source, including clean shutdown). The initial
native-picker automation failed because accessibility traversal entered WebView;
the owned-dialog Win32 test helper fixed this and real file selection passed.
Concurrent native suites produced cleanup/timeout failures; the production UI
suite passed when run sequentially. No remaining owned process was found after
those runs. Native suites that use shared desktop dialogs should run sequentially.

Installer lifecycle evidence:
`C:\Users\Nico\AppData\Local\Temp\opencode\argenlarp-final-installer-r1\result.json`.
All five lifecycle checks passed; main executable bytes matched production.
The separately named smoke bundle only changes installer registration/shortcut
identity, and keeps the production executable and uninstall hook. All four
installer/uninstaller commands exited 0, including `/DELETEAPPDATA`; data and
unrelated sentinels were preserved. An initial concurrent bundling attempt hit
Windows error 32 while the executable was open; sequential bundling succeeded.
The final lifecycle rerun passed all five checks at
`C:\Users\Nico\AppData\Local\Temp\opencode\argenlarp-final-installer-r3\result.json`.
This compares installed bytes to executable SHA-256 `7a72cac9498149a2622ed0c2b6b570d8d706e25a0d85807f13983d1686624911`,
checks that production test observers are absent and reads the real native window
title. The partial concurrent rerun used
only its own smoke identity; its installer was subsequently uninstalled with
exit code 0 while retaining sentinels.

Real core contract evidence:
`C:\Users\Nico\AppData\Local\Temp\opencode\argenlarp-final-real-contract-r1\real-contract.json`.
Runtime version: `larp 0.1.0`. Core SHA-256:
`72f88260795f713f470ee012be0e689ca18ac927fd0460bcc0b7b2213677ff66`.
Only a copied executable and synthetic manifest were used; no game archives read.
The final core contract also passed at
`C:\Users\Nico\AppData\Local\Temp\opencode\argenlarp-final-real-contract-r2\real-contract.json`.

Packaging initially rejected the standard x86 NSIS bootstrapper. The package
script now validates the launcher as AMD64 and the NSIS bootstrapper separately;
the installer still installs the exact Windows x64 application. Package paths
include the source digest and never replace an existing installed runtime.

## Release identity

Build UTC: `2026-12-10T22:30:30.708Z`. Configuration: Cargo `release`
(optimized), Windows `x86_64-pc-windows-msvc`, Tauri production frontend with no
test observer. Base commit: `681c8cd091cbffd179651903aac678005372bfb7`;
the working tree is intentionally recorded as dirty.

Source inventory SHA-256:
`8b898ab40653a051ba8d591c4625723fc21c0df978a70c1b194c7d0b7e2ec849` (84 corresponding source/build files).

Executable:
`C:\Users\Nico\AppData\Local\Temp\opencode\argenlarp-advanced-cargo-target\release\argenlarp-launcher.exe`

Executable SHA-256:
`7a72cac9498149a2622ed0c2b6b570d8d706e25a0d85807f13983d1686624911`.

NSIS installer:
`C:\Users\Nico\AppData\Local\Temp\opencode\argenlarp-advanced-cargo-target\release\bundle\nsis\ArgenLARP V1_1.0.0_x64-setup.exe`

Installer SHA-256:
`99d7ce1ad8f21724ae9ca76a480108732912f2605d0140831b83cd673cdf1eaa`.

Launch directly, from any PowerShell working directory:

```powershell
& 'C:\Users\Nico\AppData\Local\Temp\opencode\argenlarp-advanced-cargo-target\release\argenlarp-launcher.exe'
```

## Automated evidence

`launcher/test-results/final-regression-r3/results.json` records all 38 native
regression checks. That instrumented debug build predates the final library-search
correction and frontend polish. The later frontend change keeps saved bars in
normal flow and compacts short-window navigation. Production tests below exercise
the final build.

The final native advanced suite runs the production executable, not a development
server or mocked IPC. Its fixtures contain a synthetic x64 runtime, six synthetic
archives, an isolated manifest and data/cache sentinels. The optional Windows
file-dialog check uses bounded Win32 messages to the owned common dialog. Update tests fetch the actual
official GitHub release asset and verify the published SHA-256; its release notes
are third-party text and are not adopted as evidence of this build's gameplay.

Exact native regression invocation, from `launcher/`:

```powershell
$env:ARGENLARP_TEST_EXE = 'C:\Users\Nico\AppData\Local\Temp\opencode\argenlarp-advanced-cargo-target\debug\argenlarp-launcher.exe'
$env:ARGENLARP_TEST_HOME = 'C:\Users\Nico\AppData\Local\Temp\opencode\argenlarp-final-regression-r3'
$env:ARGENLARP_TEST_OUTPUT = 'test-results/final-regression-r3'
$env:ARGENLARP_TEST_DOWNLOAD = '1'
$env:ARGENLARP_TEST_SDL = '1'
$env:ARGENLARP_VERIFIED_DLSS = 'C:\Users\Nico\AppData\Local\Temp\opencode\argenlarp-advanced-regression-r2\packages\d00b5b0ab29c3ca101b70c3a5ecb3a01b7ef33766a3383a28a18623083e6123e'
node tests/desktop.mjs
```

The directories above already exist after their successful runs. Reproduction
requires a new `ARGENLARP_TEST_HOME` (the tests deliberately refuse reuse).

## Delivered files

Package directory:
`C:\Users\Nico\Downloads\larp-workspaces\argenlarp-advanced-launcher-20261210\launcher\artifacts\ArgenLARP-Advanced-1.0.0-8b898ab40653`.

- `portable\argenlarp-launcher.exe` — actual release executable.
- `installer\ArgenLARP V1_1.0.0_x64-setup.exe` — actual per-user installer.
- `source\` — 84 matching source/build files with GPL text and attribution.
- `manifest.json`, `SHA256SUMS.txt`, `README.txt`, `VALIDATION.md`.

ZIP:
`C:\Users\Nico\Downloads\larp-workspaces\argenlarp-advanced-launcher-20261210\launcher\artifacts\ArgenLARP-Advanced-1.0.0-8b898ab40653.zip`.
Its final SHA-256 is in the adjacent `.zip.sha256` file; the validation document
does not embed its enclosing archive's checksum.

Launch the delivered portable binary:

```powershell
& 'C:\Users\Nico\Downloads\larp-workspaces\argenlarp-advanced-launcher-20261210\launcher\artifacts\ArgenLARP-Advanced-1.0.0-8b898ab40653\portable\argenlarp-launcher.exe'
```

Archive verification independently checks CRCs, every SHA256SUMS member, manifest
hash agreement, safe relative paths, case collisions, target metadata and fresh
extraction. The corresponding source and package never contain a game executable,
game content, user saves or a proprietary runtime SDK. The core remains selected
through the existing normal launcher workflow. Source changes are uncommitted;
the manifest records the real base SHA and dirty status.

## Final executable verification

VERIFIED: the executable extracted from the package passed all 13 advanced native
checks in `launcher/test-results/final-packaged-native-r1/results.json`. It ran as
a visible Windows Tauri/WebView2 application with title `ArgenLARP` and launcher
version `1.0.0`; there were no captured page exceptions. The test opened every
route, selected a file through the Windows dialog, saved/reloaded configurations,
downloaded an official release with its published SHA-256, checked reduced/off
motion, resized the native window to 850×620 / 1000×700 / 1440×900, restarted and
confirmed child/WebView2 cleanup.

VERIFIED: that exact extracted executable started the actual `larp 0.1.0` core's
`config` command, captured output and recorded exit 0. Evidence:
`C:\Users\Nico\AppData\Local\Temp\opencode\argenlarp-final-packaged-core-r1\real-contract.json`.
Its executable bytes match the delivered portable application and final build
stamp. Core/gameplay effects remain unverified. No new commits were created.
