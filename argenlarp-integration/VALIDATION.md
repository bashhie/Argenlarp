# ArgenLARP V2 — pristine VODKA validation

Historical evidence: this record predates the current integrated executable
and release retry. Use [RELEASE_NOTES.md](../RELEASE_NOTES.md) and the
[retry validation](../docs/release-retry-validation-20261211.md) for the delivered
`argenlarp.exe` pair, archive workflow and current publication authorization.

This report covers the VODKA-native continuation only. Earlier ArgenLARP
`larp.exe` tests and gameplay observations are historical and do not validate
this runtime pair. No remote publication is authorized or performed.

## A. VODKA clone and provenance — TESTED

- Checkout: `upstream/vodka`.
- Origin: `https://github.com/skuza-oss/vodka.git`.
- Recovered clone reflog: `2026-12-10 21:54:19 -0300`, direct official clone.
- Tag: `v0.5.4`; peeled commit: `901ec6ca149c3440dbd732abfc98f64d00438ffe`.
- Detached at that commit after verifying the pre-existing tree was clean.
- `git diff --exit-code`, `git diff --cached --exit-code`, and untracked source
  inspection pass after the official build. A final check remains required.
- License: GPL-3.0-or-later. No runtime, shader, Cargo, launcher or script source
  was edited in the upstream checkout.

## B. Runtime executable — TESTED

Built by the unmodified `scripts/build-release.ps1` with
`-TargetDir D:\ArgenLARP-builds\vodka-901ec6ca149c`, exit **0**.
Toolchain: `rustc 1.98.1 (48a229cea 2026-09-01)`, Windows MSVC x64;
`target-cpu=x86-64-v3`, fat LTO, one codegen unit, no additional runtime features.
The official script builds Cargo package `larp` from the upstream checkout;
its binary target is explicitly `vodka`, not a renamed `larp.exe`.

- Cargo output: `D:\ArgenLARP-builds\vodka-901ec6ca149c\x86_64-pc-windows-msvc\release\vodka.exe`.
- Size: **26,724,864 bytes**.
- SHA-256: `e47db5a2d965c4d0597d43c405716a6e9ca012072fc3dc9337942774bb982fed`.
- Build ID: `901ec6ca149c-20261211135003`.
- CLI: `vodka 0.1.0` (the upstream workspace version); release: **v0.5.4**.
- Matching official build output includes **176 shader files**.
- Official v0.5.4 release ZIP was also independently downloaded and matched
  published SHA-256 `390db9da2c6b7a8dfd61b92788b3648462d8c8716c157499d5423fb32dea4381`.
  Its executable hash is
  `a1cdb4bcc922100ee138f37417f5cfd5a1d8b52086bb39308131bcde8b663f77` and build ID
  `901ec6ca149c-20261211004937`. This is a separate artifact, not the tested
  source-build identity.

The staged source build lives under the task's external evidence directory in
`runtime installation Córdoba with spaces`. Its manifest records every shipped
member, hash, dependency, origin and verification time. Dependencies were fetched
with pristine upstream `get-runtimes.ps1`: Agility **1.620.2**, SDL **3.4.20**,
FidelityFX **2.4.0**; separately installed optional DLSS **310.9.16** and Streamline
**2.14.16** retain publisher notices. Microsoft/AMD signed binaries were verified
by both pinned hashes and valid publisher Authenticode signatures. The portable
baseline uses FSR; optional NVIDIA SDK binaries are not automatically bundled.

## C. ArgenLARP launcher — PARTIALLY IMPLEMENTED

The existing `launcher` application is adapted in place. Runtime identity and
schema live in `launcher/src-tauri/src/vodka.rs`; the adapter remains in
`compatibility.rs`. No renderer/runtime crate is built by the launcher pipeline.

Implemented: portable runtime discovery, native directory picker, SHA-256 and
commit/build-marker checks, structured argv/environment, isolated default data
locations, source-backed settings definitions, resolution sidecar, legacy config
recovery backup, profile compatibility notices, selected-dependency hash checks,
OS child-image verification, PID/parent/time reporting, source-backed startup
milestones and preservation of process exit codes.

The JSON field `paths.larpExe` remains for backward-compatible preference import;
its only accepted product runtime is `vodka.exe`. Existing paths and unsupported
values are preserved and reported. The launcher's own branding and pages remain.

Build/desktop process execution results are recorded below when completed.

## D. F10 — PARTIALLY IMPLEMENTED

VODKA owns native F10 Settings/Controls and F9 HUD. Launcher shortcuts are local
to its focused window and reject F-keys. No global F10 interception, custom
injected overlay, DLL injection, memory writes or runtime patches were added.

Native graphics choices use upstream schema/INI. Native controls use
`LARP_MNK_BINDINGS` and `bindings.ini` in isolated data unless explicitly selected.
ArgenLARP `controls.ini`, custom runtime telemetry and deferred-recording
extensions are unavailable and block launch if selected. Live external settings
IPC is unavailable; launcher edits are locked while running and native edits can
be reloaded after exit. Resolution persists outside VODKA INI and maps to
`LARP_RESOLUTION`. Native F10 gameplay certification remains required.

## E. Gameplay — BLOCKED pending execution

Process creation, D3D12 device creation and swap-chain setup are separate from
first visible rendering and interactive 3D gameplay. No current in-game result
has yet been certified. Cold cache testing uses new VODKA data/cache locations;
historical ArgenLARP caches are not copied. Test saves are a separate byte copy.

## F. Automated tests — TESTED, limited scope

- Native launcher tests rerun: **73 passed, 0 failed**, including adapter,
  schema/sidecar, config recovery, process ownership, exit codes, native startup
  log parsing, portable Unicode discovery and rejection of foreign runtimes.
- Frontend tests rerun: **14 passed, 0 failed**.
- TypeScript, frontend lint and frontend formatting: exit **0**.
- New packaging guard tests: **3 passed**. They prove packaging refuses an
  uncertified gameplay record, source-tree output and duplicate ZIP paths.
- Root ArgenLARP runtime tests/builds were not run for this integration.
- No automated result above is actual VODKA gameplay/F10 certification.

## G. Release archives — BLOCKED pending gameplay validation

`ARGENLARP-SOURCE.zip` and `ARGENLARP-RELEASE.zip` have not been generated by this
continuation. The user explicitly requires successful native VODKA gameplay/F10
validation before delivery packaging. Existing archives from the earlier
`larp.exe` product are historical and must not be presented as these deliverables.

`tools/vodka-native.py` stages verified runtime members and gates dual-archive
creation on the exact runtime/launcher hashes and required in-game checks. A
clean extracted-package gameplay run remains a separate final requirement.

## H. Known limitations

- ArgenLARP runtime-center overlays and runtime-specific telemetry are not a
  supported VODKA extension point; no alternate F10 implementation is supplied.
- `controls.ini` has a different schema from VODKA's `bindings.ini`.
- MFG-Unlocker/custom DLL loading and entitlement/content overrides are excluded.
- Old NGX/backend overrides, custom shader replacements and unknown settings are
  retained but unavailable until explicitly reviewed/reset.
- `Untested` title fields require host/game visual evidence; availability does
  not establish an effect. Quality/driver/provider initialization remains subject
  to actual runtime output. No comparative performance gain has been measured.
- VODKA v0.5.4 upstream supports Windows NVIDIA; no AMD/Intel or second-machine
  gameplay validation is inferred.
- Upstream's internal self-relaunch can create a replacement child; complete
  replacement-process adoption is not yet certified by this integration.

## I. Final decision

**NOT READY — VODKA INTEGRATION INCOMPLETE** until the remaining real process,
gameplay, native F10, normal shutdown and extracted-package gates are completed.
