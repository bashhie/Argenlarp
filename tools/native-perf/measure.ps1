param(
    [Parameter(Mandatory=$true)][int]$GameProcess,
    [Parameter(Mandatory=$true)][string]$ExpectedExe,
    [Parameter(Mandatory=$true)][string]$PresentMon,
    [Parameter(Mandatory=$true)][string]$Settings,
    [Parameter(Mandatory=$true)][string]$Save,
    [Parameter(Mandatory=$true)][string]$RouteId,
    [Parameter(Mandatory=$true)][ValidateSet('interior','urban','driving','exterior-rt','long-session')][string]$Scenario,
    [Parameter(Mandatory=$true)][string]$Output,
    [string]$LaunchRecord,
    [string]$CaptureContext,
    [ValidateSet('operator-route','fixed-camera')][string]$InputPolicy='operator-route',
    [ValidateRange(0,300)][int]$WarmupSeconds=15,
    [ValidateRange(1,7200)][int]$MeasureSeconds=120
)
$ErrorActionPreference='Stop'
# Run after entering the named scene. This script never sends gameplay input,
# changes settings, changes a power plan, or edits the process environment.
$exe=(Resolve-Path -LiteralPath $ExpectedExe).Path
$presentMonExe=(Resolve-Path -LiteralPath $PresentMon).Path
$process=Get-CimInstance Win32_Process -Filter "ProcessId=$GameProcess"
if(-not $process -or $process.ExecutablePath -ne $exe){throw 'Selected PID does not belong to the expected runtime'}
$outputPath=[IO.Path]::GetFullPath($Output)
if(Test-Path -LiteralPath $outputPath){throw 'Measurement directory already exists; previous evidence is retained'}
$settingsPath=(Resolve-Path -LiteralPath $Settings).Path
$savePath=(Resolve-Path -LiteralPath $Save).Path
$launch=$null
if($LaunchRecord){
    $launch=Get-Content -Raw -LiteralPath $LaunchRecord | ConvertFrom-Json
    if($launch.pid -ne $GameProcess -or $launch.runtime -ne $exe -or
       $launch.runtime_sha256 -ne (Get-FileHash -LiteralPath $exe).Hash.ToLowerInvariant() -or
       $launch.settings_path -ne $settingsPath -or $launch.runtime_environment_sha256 -notmatch '^[a-f0-9]{64}$'){
        throw 'Launch record does not identify this runtime, settings and child environment'
    }
}
$text=[IO.File]::ReadAllText($settingsPath)
if(-not [regex]::IsMatch($text,'(?im)^\s*frame_generation\s*=\s*off\s*(?:[;#].*)?$')){
    throw 'This workload must explicitly record Frame Generation Off; settings were not changed'
}
$inherited=@(Get-ChildItem Env: | Where-Object {$_.Name -match '^(LARP_|VKD3D_|ARGENLARP_)'} | ForEach-Object {@($_.Name,$_.Value)})
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class NativePerfClock {
    [System.Runtime.InteropServices.StructLayout(System.Runtime.InteropServices.LayoutKind.Sequential)]
    public struct LastInput { public uint Size, Tick; }
    [DllImport("kernel32.dll")] public static extern bool QueryPerformanceCounter(out long value);
    [DllImport("kernel32.dll")] public static extern bool QueryPerformanceFrequency(out long value);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr window,out uint pid);
    [DllImport("user32.dll")] public static extern bool GetLastInputInfo(ref LastInput value);
    public static uint LastInputTick() {
        var input=new LastInput { Size=(uint)System.Runtime.InteropServices.Marshal.SizeOf(typeof(LastInput)) };
        return GetLastInputInfo(ref input)?input.Tick:0;
    }
}
'@
$qpc=[long]0
$frequency=[long]0
if(-not [NativePerfClock]::QueryPerformanceCounter([ref]$qpc) -or -not [NativePerfClock]::QueryPerformanceFrequency([ref]$frequency)){throw 'No QPC clock'}
New-Item -ItemType Directory -Path $outputPath | Out-Null
$record=[ordered]@{
    schema='argenlarp-workload@1'; scenario=$Scenario; route_id=$RouteId
    process_id=$GameProcess; parent_process_id=$process.ParentProcessId; process_image=$exe
    process_command_line=$process.CommandLine; runtime_sha256=(Get-FileHash -LiteralPath $exe).Hash.ToLowerInvariant()
    settings_path=$settingsPath; settings_sha256_before=(Get-FileHash -LiteralPath $settingsPath).Hash.ToLowerInvariant()
    save_sha256=(Get-FileHash -LiteralPath $savePath).Hash.ToLowerInvariant()
    presentmon_sha256=(Get-FileHash -LiteralPath $presentMonExe).Hash.ToLowerInvariant()
    scene_start_qpc=$qpc; qpc_frequency=$frequency; started_utc=[DateTimeOffset]::UtcNow.ToString('o')
    warmup_seconds=$WarmupSeconds; measure_seconds=$MeasureSeconds
    capture_slack_seconds=5
    input_policy=$InputPolicy; external_input_observed=$false; focus_lost=$false
    settings_changed_during_capture=$false; runtime_exited_during_capture=$false
    frame_generation_disabled=$true
    gameplay_observed=$false; visual_correctness_observed=$false
    observation_note='The operator must record actual gameplay and visual inspection separately; capture alone cannot certify them.'
    caller_environment=$inherited
    launch_record_sha256=if($LaunchRecord){(Get-FileHash -LiteralPath $LaunchRecord).Hash.ToLowerInvariant()}else{$null}
    runtime_environment_sha256=if($launch){$launch.runtime_environment_sha256}else{$null}
    measurement_identity=$null
}
# Query machine identity once, outside the measurement interval. Context must
# name a preserved seed inventory and a reproducible scene/camera/state.
if($CaptureContext){
    $context=Get-Content -Raw -LiteralPath $CaptureContext -Encoding utf8 | ConvertFrom-Json
    foreach($name in @('game_executable','cache_seed_manifest','cache_condition','scene_camera','simulation_state')){
        if(-not $context.$name){throw "Capture context is missing $name"}
    }
    $cpu=Get-CimInstance Win32_Processor | Select-Object Name,NumberOfCores,NumberOfLogicalProcessors
    $video=Get-CimInstance Win32_VideoController | Select-Object Name,PNPDeviceID,DriverVersion
    $os=Get-CimInstance Win32_OperatingSystem
    $record.measurement_identity=[ordered]@{
        machine=[ordered]@{cpu=@($cpu);gpu=@($video);driver=@($video | ForEach-Object {$_.DriverVersion});
            os_build=$os.Version;ram_bytes=([int64]$os.TotalVisibleMemorySize*1024)}
        game_sha256=(Get-FileHash -LiteralPath $context.game_executable).Hash.ToLowerInvariant()
        cache_seed_manifest_sha256=(Get-FileHash -LiteralPath $context.cache_seed_manifest).Hash.ToLowerInvariant()
        cache_condition=$context.cache_condition;scene_camera=$context.scene_camera;simulation_state=$context.simulation_state
    }
    $record.capture_context_sha256=(Get-FileHash -LiteralPath $CaptureContext).Hash.ToLowerInvariant()
    # Hashing large inputs cannot be charged to scene warm-up or measurement.
    [NativePerfClock]::QueryPerformanceCounter([ref]$qpc)|Out-Null
    $record.scene_start_qpc=$qpc
    $record.started_utc=[DateTimeOffset]::UtcNow.ToString('o')
}
$record | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath "$outputPath\workload.json" -Encoding utf8
$csv=Join-Path $outputPath 'presentmon.csv'
$session='ArgenLARP-'+[guid]::NewGuid().ToString('N')
$arguments=@('--process_id',"$GameProcess",'--session_name',$session,'--timed',"$($WarmupSeconds+$MeasureSeconds+5)",
    '--terminate_after_timed','--no_console_stats','--qpc_time','--write_display_metadata','--track_frame_type','--output_file',$csv)
$capture=Start-Process -FilePath $presentMonExe -ArgumentList ($arguments | ForEach-Object {'"'+$_+'"'}) -PassThru -NoNewWindow `
    -RedirectStandardOutput "$outputPath\presentmon.stdout.log" -RedirectStandardError "$outputPath\presentmon.stderr.log"
# Retain the process handle before it exits. Windows PowerShell's Start-Process
# wrapper can otherwise return a null ExitCode after a timed process has gone.
$captureHandle=$capture.Handle
$samples=New-Object Collections.Generic.List[object]
$gpuCsv=Join-Path $outputPath 'gpu.csv'
$smi=Get-Command nvidia-smi -ErrorAction SilentlyContinue
$lastInput=[NativePerfClock]::LastInputTick()
$gpuQuery='timestamp,clocks.current.graphics,clocks.current.memory,temperature.gpu,power.draw,utilization.gpu,utilization.memory,memory.used,memory.total,pcie.link.gen.current,pcie.link.width.current,clocks_event_reasons.active'
while(-not $capture.HasExited){
    $current=Get-Process -Id $GameProcess -ErrorAction SilentlyContinue
    $foreground=[uint32]0
    [NativePerfClock]::GetWindowThreadProcessId([NativePerfClock]::GetForegroundWindow(),[ref]$foreground) | Out-Null
    $input=[NativePerfClock]::LastInputTick()
    if($input -ne $lastInput){$record.external_input_observed=$true}
    if($foreground -ne $GameProcess){$record.focus_lost=$true}
    if((Get-FileHash -LiteralPath $settingsPath).Hash.ToLowerInvariant() -ne $record.settings_sha256_before){$record.settings_changed_during_capture=$true}
    if($current){
        $samples.Add([ordered]@{utc=[DateTimeOffset]::UtcNow.ToString('o');private_bytes=$current.PrivateMemorySize64;
            working_set_bytes=$current.WorkingSet64;cpu_seconds=$current.CPU;thread_count=$current.Threads.Count;
            foreground_pid=$foreground;last_input_tick=$input})
    }else{$record.runtime_exited_during_capture=$true}
    if($smi){& $smi.Source "--query-gpu=$gpuQuery" --format=csv,noheader,nounits 2>> "$outputPath\gpu-errors.log" | Add-Content -LiteralPath $gpuCsv}
    # Bounded native wait permits cancellation and does not block agent communication.
    $null=$capture.WaitForExit(1000)
}
$capture.WaitForExit()
$capture.Refresh()
$captureExit=$capture.ExitCode
if($null -eq $captureExit){throw 'PresentMon exit status was unavailable; retain this attempt and use a new run directory'}
$record.presentmon_exit_code=$captureExit
$record.runtime_sha256_after=(Get-FileHash -LiteralPath $exe).Hash.ToLowerInvariant()
$record.save_sha256_after=(Get-FileHash -LiteralPath $savePath).Hash.ToLowerInvariant()
$record.settings_sha256_after=(Get-FileHash -LiteralPath $settingsPath).Hash.ToLowerInvariant()
$record.finished_utc=[DateTimeOffset]::UtcNow.ToString('o')
$record.settings_unchanged=($record.settings_sha256_before -eq $record.settings_sha256_after)
$record | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath "$outputPath\workload.json" -Encoding utf8
$samples | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath "$outputPath\process-memory.json" -Encoding utf8
if(-not $record.settings_unchanged){throw 'Settings changed; this measurement is invalid'}
if($record.settings_changed_during_capture){throw 'Settings changed during capture, even if later restored; measurement is invalid'}
if($record.runtime_exited_during_capture){throw 'Runtime exited during capture; measurement is invalid'}
if($record.focus_lost){throw 'Runtime lost foreground focus; measurement is invalid'}
if($InputPolicy -eq 'fixed-camera' -and $record.external_input_observed){throw 'Input occurred in a fixed-camera capture; measurement is invalid'}
if($captureExit -ne 0){throw "PresentMon returned $captureExit; capture is incomplete"}
Write-Output "$outputPath\workload.json"
