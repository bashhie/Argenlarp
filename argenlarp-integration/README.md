# ArgenLARP V2: VODKA v0.5.4 + original ArgenLARP F10

The product process relationship is:

```text
argenlarp-launcher.exe
└── runtime/argenlarp.exe
    └── supported runtime/game processes, when required by the title
```

`runtime/argenlarp.exe` is built directly by Cargo from VODKA **v0.5.4**, commit
**901ec6ca149c3440dbd732abfc98f64d00438ffe**, plus the authorized
[`f10-integration/argenlarp-runtime.patch`](f10-integration/argenlarp-runtime.patch).
The patch changes the executable/CLI identity and connects the original
ArgenLARP F10 painter to VODKA's native settings and input owner. VODKA's GPU,
shader translator, cache, loader, audio, dependencies and v0.5.4 performance
implementation remain those of the pin. The parent workspace's historical
gameplay runtime is not a build input.

`upstream/vodka` is the pristine official reference. Never edit or apply the
patch there. Upstream attribution, license, original release hashes and commit
build marker remain recorded. The resulting executable is an attributed
derived build, not an official unmodified VODKA release.

## Reproduce and stage

The complete source ZIP also includes [BUILD_FROM_SOURCE.md](../BUILD_FROM_SOURCE.md)
for compilation directly from its bundled source snapshot, without Git history.

From the ArgenLARP source checkout, with Rust 1.98.1 MSVC, C++/Windows SDK,
DXC, Python, Node and pnpm installed:

```powershell
git clone https://github.com/skuza-oss/vodka.git upstream/vodka
git -C upstream/vodka checkout --detach 901ec6ca149c3440dbd732abfc98f64d00438ffe
git -C upstream/vodka worktree add --detach D:/ArgenLARP-builds/derived 901ec6ca149c3440dbd732abfc98f64d00438ffe
python tools/prepare-vodka-f10.py D:/ArgenLARP-builds/derived
python tools/vodka-native.py verify-derived --worktree D:/ArgenLARP-builds/derived
./tools/build-argenlarp-runtime.ps1 -Worktree D:/ArgenLARP-builds/derived -TargetDir D:/ArgenLARP-builds/runtime-target
```

Alternatively, apply `argenlarp-runtime.patch` with `git apply` in a clean,
separate checkout of the pin; the patch includes all F10 sources and uses only
relative module paths. `verify-derived` checks every upstream tracked file and
each authorized added file. `port-provenance.json` contains patch/source hashes
and the original painter's source identity. The build uses `--locked`,
`--bin argenlarp`, `x86-64-v3`, fat LTO and one codegen unit, matching the
upstream release optimization settings. It embeds the upstream build ID and
the integration patch digest.

Prepare pinned supporting libraries using upstream's `scripts/get-runtimes.ps1`
in a separate dependency folder, then stage them with the matching shaders:

```powershell
python tools/vodka-native.py stage-runtime --worktree D:/ArgenLARP-builds/derived --payload D:/ArgenLARP-builds/runtime-target/x86_64-pc-windows-msvc/release --dependencies D:/ArgenLARP-dependencies --output D:/ArgenLARP-candidate/runtime
./tools/build-vodka-launcher.ps1 -RuntimeDirectory D:/ArgenLARP-candidate/runtime
```

The launcher remains `argenlarp-launcher.exe`. It embeds the approved runtime
and manifest SHA-256, validates the F10 marker, discovers
`runtime/argenlarp.exe`, and checks the actual child image using
`QueryFullProcessImageNameW`. An installed manifest cannot approve another
binary. The JSON field `paths.larpExe` remains for preference compatibility;
its value must select `argenlarp.exe`. Neither `vodka.exe` nor old `larp.exe`
is accepted or packaged as the product runtime.

## Configuration and F10

Supported VODKA `LARP_*` variables, title-specific `settings.ini`, native
`bindings.ini`, settings defaults and Now/Reset/Start semantics are preserved.
The launcher reads the pinned source schema. Original ArgenLARP `controls.ini`,
deferred rendering and CSV telemetry extensions are not part of this engine.
Unsupported imported values remain recoverable and block launch until resolved.
Resolution is a launcher sidecar forwarded as `LARP_RESOLUTION`.

F10 uses the original ArgenLARP appearance and navigation through the existing
VODKA F10 input owner. Graphics changes use Apply/Cancel and VODKA setters;
Controls retains VODKA's native editor. F9 retains the native performance HUD.
No global launcher hotkey competes with either key. The UI is drawn in a
runtime-owned Windows companion window; the GPU renderer and shaders are
unchanged. See [the port details](f10-integration/README.md).

## Validation and packaging

Run the production launcher against the staged runtime using
`launcher/tests/vodka-native.mjs`. The driver records Windows image path and
parent PID, hashes, arguments, settings, logs and exit status. Visual gameplay,
movement, camera, F10, F9, persistence, normal shutdown and relaunch must be
observed separately. A successful build or swap chain is not gameplay.

```powershell
python tools/vodka-native.py package --runtime D:/ArgenLARP-candidate/runtime --launcher <build>/release/argenlarp-launcher.exe --gameplay <evidence>/gameplay.json --output D:/ArgenLARP-delivery
python tools/verify-release.py --archives D:/ArgenLARP-delivery --extraction D:/ArgenLARP-extraction --runtime D:/ArgenLARP-candidate/runtime/argenlarp.exe --launcher <build>/release/argenlarp-launcher.exe
git -C upstream/vodka status --porcelain=v1 --untracked-files=all
```

`tools/package-release.py` and `tools/package-v2.py` delegate to this same
packaging gate. To deliver a candidate with gameplay still unverified, pass
`--allow-unverified-gameplay` and a pair-bound gameplay record with status
`BLOCKED` and a reason. The release notes retain that limitation; no partial
or historical run is promoted to verified gameplay. The two delivery archives,
`ArgenLARP-Source.zip` and `ArgenLARP-Release.zip`, contain corresponding source and
the portable `argenlarp-launcher.exe` + `runtime/argenlarp.exe` layout. A clean
extracted-package gameplay run is a separate requirement. Current evidence
and limitations are in [VALIDATION.md](VALIDATION.md).

VODKA and ArgenLARP source retain GPL-3.0-or-later attribution. Preserve all
upstream and publisher notices and complete corresponding source. No game
content, saves or caches belong in a delivery archive.
