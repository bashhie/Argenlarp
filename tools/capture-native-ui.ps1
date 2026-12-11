param(
    [Parameter(Mandatory=$true)][int]$GameProcess,
    [Parameter(Mandatory=$true)][string]$ExpectedExe,
    [Parameter(Mandatory=$true)][string]$Output,
    [ValidateSet('None','F9','F10','Enter','Escape','Right','End','E')][string]$Key='None',
    [ValidateRange(1,60)][int]$Seconds=2,
    [ValidateRange(1,60)][int]$Fps=30
)
$ErrorActionPreference='Stop'
$process=Get-Process -Id $GameProcess
if($process.Path -ne $ExpectedExe){throw 'Capture process identity mismatch'}
if(Test-Path -LiteralPath $Output){throw 'Use a new capture directory'}
New-Item -ItemType Directory -Path $Output | Out-Null
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class NativeCapture {
 public delegate bool EnumProc(IntPtr w,IntPtr p);
 [StructLayout(LayoutKind.Sequential)] public struct Rect {public int Left,Top,Right,Bottom;}
 [StructLayout(LayoutKind.Sequential)] public struct Point {public int X,Y;}
 [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f,IntPtr p);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr w,out uint pid);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr w);
 [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr w,out Rect r);
 [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr w,ref Point p);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr w,StringBuilder s,int n);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern void keybd_event(byte key,byte scan,uint flags,UIntPtr extra);
 [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint key,uint type);
 [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
 public static IntPtr Find(uint pid) { IntPtr found=IntPtr.Zero;long largest=0;EnumWindows((w,p)=>{uint id;GetWindowThreadProcessId(w,out id);Rect r;var c=new StringBuilder(256);GetClassName(w,c,256);if(id==pid&&IsWindowVisible(w)&&c.ToString()!="ArgenLARP-F10-Companion"&&GetClientRect(w,out r)&&(long)r.Right*r.Bottom>largest){found=w;largest=(long)r.Right*r.Bottom;}return true;},IntPtr.Zero);return found; }
}
'@
[NativeCapture]::SetProcessDPIAware()|Out-Null
$window=[NativeCapture]::Find($GameProcess)
if($window -eq [IntPtr]::Zero -or [NativeCapture]::GetForegroundWindow() -ne $window){throw 'Focus the owned runtime before recording'}
$rect=New-Object NativeCapture+Rect
$point=New-Object NativeCapture+Point
[NativeCapture]::GetClientRect($window,[ref]$rect)|Out-Null
[NativeCapture]::ClientToScreen($window,[ref]$point)|Out-Null
$bitmap=New-Object Drawing.Bitmap $rect.Right,$rect.Bottom
$graphics=[Drawing.Graphics]::FromImage($bitmap)
$keys=@{F9=0x78;F10=0x79;Enter=0x0D;Escape=0x1B;Right=0x27;End=0x23;E=0x45}
$code=if($Key -eq 'None'){0}else{$keys[$Key]}
$watch=[Diagnostics.Stopwatch]::StartNew()
$released=$true
$records=New-Object System.Collections.Generic.List[object]
try {
 for($n=0;$n -lt $Seconds*$Fps;$n++) {
  if([NativeCapture]::GetForegroundWindow() -ne $window){throw 'Focus changed during capture'}
  if($n -eq 2 -and $code -ne 0){[NativeCapture]::keybd_event($code,[byte][NativeCapture]::MapVirtualKey($code,0),0,[UIntPtr]::Zero);$released=$false}
  if($n -eq 5 -and -not $released){[NativeCapture]::keybd_event($code,[byte][NativeCapture]::MapVirtualKey($code,0),2,[UIntPtr]::Zero);$released=$true}
  $graphics.CopyFromScreen($point.X,$point.Y,0,0,$bitmap.Size)
  $file=Join-Path $Output ('frame-{0:d4}.png' -f $n)
  $bitmap.Save($file,[Drawing.Imaging.ImageFormat]::Png)
  $records.Add([ordered]@{frame=$n;elapsedMs=$watch.Elapsed.TotalMilliseconds;path=$file})
  $remaining=($n+1)*1000.0/$Fps-$watch.Elapsed.TotalMilliseconds
  if($remaining -gt 0){Start-Sleep -Milliseconds ([int]$remaining)}
 }
}finally{
 if(-not $released){[NativeCapture]::keybd_event($code,[byte][NativeCapture]::MapVirtualKey($code,0),2,[UIntPtr]::Zero)}
 $graphics.Dispose();$bitmap.Dispose()
 [ordered]@{method='Actual owned runtime window screen capture; no image composition';pid=$GameProcess;image=$ExpectedExe;sha256=(Get-FileHash -LiteralPath $ExpectedExe).Hash.ToLowerInvariant();key=$Key;requestedFps=$Fps;width=$rect.Right;height=$rect.Bottom;frames=$records}|ConvertTo-Json -Depth 5|Set-Content -LiteralPath (Join-Path $Output 'capture.json') -Encoding utf8
}
Write-Output $Output
