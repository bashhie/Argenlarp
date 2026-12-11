param(
    [Parameter(Mandatory=$true)][string]$Preview,
    [Parameter(Mandatory=$true)][string]$Runtime,
    [Parameter(Mandatory=$true)][string]$ExpectedSha256,
    [Parameter(Mandatory=$true)][string]$DataTemplate,
    [Parameter(Mandatory=$true)][string]$SettingsRelativePath,
    [Parameter(Mandatory=$true)][string]$Output,
    [switch]$EngineCapture,
    [switch]$GpuTimestamps
)
$ErrorActionPreference='Stop'
if($GpuTimestamps -and -not $EngineCapture){throw 'GPU queries require an engine capture'}
$exe=(Resolve-Path -LiteralPath $Runtime).Path
if((Get-FileHash -LiteralPath $exe).Hash -ne $ExpectedSha256){throw 'Runtime identity differs from the reviewed build'}
$template=(Resolve-Path -LiteralPath $DataTemplate).Path
$outputPath=[IO.Path]::GetFullPath($Output)
if(Test-Path -LiteralPath $outputPath){throw 'Use a new launch directory; earlier evidence is retained'}
if($outputPath.StartsWith($template+[IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase)){
    throw 'Launch output must be outside the immutable data template'
}
$settings=Join-Path $template $SettingsRelativePath
if(-not (Test-Path -LiteralPath $settings -PathType Leaf)){throw 'Template settings were not found'}
if(-not [regex]::IsMatch([IO.File]::ReadAllText($settings),'(?im)^\s*frame_generation\s*=\s*off\s*$')){
    throw 'Template must already have Frame Generation off; this script does not change settings'
}
$previewRecord=Get-Content -Raw -LiteralPath $Preview | ConvertFrom-Json
New-Item -ItemType Directory -Path $outputPath | Out-Null
$data=Join-Path $outputPath 'data'
Copy-Item -LiteralPath $template -Destination $data -Recurse
$hashes=@(Get-ChildItem -LiteralPath $data -Recurse -File | ForEach-Object {
    [ordered]@{relative_path=$_.FullName.Substring($data.Length+1);bytes=$_.Length;sha256=(Get-FileHash -LiteralPath $_.FullName).Hash.ToLowerInvariant()}
})
$hashes | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $outputPath 'data-before.json') -Encoding utf8
$info=New-Object Diagnostics.ProcessStartInfo
$info.FileName=$exe
$info.WorkingDirectory=Split-Path -Parent $exe
$info.UseShellExecute=$false
$info.RedirectStandardOutput=$true
$info.RedirectStandardError=$true
$arguments=@($previewRecord.arguments)
$extra=@()
if($EngineCapture){$extra+=@('--performance-output',(Join-Path $outputPath 'engine'))}
if($GpuTimestamps){$extra+='--performance-gpu'}
$separator=[Array]::IndexOf($arguments,'--')
if($separator -ge 0){
    $leading=@($arguments | Select-Object -First $separator)
    $trailing=@($arguments | Select-Object -Skip $separator)
    $arguments=@($leading)+$extra+@($trailing)
}else{$arguments+=$extra}
$info.Arguments=($arguments | ForEach-Object {if($_.Contains('"')){throw 'Unsupported embedded quote in launch argument'}; '"'+$_+'"'}) -join ' '
foreach($entry in $previewRecord.environment){$info.EnvironmentVariables[$entry[0]]=$entry[1]}
# Data isolation replaces only the existing data/bindings paths. The preview's
# cache, renderer, quality, pacing and other environment entries remain intact.
$info.EnvironmentVariables['LARP_DATA_DIR']=$data
$info.EnvironmentVariables['LARP_MNK_BINDINGS']=Join-Path $data 'bindings.ini'
# Bind measurements to the actual child's runtime switches, including inherited
# entries absent from the launch preview. Only paths this script isolates are
# normalized when comparing runs; every rendering/scheduling switch stays exact.
$runtimeEnvironment=@($info.EnvironmentVariables.Keys | Where-Object {$_ -match '^(LARP_|VKD3D_|ARGENLARP_)'} | Sort-Object | ForEach-Object {
    $name=$_.ToUpperInvariant()
    $value=$info.EnvironmentVariables[$_]
    if($name -eq 'LARP_DATA_DIR'){$value='<isolated-data>'}
    if($name -eq 'LARP_MNK_BINDINGS'){$value='<isolated-bindings>'}
    [ordered]@{name=$name;value=$value}
})
$environmentBytes=[Text.Encoding]::UTF8.GetBytes((ConvertTo-Json -InputObject $runtimeEnvironment -Depth 4 -Compress))
$environmentHasher=[Security.Cryptography.SHA256]::Create()
try{$environmentHash=([BitConverter]::ToString($environmentHasher.ComputeHash($environmentBytes))).Replace('-','').ToLowerInvariant()}
finally{$environmentHasher.Dispose()}
$process=New-Object Diagnostics.Process
$process.StartInfo=$info
$started=[DateTimeOffset]::UtcNow.ToString('o')
if(-not $process.Start()){throw 'Runtime did not start'}
$stdout=$process.StandardOutput.ReadToEndAsync()
$stderr=$process.StandardError.ReadToEndAsync()
$record=[ordered]@{
    schema='argenlarp-experimental-launch@1';status='PARTIALLY IMPLEMENTED'
    pid=$process.Id;runtime=$exe;runtime_sha256=$ExpectedSha256.ToLowerInvariant()
    argv=$arguments;preview_sha256=(Get-FileHash -LiteralPath $Preview).Hash.ToLowerInvariant()
    settings_path=(Join-Path $data $SettingsRelativePath)
    settings_sha256_before=(Get-FileHash -LiteralPath (Join-Path $data $SettingsRelativePath)).Hash.ToLowerInvariant()
    runtime_environment_sha256=$environmentHash
    runtime_environment_identity=$runtimeEnvironment
    engine_capture=[bool]$EngineCapture;gpu_timestamps=[bool]$GpuTimestamps
    launch_mode='verified production launcher preview replay; independent launcher certification is required'
    started_utc=$started
}
$record | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $outputPath 'process.json') -Encoding utf8
$process.WaitForExit()
[IO.File]::WriteAllText((Join-Path $outputPath 'stdout.log'),$stdout.GetAwaiter().GetResult())
[IO.File]::WriteAllText((Join-Path $outputPath 'stderr.log'),$stderr.GetAwaiter().GetResult())
$record.exit_code=$process.ExitCode
$record.finished_utc=[DateTimeOffset]::UtcNow.ToString('o')
$record.settings_sha256_after=(Get-FileHash -LiteralPath (Join-Path $data $SettingsRelativePath)).Hash.ToLowerInvariant()
$record | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $outputPath 'process.json') -Encoding utf8
exit $process.ExitCode
