param(
    [Parameter(Mandatory=$true)][string]$Seed,
    [Parameter(Mandatory=$true)][string]$Destination,
    [Parameter(Mandatory=$true)][string]$EvidenceDirectory
)
$ErrorActionPreference='Stop'
$seedPath=(Resolve-Path -LiteralPath $Seed).Path
$destinationPath=[IO.Path]::GetFullPath($Destination)
$evidence=[IO.Path]::GetFullPath($EvidenceDirectory)
if(Test-Path -LiteralPath $destinationPath){throw "Existing cache arm is preserved; choose a new directory: $destinationPath"}
if($destinationPath.StartsWith($seedPath+[IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase)){
    throw 'Writable cache arm cannot be inside its immutable seed'
}
if(Test-Path -LiteralPath $evidence){throw "Existing copy evidence is preserved: $evidence"}
New-Item -ItemType Directory -Path $evidence | Out-Null
$log=Join-Path $evidence 'robocopy.log'
robocopy $seedPath $destinationPath /E /COPY:DAT /DCOPY:T /R:0 /W:0 /MT:8 /NFL /NDL /NJH /NJS /NP > $log
$copyExit=$LASTEXITCODE
if($copyExit -ge 8){throw "Cache arm copy failed with robocopy exit $copyExit; partial data and log were preserved"}
$verifier=Join-Path $PSScriptRoot 'verify-cache-arm.py'
& python $verifier --seed $seedPath --arm $destinationPath --output (Join-Path $evidence 'cache-manifest.json')
if($LASTEXITCODE -ne 0){throw 'Cache arm failed its complete per-file SHA-256 comparison; preserve the copied arm'}
[ordered]@{status='TESTED';robocopy_exit=$copyExit;seed=$seedPath;arm=$destinationPath;robocopy_log_sha256=(Get-FileHash -LiteralPath $log).Hash.ToLowerInvariant()} |
    ConvertTo-Json | Set-Content -LiteralPath (Join-Path $evidence 'copy-result.json') -Encoding utf8
