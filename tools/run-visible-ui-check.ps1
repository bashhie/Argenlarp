param(
    [Parameter(Mandatory=$true)][string]$Runtime,
    [Parameter(Mandatory=$true)][string]$GameDir,
    [Parameter(Mandatory=$true)][string]$DataSeed,
    [Parameter(Mandatory=$true)][string]$CacheSeed,
    [Parameter(Mandatory=$true)][string]$Output
)
$ErrorActionPreference='Stop'
if(Test-Path -LiteralPath $Output){throw 'Use a new isolated gameplay directory'}
$manifest=Get-Content -Raw -LiteralPath (Join-Path $Runtime 'runtime-manifest.json')|ConvertFrom-Json
$exe=Join-Path $Runtime 'argenlarp.exe'
if((Get-FileHash -LiteralPath $exe).Hash.ToLowerInvariant() -ne $manifest.runtime_sha256){throw 'Runtime hash differs from manifest'}
New-Item -ItemType Directory -Path $Output|Out-Null
$data=Join-Path $Output 'isolated data'
$cache=Join-Path $Output 'isolated cache'
Copy-Item -LiteralPath $DataSeed -Destination $data -Recurse
Copy-Item -LiteralPath $CacheSeed -Destination $cache -Recurse
$settings=Join-Path $data '7952987A/settings.ini'
if(-not (Test-Path -LiteralPath $settings)){throw 'Expected isolated settings seed is missing'}
$text=Get-Content -Raw -LiteralPath $settings
$text=[regex]::Replace($text,'(?m)^frame_generation\s*=.*$','frame_generation = off')
$text=[regex]::Replace($text,'(?m)^frame_generator\s*=.*$','frame_generator = fsr')
$text=[regex]::Replace($text,'(?m)^upscaler\s*=.*$','upscaler = fsr')
$text=[regex]::Replace($text,'(?m)^hdr\s*=.*$','hdr = off')
[IO.File]::WriteAllText($settings,$text,[Text.UTF8Encoding]::new($false))
if($text -notmatch '(?m)^frame_generation\s*=\s*off\s*$'){throw 'The isolated settings must explicitly disable frame generation'}
$vars=@{
    LARP_GAME_DIR=$GameDir;LARP_DATA_DIR=$data;LARP_CACHE_DIR=$cache;
    LARP_DISPLAY_MODE='windowed';LARP_FSR_PATH=(Join-Path $Runtime 'fsr');
    LARP_LAZY_PIPELINES='1';LARP_LOG='info';LARP_MNK='1';
    LARP_MNK_BINDINGS=(Join-Path $data 'bindings.ini');LARP_NO_MODS='1';
    LARP_RESOLUTION='1280x720';LARP_SHADER_REPLACE=(Join-Path $Runtime 'shader-replace');
    LARP_SKIP_INTRO='1';NO_COLOR='1'
}
$previous=@{}
foreach($key in $vars.Keys){$previous[$key]=[Environment]::GetEnvironmentVariable($key,'Process');[Environment]::SetEnvironmentVariable($key,$vars[$key],'Process')}
try {
    $arguments=@('run',('"{0}"' -f (Join-Path $GameDir 'game_scarlett_master.exe')),'--execute','--console','series-s')
    $game=Start-Process -FilePath $exe -ArgumentList $arguments -WorkingDirectory $Runtime -RedirectStandardOutput (Join-Path $Output 'stdout.log') -RedirectStandardError (Join-Path $Output 'stderr.log') -PassThru
    [ordered]@{pid=$game.Id;executable=$exe;sha256=$manifest.runtime_sha256;integration_patch_sha256=$manifest.integration_patch_sha256;arguments=$arguments;environment=$vars;dataSeed=$DataSeed;cacheSeed=$CacheSeed;cacheState='Existing cache copied from retained VODKA v0.5.4 integration';frameGeneration='off, checked in isolated seed';startedUtc=[DateTimeOffset]::UtcNow.ToString('o')}|ConvertTo-Json -Depth 5|Set-Content -LiteralPath (Join-Path $Output 'launch.json') -Encoding utf8
    Write-Output "Runtime PID $($game.Id)"
}finally{foreach($key in $previous.Keys){[Environment]::SetEnvironmentVariable($key,$previous[$key],'Process')}}
