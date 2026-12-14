param(
    [Parameter(Mandatory=$true)][string]$Worktree,
    [Parameter(Mandatory=$true)][string]$TargetDir,
    [Parameter(Mandatory=$true)][string]$ReferenceDirectory,
    [switch]$Candidate,
    [switch]$PublicPaths
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot 'windows-paths.ps1')
Assert-ArgenLARPBuildEnvironment
$derived = Resolve-ArgenLARPPath $Worktree $repo -Existing
$target = Resolve-ArgenLARPPath $TargetDir $repo
$reference = Resolve-ArgenLARPPath $ReferenceDirectory $repo -Existing
if ($derived -eq $reference) { throw 'Use a separate derived worktree' }
$provenancePath = Join-Path $repo 'argenlarp-integration/vodka07/provenance.json'
$patchPath = Join-Path $repo 'argenlarp-integration/vodka07/runtime.patch'
$port = Get-Content -Raw -LiteralPath $provenancePath | ConvertFrom-Json
$verifyArgs = @((Join-Path $PSScriptRoot 'verify-vodka07-derived.py'), '--reference', $reference, '--worktree', $derived, '--provenance', $provenancePath, '--patch', $patchPath)
if ($Candidate) {
    $verifyArgs = @((Join-Path $PSScriptRoot 'verify-functional-source.py'), '--reference', $reference, '--source', $derived)
    $renderer = Get-Content -Raw -LiteralPath (Join-Path $repo 'argenlarp-integration/whiskey/provenance.json') | ConvertFrom-Json
}
$ErrorActionPreference = 'Continue'
& python @verifyArgs
$verifyExit = $LASTEXITCODE
$ErrorActionPreference = 'Stop'
if ($verifyExit -ne 0) { throw 'VODKA 0.7.0 derived-source verification failed' }
$buildId = 'ad61e45734ef-' + [DateTimeOffset]::UtcNow.ToString('yyyyMMddHHmmss')
$settings = @{
    RUSTFLAGS = '-C target-cpu=x86-64-v3'
    CARGO_ENCODED_RUSTFLAGS = $null
    CARGO_TARGET_DIR = $target
    CARGO_PROFILE_RELEASE_LTO = 'fat'
    CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '1'
    VODKA_BUILD_ID = $buildId
    ARGENLARP_PATCH_SHA256 = $port.patch_sha256
    ARGENLARP_RENDERER_PATCH_SHA256 = if ($Candidate) { $renderer.patch_sha256 } else { $null }
}
if ($PublicPaths) {
    $profileRoot = [Environment]::GetFolderPath('UserProfile')
    $mappings = @(@($profileRoot, '/builder'), @($derived, '/source/runtime'), @($target, '/build/runtime'), @($repo, '/source/product'))
    $flags = @('-C', 'target-cpu=x86-64-v3')
    foreach ($mapping in $mappings) {
        $flags += '--remap-path-prefix=' + $mapping[0] + '=' + $mapping[1]
        $flags += '--remap-path-prefix=' + $mapping[0].Replace('\', '/') + '=' + $mapping[1]
    }
    $flags += '-Clink-arg=/PDBALTPATH:%_PDB%'
    $settings.RUSTFLAGS = $null
    $settings.CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    # C/C++ debug paths also enter PDBs through allocator dependencies.
    $settings.CL = ($env:CL + ' /experimental:deterministic /pathmap:"' + $profileRoot + '=/builder" /pathmap:"' + $derived + '=/source/runtime" /pathmap:"' + $target + '=/build/runtime"').Trim()
    $settings.CFLAGS = ($env:CFLAGS + ' /experimental:deterministic /d1trimfile:"' + $profileRoot + '\"').Trim()
}
$previous = @{}
$started = [DateTimeOffset]::UtcNow.ToString('o')
foreach ($key in $settings.Keys) {
    $previous[$key] = [Environment]::GetEnvironmentVariable($key, 'Process')
    [Environment]::SetEnvironmentVariable($key, $settings[$key], 'Process')
}
Push-Location -LiteralPath $derived
try {
    $ErrorActionPreference = 'Continue'
    & cargo build --release --locked -p larp --bin argenlarp --target x86_64-pc-windows-msvc
    $buildExit = $LASTEXITCODE
} finally {
    Pop-Location
    foreach ($key in $previous.Keys) { [Environment]::SetEnvironmentVariable($key, $previous[$key], 'Process') }
    $ErrorActionPreference = 'Stop'
}
if ($buildExit -ne 0) { throw "Derived runtime build failed with exit $buildExit" }
& python @verifyArgs
if ($LASTEXITCODE -ne 0) { throw 'Derived VODKA 0.7.0 source changed during build' }
$exe = Join-Path $target 'x86_64-pc-windows-msvc/release/argenlarp.exe'
$bytes = [IO.File]::ReadAllBytes($exe)
$text = [Text.Encoding]::GetEncoding(28591).GetString($bytes)
if (-not $text.Contains("VODKA-BUILD-ID:$buildId;")) { throw 'Runtime does not carry this build ID' }
if (-not $text.Contains("ARGENLARP-INTEGRATION:$($port.patch_sha256);")) { throw 'Runtime does not carry the approved integration identity' }
try {
    $ErrorActionPreference = 'Continue'
    $version = (& $exe --version).Trim()
    $versionExit = $LASTEXITCODE
} finally { $ErrorActionPreference = 'Stop' }
if ($versionExit -ne 0 -or $version -ne 'argenlarp 3.0.0-rc.1+vodka.0.7.0') { throw 'Derived CLI identity mismatch' }
if ($Candidate -and -not $text.Contains("ARGENLARP-RENDERER:$($renderer.patch_sha256);")) { throw 'Runtime renderer identity mismatch' }
[ordered]@{
    command = 'cargo build --release --locked -p larp --bin argenlarp --target x86_64-pc-windows-msvc'
    worktree = $derived; upstream_commit = $port.upstream_commit; patch_sha256 = $port.patch_sha256
    runtime_executable = 'argenlarp.exe'; runtime_sha256 = (Get-FileHash -LiteralPath $exe).Hash.ToLowerInvariant()
    runtime_binary_is_pristine = $false; f10_integration = $true; build_id = $buildId
    renderer_patch_sha256 = if ($Candidate) { $renderer.patch_sha256 } else { $null }
    profile = 'release'; architecture = 'x86_64-pc-windows-msvc'; target_cpu = 'x86-64-v3'; lto = 'fat'; codegen_units = 1
    public_paths = [bool]$PublicPaths
    cli_version = $version; exit_code = 0; started_utc = $started; finished_utc = [DateTimeOffset]::UtcNow.ToString('o')
} | ConvertTo-Json | Set-Content -LiteralPath (Join-Path (Split-Path -Parent $exe) 'argenlarp-runtime-build.json') -Encoding utf8
Write-Output $exe
exit 0
