param(
    [Parameter(Mandatory=$true)][int]$GameProcess,
    [Parameter(Mandatory=$true)][string]$ExpectedExe,
    [Parameter(Mandatory=$true)][string]$ExpectedSha256,
    [Parameter(Mandatory=$true)][string]$Label,
    [Parameter(Mandatory=$true)][string]$Output,
    [ValidateRange(1,300)][int]$Seconds=20
)
$ErrorActionPreference='Stop'
if(Test-Path -LiteralPath $Output){throw 'Use a new evidence file.'}
$process=Get-Process -Id $GameProcess
if([IO.Path]::GetFullPath($process.Path) -ne [IO.Path]::GetFullPath($ExpectedExe)){throw 'Process image mismatch.'}
if((Get-FileHash -LiteralPath $ExpectedExe).Hash -ne $ExpectedSha256){throw 'Process binary hash mismatch.'}
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class NativeUiCounters {
 public delegate bool EnumProc(IntPtr window,IntPtr value);
 [DllImport("user32.dll")] public static extern uint GetGuiResources(IntPtr process,uint flags);
 [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc callback,IntPtr value);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr window,out uint pid);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 public static int[] Windows(uint target){int all=0,visible=0;EnumWindows((w,v)=>{uint pid;GetWindowThreadProcessId(w,out pid);if(pid==target){all++;if(IsWindowVisible(w))visible++;}return true;},IntPtr.Zero);return new[]{all,visible};}
}
'@
$watch=[Diagnostics.Stopwatch]::StartNew()
$previousCpu=$process.TotalProcessorTime.TotalMilliseconds
$previousAt=0.0
$processorCount=[Environment]::ProcessorCount
$header=[ordered]@{kind='identity';at=[DateTimeOffset]::UtcNow.ToString('o');pid=$GameProcess;image=$process.Path;sha256=$ExpectedSha256.ToLowerInvariant();label=$Label;logicalProcessors=$processorCount;frameGeneration='must be independently verified disabled';method='external 250 ms Windows process/resource queries; no frame hooks or injection'}
$stream=[IO.StreamWriter]::new([IO.File]::Open($Output,[IO.FileMode]::CreateNew))
try {
 $stream.WriteLine(($header|ConvertTo-Json -Compress))
 while($watch.Elapsed.TotalSeconds -lt $Seconds){
  $process.Refresh()
  if($process.HasExited){$stream.WriteLine(([ordered]@{kind='exit';elapsedMs=$watch.Elapsed.TotalMilliseconds;exitCode=$process.ExitCode}|ConvertTo-Json -Compress));break}
  $at=$watch.Elapsed.TotalMilliseconds
  $cpu=$process.TotalProcessorTime.TotalMilliseconds
  $wall=$at-$previousAt
  $windows=[NativeUiCounters]::Windows($GameProcess)
  $foregroundPid=[uint32]0
  [NativeUiCounters]::GetWindowThreadProcessId([NativeUiCounters]::GetForegroundWindow(),[ref]$foregroundPid)|Out-Null
  $sample=[ordered]@{kind='sample';elapsedMs=$at;cpuPercent=if($wall -gt 0){100*($cpu-$previousCpu)/$wall/$processorCount}else{$null};workingSetBytes=$process.WorkingSet64;privateBytes=$process.PrivateMemorySize64;gdiObjects=[NativeUiCounters]::GetGuiResources($process.Handle,0);userObjects=[NativeUiCounters]::GetGuiResources($process.Handle,1);handles=$process.HandleCount;threads=$process.Threads.Count;windows=$windows[0];visibleWindows=$windows[1];foregroundPid=$foregroundPid}
  $stream.WriteLine(($sample|ConvertTo-Json -Compress))
  $stream.Flush()
  $previousAt=$at
  $previousCpu=$cpu
  Start-Sleep -Milliseconds 250
 }
} finally {$stream.Dispose();$process.Dispose()}
