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
$log=Join-Path $evidence 'copy.log'
$verifier=Join-Path $PSScriptRoot 'resume-cache-arm.py'
$verification=Join-Path $evidence 'verification'
& python -u $verifier --seed $seedPath --arm $destinationPath --evidence $verification --workers 4 2>&1 |
    Tee-Object -LiteralPath $log
$copyExit=$LASTEXITCODE
if($copyExit -ne 0){throw "Cache arm reconciliation failed with exit $copyExit; partial data and full diagnostics were preserved"}
$result=Get-Content -Raw -LiteralPath (Join-Path $verification 'result.json') -Encoding utf8 | ConvertFrom-Json
if($result.status -ne 'TESTED' -or $result.failed -ne 0 -or $result.source_changed_entries -ne 0 -or
   $result.destination_missing_or_extra -ne 0 -or $result.final_identity_mismatches -ne 0){
    throw 'Cache reconciliation did not satisfy every integrity gate'
}
[ordered]@{status='TESTED';seed=$seedPath;arm=$destinationPath;files=$result.files;
    cache_manifest=(Join-Path $verification 'files.jsonl');
    cache_manifest_sha256=$result.files_manifest_sha256;
    reconciliation_sha256=(Get-FileHash -LiteralPath (Join-Path $verification 'result.json')).Hash.ToLowerInvariant();
    log_sha256=(Get-FileHash -LiteralPath $log).Hash.ToLowerInvariant()} |
    ConvertTo-Json | Set-Content -LiteralPath (Join-Path $evidence 'copy-result.json') -Encoding utf8
