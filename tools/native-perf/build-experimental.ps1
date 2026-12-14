param(
    [Parameter(Mandatory=$true)][string]$Worktree,
    [Parameter(Mandatory=$true)][string]$TargetDir,
    [string]$SeriesPath,
    [ValidateRange(1,16)][int]$Jobs=4
)
$ErrorActionPreference='Stop'
$source=(Resolve-Path -LiteralPath $Worktree).Path
$target=[IO.Path]::GetFullPath($TargetDir)
if($target.StartsWith($source+[IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase)){
    throw 'Keep experimental Cargo outputs outside the source worktree'
}
if((git -C $source status --porcelain=v1 --untracked-files=all)){
    throw 'Commit the reviewed runtime patches before building; an exact commit must identify the experiment'
}
if((git -C $source merge-base --is-ancestor 901ec6ca149c3440dbd732abfc98f64d00438ffe HEAD) -or $LASTEXITCODE -ne 0){
    throw 'Runtime does not derive from the required VODKA v0.5.4 pin'
}
$commit=(git -C $source rev-parse HEAD).Trim()
$product=Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
if(-not $SeriesPath){$SeriesPath=Join-Path $product 'argenlarp-integration/performance/series.json'}
$seriesFile=(Resolve-Path -LiteralPath $SeriesPath).Path
$seriesRecord=Get-Content -Raw -LiteralPath $seriesFile | ConvertFrom-Json
$tree=(git -C $source rev-parse 'HEAD^{tree}').Trim()
if($tree -ne $seriesRecord.source_tree){throw 'Runtime source tree differs from the reviewed performance series'}
$integration=Join-Path $product 'argenlarp-integration/f10-integration/argenlarp-runtime.patch'
$patchHash=(Get-FileHash -LiteralPath $integration).Hash.ToLowerInvariant()
$original='181ada1b6893b5457e3820b719612a6767b2fd78470e5437c73d964ccc5160f6'
if($patchHash -ne $original){throw 'The pinned F10 integration changed; inspect provenance before building'}
$recordPath=Join-Path $target 'experimental-build.json'
if(Test-Path -LiteralPath $recordPath){throw 'Use a new target directory; previous build records are retained'}
$variables=@{
    CARGO_TARGET_DIR=$target; RUSTFLAGS='-C target-cpu=x86-64-v3'; CARGO_ENCODED_RUSTFLAGS=$null
    CARGO_PROFILE_RELEASE_LTO='fat'; CARGO_PROFILE_RELEASE_CODEGEN_UNITS='1'
    ARGENLARP_PATCH_SHA256=$patchHash
    ARGENLARP_PERFORMANCE_COMMIT=$commit
    VODKA_BUILD_ID=('901ec6ca149c-'+[DateTimeOffset]::UtcNow.ToString('yyyyMMddHHmmss'))
}
$before=@{}
$started=[DateTimeOffset]::UtcNow.ToString('o')
foreach($key in $variables.Keys){
    $before[$key]=[Environment]::GetEnvironmentVariable($key,'Process')
    [Environment]::SetEnvironmentVariable($key,$variables[$key],'Process')
}
Push-Location -LiteralPath $source
try {
    $ErrorActionPreference='Continue'
    cargo build --release --locked -j $Jobs -p larp --bin argenlarp --target x86_64-pc-windows-msvc
    $buildExit=$LASTEXITCODE
} finally {
    Pop-Location
    foreach($key in $before.Keys){[Environment]::SetEnvironmentVariable($key,$before[$key],'Process')}
    $ErrorActionPreference='Stop'
}
if($buildExit -ne 0){throw "Experimental runtime build failed: $buildExit"}
if((git -C $source status --porcelain=v1 --untracked-files=all) -or (git -C $source rev-parse HEAD).Trim() -ne $commit){
    throw 'Runtime sources changed during compilation'
}
$exe=Join-Path $target 'x86_64-pc-windows-msvc/release/argenlarp.exe'
[ordered]@{
    status='TESTED'; build_exit_code=$buildExit; experimental=$true; release_ready=$false
    upstream_commit='901ec6ca149c3440dbd732abfc98f64d00438ffe'; source_commit=$commit; source_tree=$tree
    series_sha256=(Get-FileHash -LiteralPath $seriesFile).Hash.ToLowerInvariant()
    base_integration_patch_sha256=$patchHash; build_id=$variables.VODKA_BUILD_ID
    runtime=$exe; runtime_sha256=(Get-FileHash -LiteralPath $exe).Hash.ToLowerInvariant()
    target_cpu='x86-64-v3'; lto='fat'; codegen_units=1; jobs=$Jobs
    command='cargo build --release --locked -p larp --bin argenlarp --target x86_64-pc-windows-msvc'
    started_utc=$started; finished_utc=[DateTimeOffset]::UtcNow.ToString('o')
    gameplay='BLOCKED pending actual validation'; settings_modified=$false
} | ConvertTo-Json | Set-Content -LiteralPath $recordPath -Encoding utf8
Write-Output $exe
