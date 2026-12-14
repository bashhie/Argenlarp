param(
    [Parameter(Mandatory=$true)][string]$RuntimeDirectory,
    [Parameter(Mandatory=$true)][string]$TargetDirectory,
    [Parameter(Mandatory=$true)][string]$OutputRecord,
    [switch]$PublicPaths
)
$ErrorActionPreference='Stop'
$product=Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
. (Join-Path $product 'tools/windows-paths.ps1')
Assert-ArgenLARPBuildEnvironment
$launcher=Join-Path $product 'launcher'
$runtime=Resolve-ArgenLARPPath $RuntimeDirectory $product -Existing
$manifestPath=Join-Path $runtime 'runtime-manifest.json'
$manifest=Get-Content -Raw -LiteralPath $manifestPath -Encoding utf8 | ConvertFrom-Json
if($manifest.runtime_provider -ne 'vodka' -or $manifest.runtime_version -ne '0.7.0' -or
   $manifest.runtime_commit -ne 'ad61e45734ef790fe2de3f16e425eb566e48fc2d' -or
   $manifest.runtime_executable -ne 'argenlarp.exe' -or $manifest.origin -ne 'derived-source-build' -or
   -not $manifest.f10_integration -or $manifest.target_architecture -ne 'x86_64-pc-windows-msvc'){
    throw 'Runtime manifest does not match the launcher source contract'
}
$runtimeExe=Join-Path $runtime 'argenlarp.exe'
if((Get-FileHash -LiteralPath $runtimeExe).Hash.ToLowerInvariant() -ne $manifest.runtime_sha256.ToLowerInvariant()){
    throw 'Runtime executable differs from its manifest'
}
if($manifest.cli_version -ne 'argenlarp 3.0.0-rc.1+vodka.0.7.0'){
    throw 'Runtime CLI identity does not match the ArgenLARP launcher contract'
}
foreach($member in $manifest.dependency_manifest){
    $file=Join-Path $runtime $member.path
    if(-not (Test-Path -LiteralPath $file -PathType Leaf)){
        if($member.required){throw "Required runtime dependency is missing: $($member.path)"}
        continue
    }
    $info=Get-Item -LiteralPath $file
    if($info.Length -ne $member.bytes -or (Get-FileHash -LiteralPath $file).Hash.ToLowerInvariant() -ne $member.sha256.ToLowerInvariant()){
        throw "Runtime dependency differs from the manifest: $($member.path)"
    }
}
$status=& git -C $product status --porcelain=v1 --untracked-files=all
if($status){throw 'Commit the launcher source and build helper before producing the matched launcher'}
$commit=(& git -C $product rev-parse HEAD).Trim()
$tree=(& git -C $product rev-parse 'HEAD^{tree}').Trim()
$previous=@{}
foreach($key in @('CARGO_TARGET_DIR','ARGENLARP_VODKA_SHA256','ARGENLARP_VODKA_MANIFEST_SHA256','ARGENLARP_RUNTIME_SOURCE_COMMIT','ARGENLARP_RUNTIME_SOURCE_TREE','CARGO_ENCODED_RUSTFLAGS','RUSTFLAGS','CL','CFLAGS')){
    $previous[$key]=[Environment]::GetEnvironmentVariable($key,'Process')
}
$target=Resolve-ArgenLARPPath $TargetDirectory $product
$record=Resolve-ArgenLARPPath $OutputRecord $product
if(Test-Path -LiteralPath $record){throw "Preserve existing build record and choose a new output: $record"}
if($record.StartsWith($product+[IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase)){
    throw 'Build evidence must remain outside the product source tree'
}
[IO.Directory]::CreateDirectory((Split-Path -Parent $record))|Out-Null
$manifestHash=(Get-FileHash -LiteralPath $manifestPath).Hash.ToLowerInvariant()
foreach($pair in @{
    CARGO_TARGET_DIR=$target
    ARGENLARP_VODKA_SHA256=$manifest.runtime_sha256
    ARGENLARP_VODKA_MANIFEST_SHA256=$manifestHash
    ARGENLARP_RUNTIME_SOURCE_COMMIT=$manifest.source_commit
    ARGENLARP_RUNTIME_SOURCE_TREE=$manifest.source_tree
}.GetEnumerator()){
    [Environment]::SetEnvironmentVariable($pair.Key,$pair.Value,'Process')
}
$started=[DateTimeOffset]::UtcNow.ToString('o')
if($PublicPaths){
    $profileRoot=[Environment]::GetFolderPath('UserProfile')
    $flags=@()
    foreach($mapping in @(@($profileRoot,'/builder'),@($product,'/source/product'),@($target,'/build/launcher'))){
        $flags+='--remap-path-prefix='+$mapping[0]+'='+$mapping[1]
        $flags+='--remap-path-prefix='+$mapping[0].Replace('\','/')+'='+$mapping[1]
    }
    $flags+='-Clink-arg=/PDBALTPATH:%_PDB%'
    $env:RUSTFLAGS=$null
    $env:CARGO_ENCODED_RUSTFLAGS=$flags -join [char]31
    $env:CL=($env:CL+' /experimental:deterministic /pathmap:"'+$profileRoot+'=/builder" /pathmap:"'+$target+'=/build/launcher"').Trim()
    $env:CFLAGS=($env:CFLAGS+' /experimental:deterministic /d1trimfile:"'+$profileRoot+'\"').Trim()
}
Push-Location -LiteralPath $launcher
try{
    $ErrorActionPreference='Continue'
    & pnpm assets
    $assetsExit=$LASTEXITCODE
    if($assetsExit -ne 0){throw "Launcher asset build failed with exit $assetsExit"}
    & node 'node_modules/@tauri-apps/cli/tauri.js' build --no-bundle '--' --locked
    $buildExit=$LASTEXITCODE
}finally{
    Pop-Location
    foreach($key in $previous.Keys){[Environment]::SetEnvironmentVariable($key,$previous[$key],'Process')}
    $ErrorActionPreference='Stop'
}
if($buildExit -ne 0){throw "Matched ArgenLARP launcher build failed with exit $buildExit"}
if((& git -C $product rev-parse HEAD).Trim() -ne $commit -or (& git -C $product status --porcelain=v1 --untracked-files=all)){
    throw 'Launcher source changed during build; preserve the result without attributing it to this commit'
}
$exe=Join-Path $target 'release/argenlarp-launcher.exe'
if(-not (Test-Path -LiteralPath $exe -PathType Leaf)){throw 'Tauri did not produce argenlarp-launcher.exe'}
$buildId=[ordered]@{status='TESTED';launcher='argenlarp-launcher.exe';launcher_sha256=(Get-FileHash -LiteralPath $exe).Hash.ToLowerInvariant();launcher_source_commit=$commit;launcher_source_tree=$tree;runtime_source_commit=$manifest.source_commit;runtime_source_tree=$manifest.source_tree;runtime_sha256=$manifest.runtime_sha256;runtime_manifest_sha256=$manifestHash;target=$target;public_paths=[bool]$PublicPaths;bundle_created=$false;started_utc=$started;finished_utc=[DateTimeOffset]::UtcNow.ToString('o')}
$buildId|ConvertTo-Json|Set-Content -LiteralPath $record -Encoding utf8
Write-Output ($buildId|ConvertTo-Json -Compress)
