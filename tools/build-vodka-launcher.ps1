param(
    [Parameter(Mandatory=$true)][string]$RuntimeDirectory,
    [string]$TargetDir,
    [switch]$NoBundle
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$runtime = (Resolve-Path -LiteralPath $RuntimeDirectory).Path
$manifestFile = Join-Path $runtime 'runtime-manifest.json'
$manifest = Get-Content -Raw -LiteralPath $manifestFile | ConvertFrom-Json
if ($manifest.runtime_provider -ne 'vodka' -or $manifest.runtime_commit -ne '901ec6ca149c3440dbd732abfc98f64d00438ffe') { throw 'Unexpected runtime provenance' }
& python (Join-Path $PSScriptRoot 'vodka-native.py') verify-runtime --runtime $runtime
if ($LASTEXITCODE -ne 0) { throw 'Derived ArgenLARP runtime verification failed' }
if ($manifest.runtime_executable -ne 'argenlarp.exe' -or $manifest.origin -ne 'derived-source-build' -or -not $manifest.f10_integration) { throw 'ArgenLARP F10 runtime identity is required' }
if ((Get-FileHash -LiteralPath (Join-Path $runtime 'argenlarp.exe')).Hash -ne $manifest.runtime_sha256) { throw 'Runtime hash mismatch' }
if (git -C (Join-Path $repo 'upstream/vodka') status --porcelain=v1 --untracked-files=all) { throw 'VODKA checkout is not pristine' }
$env:ARGENLARP_VODKA_SHA256 = $manifest.runtime_sha256
$env:ARGENLARP_VODKA_MANIFEST_SHA256 = (Get-FileHash -LiteralPath $manifestFile).Hash.ToLowerInvariant()
if ($TargetDir) { $env:CARGO_TARGET_DIR = [IO.Path]::GetFullPath($TargetDir) }
$started = [DateTimeOffset]::UtcNow.ToString('o')
$preference = $ErrorActionPreference
try {
    # pnpm/Tauri write normal build progress to stderr. Windows PowerShell
    # must judge native builds by exit status rather than treating that as fatal.
    $ErrorActionPreference = 'Continue'
    if ($NoBundle) {
        & pnpm --dir (Join-Path $repo 'launcher') assets
        if ($LASTEXITCODE -ne 0) { throw 'Launcher asset preparation failed' }
        # The pnpm PowerShell shim consumes `--` before Tauri can forward it
        # to Cargo. Invoke the installed CLI directly to retain --locked.
        Push-Location -LiteralPath (Join-Path $repo 'launcher')
        try {
            & node 'node_modules/@tauri-apps/cli/tauri.js' build --no-bundle '--' --locked
        } finally { Pop-Location }
    } else {
        & pnpm --dir (Join-Path $repo 'launcher') desktop:build
    }
    $buildExit = $LASTEXITCODE
} finally { $ErrorActionPreference = $preference }
if ($buildExit -ne 0) { throw "ArgenLARP launcher build failed with exit $buildExit" }
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $repo 'launcher/src-tauri/target' }
$exe = Join-Path $target 'release/argenlarp-launcher.exe'
[ordered]@{ command=if($NoBundle){'pnpm --dir launcher assets; (from launcher) node node_modules/@tauri-apps/cli/tauri.js build --no-bundle -- --locked'}else{'pnpm --dir launcher desktop:build'}; bundled=(-not $NoBundle); exitCode=0; startedUtc=$started; completedUtc=[DateTimeOffset]::UtcNow.ToString('o'); launcher=$exe; launcherSha256=(Get-FileHash -LiteralPath $exe).Hash; runtimeSha256=$env:ARGENLARP_VODKA_SHA256; runtimeManifestSha256=$env:ARGENLARP_VODKA_MANIFEST_SHA256 } | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $target 'release/vodka-launcher-build.json') -Encoding utf8
exit 0
