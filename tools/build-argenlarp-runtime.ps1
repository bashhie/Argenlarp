param(
    [Parameter(Mandatory=$true)][string]$Worktree,
    [Parameter(Mandatory=$true)][string]$TargetDir
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$derived = (Resolve-Path -LiteralPath $Worktree).Path
$target = [IO.Path]::GetFullPath($TargetDir)
$reference = Join-Path $repo 'upstream/vodka'
if ($derived -eq (Resolve-Path -LiteralPath $reference).Path) { throw 'Use a separate derived worktree' }
& python (Join-Path $PSScriptRoot 'vodka-native.py') verify-derived --worktree $derived
if ($LASTEXITCODE -ne 0) { throw 'Derived source verification failed' }
$port = Get-Content -Raw -LiteralPath (Join-Path $repo 'argenlarp-integration/f10-integration/port-provenance.json') | ConvertFrom-Json
$buildId = '901ec6ca149c-' + [DateTimeOffset]::UtcNow.ToString('yyyyMMddHHmmss')
$settings = @{
    RUSTFLAGS = '-C target-cpu=x86-64-v3'
    CARGO_ENCODED_RUSTFLAGS = $null
    CARGO_TARGET_DIR = $target
    CARGO_PROFILE_RELEASE_LTO = 'fat'
    CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '1'
    VODKA_BUILD_ID = $buildId
    ARGENLARP_PATCH_SHA256 = $port.patch_sha256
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
& python (Join-Path $PSScriptRoot 'vodka-native.py') verify-derived --worktree $derived
if ($LASTEXITCODE -ne 0) { throw 'Source changed during build' }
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
if ($versionExit -ne 0 -or $version -ne $port.cli_version) { throw 'Derived CLI identity mismatch' }
[ordered]@{
    command = 'cargo build --release --locked -p larp --bin argenlarp --target x86_64-pc-windows-msvc'
    worktree = $derived; upstream_commit = $port.upstream_commit; patch_sha256 = $port.patch_sha256
    runtime_executable = 'argenlarp.exe'; runtime_sha256 = (Get-FileHash -LiteralPath $exe).Hash.ToLowerInvariant()
    runtime_binary_is_pristine = $false; f10_integration = $true; build_id = $buildId
    profile = 'release'; architecture = 'x86_64-pc-windows-msvc'; target_cpu = 'x86-64-v3'; lto = 'fat'; codegen_units = 1
    cli_version = $version; exit_code = 0; started_utc = $started; finished_utc = [DateTimeOffset]::UtcNow.ToString('o')
} | ConvertTo-Json | Set-Content -LiteralPath (Join-Path (Split-Path -Parent $exe) 'argenlarp-runtime-build.json') -Encoding utf8
Write-Output $exe
exit 0
