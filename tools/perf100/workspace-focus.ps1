param(
    [Parameter(Mandatory=$true)][string]$Source,
    [Parameter(Mandatory=$true)][string]$Output,
    [Parameter(Mandatory=$true)][string]$RuntimeAssets,
    [Parameter(Mandatory=$true)][string]$AgilityRuntime,
    [Parameter(Mandatory=$true)][string]$Target,
    [switch]$Release
)
$ErrorActionPreference='Stop'
$sourcePath=(Resolve-Path -LiteralPath $Source).Path
$outputPath=[IO.Path]::GetFullPath($Output)
$targetPath=[IO.Path]::GetFullPath($Target)
$product=Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$runner=Join-Path $product 'tools/runtime-extreme/validate.py'
$envFile=$outputPath+'-environment.json'
$derive=@((Join-Path $PSScriptRoot 'build-environment.py'),'--source',$sourcePath,
    '--target',$targetPath,'--assets',$RuntimeAssets,'--agility',$AgilityRuntime,'--output',$envFile)
if($Release){$derive+='--release'}
& python @derive
if($LASTEXITCODE -ne 0){throw 'Build identity derivation failed'}
Add-Type @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class Perf100Focus {
 public delegate bool EnumProc(IntPtr window,IntPtr data);
 [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc callback,IntPtr data);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr window,StringBuilder text,int size);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr window,out uint pid);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
 [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr window);
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window,int command);
 [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint from,uint to,bool attach);
 [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
 public static IntPtr Find() {
  IntPtr found=IntPtr.Zero;
  EnumWindows((window,data)=>{var name=new StringBuilder(256);GetClassName(window,name,256);
   if(name.ToString()=="ArgenLARP-UI-Test-Owner")found=window;return true;},IntPtr.Zero);
  return found;
 }
}
'@
$profile=if($Release){'release'}else{'debug'}
$cargo=@('cargo','test','--workspace','--locked','--no-fail-fast','-j','4')
if($Release){$cargo+='--release'}
$arguments=@($runner,'--source',$sourcePath,'--output',$outputPath,'--environment',$envFile,
    '--')+$cargo+@('--','--test-threads=1')
if($arguments | Where-Object {$_.Contains('"')}){throw 'Unexpected quote in fixed validation arguments'}
$info=New-Object Diagnostics.ProcessStartInfo
$info.FileName=(Get-Command python).Source
$info.Arguments=($arguments | ForEach-Object {'"'+$_+'"'}) -join ' '
$info.WorkingDirectory=$sourcePath
$info.UseShellExecute=$false
$info.RedirectStandardOutput=$true
$info.RedirectStandardError=$true
$process=New-Object Diagnostics.Process
$process.StartInfo=$info
if(-not $process.Start()){throw 'Workspace test process did not start'}
$stdout=$process.StandardOutput.ReadToEndAsync()
$stderr=$process.StandardError.ReadToEndAsync()
$activated=New-Object Collections.Generic.HashSet[long]
$focus=New-Object -ComObject WScript.Shell
$records=New-Object Collections.Generic.List[object]
while(-not $process.HasExited){
    $window=[Perf100Focus]::Find()
    if($window -ne [IntPtr]::Zero -and -not $activated.Contains($window.ToInt64())){
        $owner=[uint32]0
        $targetThread=[Perf100Focus]::GetWindowThreadProcessId($window,[ref]$owner)
        $image=(Get-Process -Id $owner -ErrorAction SilentlyContinue).Path
        if($image -and $image.StartsWith((Join-Path $targetPath "$profile/deps"),[StringComparison]::OrdinalIgnoreCase)){
            $focus.AppActivate([int]$owner)|Out-Null
            $foregroundPid=[uint32]0
            $foregroundThread=[Perf100Focus]::GetWindowThreadProcessId([Perf100Focus]::GetForegroundWindow(),[ref]$foregroundPid)
            $current=[Perf100Focus]::GetCurrentThreadId()
            if($foregroundThread -ne 0 -and $foregroundThread -ne $current){[Perf100Focus]::AttachThreadInput($current,$foregroundThread,$true)|Out-Null}
            if($targetThread -ne $current -and $targetThread -ne $foregroundThread){[Perf100Focus]::AttachThreadInput($current,$targetThread,$true)|Out-Null}
            try{
                [Perf100Focus]::ShowWindow($window,9)|Out-Null
                [Perf100Focus]::BringWindowToTop($window)|Out-Null
                [Perf100Focus]::SetForegroundWindow($window)|Out-Null
            }finally{
                if($targetThread -ne $current -and $targetThread -ne $foregroundThread){[Perf100Focus]::AttachThreadInput($current,$targetThread,$false)|Out-Null}
                if($foregroundThread -ne 0 -and $foregroundThread -ne $current){[Perf100Focus]::AttachThreadInput($current,$foregroundThread,$false)|Out-Null}
            }
            $success=[Perf100Focus]::GetForegroundWindow() -eq $window
            $records.Add([ordered]@{at=[DateTimeOffset]::UtcNow.ToString('o');pid=$owner;image=$image;hwnd=$window.ToInt64();activated=$success})
            if($success){[void]$activated.Add($window.ToInt64())}
        }
    }
    $null=$process.WaitForExit(25)
}
$process.WaitForExit()
[IO.File]::WriteAllText($outputPath+'-focus.json',(ConvertTo-Json -InputObject @($records.ToArray()) -Depth 5))
[IO.File]::WriteAllText($outputPath+'-stdout.log',$stdout.GetAwaiter().GetResult())
[IO.File]::WriteAllText($outputPath+'-stderr.log',$stderr.GetAwaiter().GetResult())
exit $process.ExitCode
