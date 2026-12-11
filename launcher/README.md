# ArgenLARP V2

Windows application built with Tauri 2, TypeScript and Vite. The canonical
executable is **`argenlarp-launcher.exe`**, product **ArgenLARP V2**, version
**2.0.0-rc.1**, Windows x64 MSVC. Its native window title is **ArgenLARP**.
Use its Play page to launch **`runtime/argenlarp.exe`**, built directly from
VODKA v0.5.4 with the original ArgenLARP F10 integration. VODKA retains the
native input/settings owner and F9 HUD. The launcher registers no global hotkeys.
The architecture and exact upstream pin are in
[the native integration contract](../argenlarp-integration/README.md).

The advanced continuation adds PC Setup, saved graphics profiles, configuration
backups, launcher shortcut capture, custom accent/material/motion preferences,
persistent launch history and verified official-release downloads. Play has a
dedicated launch hero and readiness summary. See
[advanced launcher details](../docs/advanced-launcher.md) and
[third-party attribution](ATTRIBUTION.md). These are the existing Tauri
application's integrated pages; no React or animation package is required.

Diagnostics also displays shader/pipeline cache paths and bounded sizes, honoring
pipeline overrides in the launcher and the runtime INI. Library presence/version
reports use the configured external folders when selected. These scans do not
move or delete files, and never load a discovered DLL to inspect it.

## Install and play

1. Install the ArgenLARP V2 Windows x64 setup artifact produced by the build.
2. Open ArgenLARP from its shortcut. The frontend, font and logo are
   embedded in the executable; Node and this source checkout are not needed.
3. On Play, select your game installation and the separate verified ArgenLARP
   directory containing `runtime/argenlarp.exe` and `runtime-manifest.json`.
   Foreign executables and mismatched hashes are rejected. Keep saves
   and caches outside the game folder.
4. Use Runtimes to verify/install supporting libraries. Choose supported
   settings on Play or Graphics; they persist for the next launch.
5. Select **Launch ARGENLARP**. Diagnostics shows the child PID, output,
   initialization evidence and exit status. Process creation does not prove gameplay.

The installer runs per user and requires WebView2 Evergreen. It can download its
bootstrapper when missing; this requires internet access. The core executable and
game content are supplied by the user. The package manager installs verified
supporting libraries, not a replacement core executable or game assets.

Settings offers explicit older-launcher configuration import and discovers
existing legacy configuration folders. Import preserves unknown fields and
never rewrites the source file. Review imported runtime paths and unsupported
options before launching. The `2/3` render-scale selection updates its persisted
readout immediately without replacing the control. Enter confirms persistence
with brief success feedback; failed writes keep the actual stored value visible.

Verified package members share one content store under the launcher home’s
`packages/` directory. Every reuse verifies SHA-256; shared archives are extracted
once for their catalogued members and discarded. Frontend output and generated
icons have input/output manifests; identical builds reuse them. Existing Cargo
artifacts and pnpm dependencies remain reusable. No cache-clearing step is needed.

## Build

Requires Node 24, pnpm 10, Rust 1.98.1 MSVC, Windows SDK/C++ build tools and
WebView2. From `launcher/`:

```powershell
pnpm install --frozen-lockfile
pnpm assets
pnpm build
pnpm test
cargo test --locked --manifest-path src-tauri/Cargo.toml
# Build production with an approved runtime/manifest pair from the repository root:
../tools/build-vodka-launcher.ps1 -RuntimeDirectory D:/ArgenLARP-candidate/runtime
```

The NSIS installer is under `src-tauri/target/release/bundle/nsis/` (or the selected
`CARGO_TARGET_DIR/release/bundle/nsis/`). It installs
the desktop launcher only. Select the separately built VODKA-derived `runtime/argenlarp.exe`,
the original installation, and separate data/cache directories on Play.

Quick settings on Play and all Graphics selectors save automatically. Graphics
retains Reload and standard-only Reset controls. Advanced runtime fields are
available in the experimental section. All changes apply on next launch.
Settings preserves the original launch options and adds inherited compatibility choices
without changing existing defaults. Review command includes compatibility
messages; unsupported non-default selections remain saved and prevent a launch
that would silently ignore them.

Runtimes checks pinned SHA-256 hashes and downloads missing supported libraries
from publisher URLs. Installed alternate versions are distinguished from
verified pinned versions. Replaced files are retained as uniquely named
transaction backups under `.argenlarp-runtime-backups/`. Restore on Runtimes
backs up current versions too. All packages stage before replacement; cancellation
and failures roll back. Interrupted transactions recover before another install
or launch; external changes stop recovery and retain backups for manual inspection.
Downloads never install into the game, source tree, data or cache.
Downloads occur on request; no DLL, SDK archive or game asset is included in git.
DLSS RR and INT8 remain visible with their missing runtime integration explained.

The installer removes only its executable, uninstaller, license resources and
shortcuts. Its uninstall hook always retains application data, even when Tauri's
standard uninstall dialog or `/DELETEAPPDATA` requests deletion. It never owns
the separately selected runtime, game, data or cache directories.

Launcher configuration defaults to Tauri's per-user application config folder.
`ARGENLARP_LAUNCHER_HOME` can select an isolated absolute folder for tests or
portable deployment. New launcher configurations use isolated
`%LOCALAPPDATA%/ArgenLARP/VODKA/0.5.4/{data,cache}` locations; existing user paths
remain recoverable. VODKA CLI defaults are still `%LOCALAPPDATA%/larp` when run
without the launcher. The adapter reads upstream's `MicrosoftGame.config` parser,
including title ID zero fallback.

## Package the advanced launcher

From the repository root, after `pnpm desktop:build` inside launcher:

```powershell
node launcher/scripts/package-launcher.mjs
```

Packaging checks a complete source inventory against the release build stamp,
checks executable/installer hashes, and includes corresponding source, GPL text,
attribution, a manifest and SHA256SUMS. Output is under `launcher/artifacts/`.
Local uncommitted source is explicitly recorded as dirty; it is never presented
as an official tagged build. The package contains the launcher, not game content
or a replacement core runtime.

## Validate the native desktop

```powershell
$env:VITE_ARGENLARP_TEST_HOOKS = '1'
node node_modules/@tauri-apps/cli/tauri.js build --debug --no-bundle --config tests/tauri.desktop.json -- --locked
$env:VITE_ARGENLARP_TEST_HOOKS = $null
$env:ARGENLARP_TEST_EXE = (Resolve-Path 'src-tauri/target/debug/argenlarp-launcher.exe').Path
$env:ARGENLARP_TEST_HOME = 'C:\Argenlarp-tests\fresh-desktop-run'
$env:ARGENLARP_TEST_DOWNLOAD = '1'
node tests/desktop.mjs
```

Use a new test folder. The suite creates synthetic executables/archives and
controls the actual Tauri WebView2; it does not mock IPC. Optional
`ARGENLARP_REAL_RUNTIME` and `ARGENLARP_REAL_GAME_DIR` verify a real runtime's
version/config interfaces without executing the game. Native gameplay smoke
testing requires a separate isolated input and matching runtime libraries.

The test activates stable DOM targets inside one JavaScript turn. It never uses
desktop coordinates for Refresh or Restore. `aria-busy` exposes completion for
accessibility and deterministic waits. The explicit test build records calls at
the frontend API boundary while preserving real IPC. Production builds remove
this observer; the installer suite checks the embedded script for its absence.
The test configuration uses `test-results/dist`, separate from production `dist`,
and an invisible native window to isolate automation from desktop input.
Set `ARGENLARP_TEST_DOWNLOAD=1` to include real DLSS downloads and restoration,
or provide a catalog-verified DLL with `ARGENLARP_VERIFIED_DLSS`. Restoration
coverage is mandatory. `ARGENLARP_TEST_SDL=1` also verifies SDL archive extraction
and the exact installed license hash. Results/screenshots go to
`ARGENLARP_TEST_OUTPUT` (default `test-results/desktop`).

Installer lifecycle validation uses `node node_modules/@tauri-apps/cli/tauri.js bundle --bundles nsis
--no-binary-patching --config <test-config.json>` after the production build.
The override changes only `productName` (`ARGENLARP Desktop Smoke 20261209 ...`)
and `identifier` (`com.argenlarp.desktop.smoke...`). It packages the exact
production executable and resources with a separate uninstall registration.
Set `ARGENLARP_INSTALLER`, a fresh `ARGENLARP_INSTALLER_HOME`, the matching
`ARGENLARP_INSTALLER_ID`, and `ARGENLARP_VERIFIED_DLSS`, then run
`node tests/installer.mjs`. The test installs, restarts, imports/restores runtime
files, reinstalls, and uninstalls while checking saved settings and data sentinels.

`scripts/runtime-smoke.ps1` takes explicit game/runtime/library/shader/evidence
paths and the production launcher executable. It copies small inputs and holds
read-only handles to original large archives while exposing them through links.
The runtime gets fresh data and caches. Its executable hash, OS process command,
version, launch contract, output, and before/after game inventory are recorded.
Process startup is distinct from gameplay verification.

The older smoke script and fixture suites above document the historical ArgenLARP
runtime contract. They are not VODKA validation. Use `tests/vodka-native.mjs` for
the real compiled launcher/VODKA process path, with fresh isolated data and caches.
Build the launcher with `../tools/build-vodka-launcher.ps1 -RuntimeDirectory <dir>`
to bind its approved runtime and manifest hashes. Packaging is gated by
`../tools/vodka-native.py`; do not use the historical runtime packagers.

The final product evidence, exact commands, artifact identities and limitations
are in [the validation report](../docs/launcher-validation.md).

See [recovery inventory](../docs/launcher-recovery-inventory.md) and
[compatibility report](../docs/launcher-compatibility-report.md) for option
status, evidence and remaining work.

## Attribution

GPL-3.0-or-later, as the repository license. Process events, configuration/INI
handling and package definitions adapt the pinned VODKA v0.5.4 reference at
`901ec6ca149c3440dbd732abfc98f64d00438ffe`; older VODKA revisions mentioned in
the engineering history are historical context only. Changes are marked
2026-12-09 in source. No VODKA branding or proprietary DLL is redistributed by
this source tree. Archivo by Omnibus-Type uses the included SIL OFL notice.
