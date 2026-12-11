# Build the delivered ArgenLARP source snapshot

This archive contains the parent ArgenLARP tree, the complete pristine VODKA
v0.5.4 source, launcher source and lockfiles, the exact integration patch and
all native UI tests. No Git history is needed to inspect or compile it.
`SOURCE-MANIFEST.json` identifies every archived source file, the uncommitted
snapshot, integration patch, runtime build and paired launcher.

Use Windows x64, Rust **1.98.1** with the MSVC target, Microsoft C++ Build
Tools and Windows SDK, DXC, Git, Python 3.11+, Node and pnpm. The CPU target
is x86-64-v3. Cargo and pnpm obtain the dependencies pinned by the included
lockfiles; Microsoft WebView2 and Visual C++ x64 are runtime prerequisites.

## Build directly from the archive

Extract the archive and run these commands from `ARGENLARP-SOURCE` in a
Developer PowerShell with the C++ toolchain available. Choose a new external
build directory; preserve the supplied pristine `upstream/vodka` snapshot.

```powershell
$sourceRoot = (Get-Location).Path
$buildRoot = 'C:/ArgenLARP-build-from-source'
New-Item -ItemType Directory $buildRoot -ErrorAction Stop
Copy-Item upstream/vodka "$buildRoot/derived" -Recurse
git -C "$buildRoot/derived" init --quiet
git -C "$buildRoot/derived" apply --check "$sourceRoot/argenlarp-integration/f10-integration/argenlarp-runtime.patch"
git -C "$buildRoot/derived" apply "$sourceRoot/argenlarp-integration/f10-integration/argenlarp-runtime.patch"
$port = Get-Content argenlarp-integration/f10-integration/port-provenance.json -Raw | ConvertFrom-Json
$env:ARGENLARP_PATCH_SHA256 = $port.patch_sha256
$env:VODKA_BUILD_ID = '901ec6ca149c-' + [DateTimeOffset]::UtcNow.ToString('yyyyMMddHHmmss')
$env:RUSTFLAGS = '-C target-cpu=x86-64-v3'
$env:CARGO_TARGET_DIR = "$buildRoot/runtime-target"
$env:CARGO_PROFILE_RELEASE_LTO = 'fat'
$env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '1'
Push-Location "$buildRoot/derived"
cargo build --release --locked -p larp --bin argenlarp --target x86_64-pc-windows-msvc
if ($LASTEXITCODE) { throw 'Runtime build failed' }
cargo test --locked -p larp-gpu -p larp-hle --lib --target x86_64-pc-windows-msvc argenlarp -- --test-threads=1
if ($LASTEXITCODE) { throw 'Native UI tests failed' }
Pop-Location
& "$buildRoot/runtime-target/x86_64-pc-windows-msvc/release/argenlarp.exe" --version
```

This produces the real `argenlarp.exe` and compiles the replacement shaders
under `derived/target/shader-replace`. It never builds the historical root
runtime as the product. A new build ID and platform tooling can change the
executable hash; binary bit-for-bit reproducibility is not claimed.
Initializing the separate derived repository prevents Git from inheriting an
unrelated parent repository and silently skipping patch paths. No commit or
Git history is needed for this snapshot build.

To compile the launcher against the **delivered** runtime manifest, extract
the accompanying release archive and set `runtimeRoot` to its `runtime`
directory. The source snapshot's launcher is compiled against the included
upstream settings schema.

```powershell
$runtimeRoot = 'C:/ArgenLARP-release/ArgenLARP/runtime'
$env:ARGENLARP_VODKA_SHA256 = (Get-FileHash "$runtimeRoot/argenlarp.exe").Hash.ToLowerInvariant()
$env:ARGENLARP_VODKA_MANIFEST_SHA256 = (Get-FileHash "$runtimeRoot/runtime-manifest.json").Hash.ToLowerInvariant()
Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
Remove-Item Env:CARGO_PROFILE_RELEASE_LTO -ErrorAction SilentlyContinue
Remove-Item Env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS -ErrorAction SilentlyContinue
$env:CARGO_TARGET_DIR = "$buildRoot/launcher-target"
pnpm --dir launcher install --frozen-lockfile
pnpm --dir launcher assets
Push-Location launcher
node node_modules/@tauri-apps/cli/tauri.js build --no-bundle -- --locked
if ($LASTEXITCODE) { throw 'Launcher build failed' }
Pop-Location
cargo test --locked --manifest-path launcher/src-tauri/Cargo.toml -- --test-threads=1
pnpm --dir launcher test
pnpm --dir launcher typecheck
pnpm --dir launcher lint
python -m unittest discover -s tools/tests -v
```

The launcher is `launcher-target/release/argenlarp-launcher.exe`. Keep it beside
the complete delivered `runtime` directory. Tauri's production frontend is
embedded; no Vite server or source checkout is required at run time.

## Stage a newly built runtime and pair a new launcher

For a new distributable with the provenance-enforcing scripts, use the Git
checkout workflow in `argenlarp-integration/README.md`. That workflow verifies
the exact upstream Git commit and every derived source byte, generates a new
runtime build record, stages the executable, dependencies and shaders, and
embeds the resulting runtime/manifest hashes in a newly built launcher.
The bundled snapshot supplies the source even if that repository is unavailable.

Use `upstream/vodka/scripts/get-runtimes.ps1 -Destination <dependencies>
-Components D3D12,FSR,SDL3` for the publisher-pinned baseline dependencies.
The scripts verify SHA-256 against the included upstream pin; do not substitute
an old `larp.exe`, an official `vodka.exe`, or shader outputs from the parent tree.
No game files, user saves or caches are build inputs.

`tools/vodka-native.py package` writes `ArgenLARP-Source.zip` and
`ArgenLARP-Release.zip`. Its gameplay record must identify the exact binaries.
For a candidate without actual in-game verification, explicitly pass
`--allow-unverified-gameplay` with status `BLOCKED` and a reason. This records
the limitation and retains all runtime, launcher and source identity checks.
`tools/verify-release.py` independently checks and extracts both archives.
