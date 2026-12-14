param(
    [Parameter(Mandatory=$true)][int]$GameProcess,
    [Parameter(Mandatory=$true)][string]$ExpectedExe,
    [ValidateSet('capture','keys','minimize','restore','close','resize','click','alt-tab')][string]$Action='capture',
    [Parameter(Mandatory=$true)][string]$Output,
    [string[]]$Keys=@(),
    [ValidateRange(20,10000)][int]$HoldMs=150,
    [int]$MouseX=0,
    [int]$MouseY=0,
    [int]$Width=1280,
    [int]$Height=760
)
$ErrorActionPreference='Stop'
$outputPath=[IO.Path]::GetFullPath($Output)
if(Test-Path -LiteralPath $outputPath){throw 'Capture evidence already exists; choose another output'}
if(Test-Path -LiteralPath ($outputPath+'.jsonl')){throw 'Capture metadata already exists; choose another output'}
$game=Get-Process -Id $GameProcess
if($game.Path -ne $ExpectedExe){throw 'PID no longer belongs to the selected test executable.'}
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class V2GameWindow {
 public delegate bool EnumProc(IntPtr window, IntPtr value);
 [StructLayout(LayoutKind.Sequential)] public struct Rect {public int Left,Top,Right,Bottom;}
 [StructLayout(LayoutKind.Sequential)] public struct Point {public int X,Y;}
 [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc callback,IntPtr value);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr window,out uint pid);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
 [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr window);
 [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr window,out Rect rect);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window,out Rect rect);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr window,System.Text.StringBuilder value,int count);
 [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr window,ref Point point);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
 [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr window);
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window,int command);
 [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr window,int x,int y,int width,int height,bool repaint);
 [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
 [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
 [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint from,uint to,bool attach);
 [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
 [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint key,uint kind);
 [DllImport("user32.dll")] public static extern void keybd_event(byte key,byte scan,uint flags,UIntPtr extra);
 [DllImport("user32.dll")] public static extern void mouse_event(uint flags,int dx,int dy,uint buttons,UIntPtr extra);
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr window,uint message,IntPtr wParam,IntPtr lParam);
 public static IntPtr Find(uint target) {
   IntPtr found=IntPtr.Zero,fallback=IntPtr.Zero; long largest=0;
   EnumWindows((w,v)=>{uint pid;Rect r;GetWindowThreadProcessId(w,out pid);var name=new System.Text.StringBuilder(256);GetClassName(w,name,256);
    if(pid==target && name.ToString()!="ArgenLARP-F10-Companion" && IsWindowVisible(w)){if(IsIconic(w))fallback=w; if(GetClientRect(w,out r) && r.Right>=640 && r.Bottom>=360 && (long)r.Right*r.Bottom>largest){found=w;largest=(long)r.Right*r.Bottom;}}return true;},IntPtr.Zero);
   return found!=IntPtr.Zero?found:fallback;
 }
}
'@
[V2GameWindow]::SetProcessDPIAware()|Out-Null
$window=[V2GameWindow]::Find($GameProcess)
if($window -eq [IntPtr]::Zero){throw 'No visible owned game window.'}
if($Action -eq 'close'){
 [V2GameWindow]::PostMessage($window,0x10,[IntPtr]::Zero,[IntPtr]::Zero)|Out-Null
 Write-Output 'Requested WM_CLOSE; no process termination was sent.'
 exit 0
}
if($Action -eq 'minimize'){
 [V2GameWindow]::ShowWindow($window,6)|Out-Null
 Write-Output 'Minimized the owned test window.'
 exit 0
}
$focus=New-Object -ComObject WScript.Shell
$focus.AppActivate($GameProcess)|Out-Null
$foregroundPid=[uint32]0
$foregroundThread=[V2GameWindow]::GetWindowThreadProcessId([V2GameWindow]::GetForegroundWindow(),[ref]$foregroundPid)
$ownThread=[V2GameWindow]::GetCurrentThreadId()
$targetPid=[uint32]0
$targetThread=[V2GameWindow]::GetWindowThreadProcessId($window,[ref]$targetPid)
if($foregroundThread -ne $ownThread){[V2GameWindow]::AttachThreadInput($ownThread,$foregroundThread,$true)|Out-Null}
if($targetThread -ne $ownThread -and $targetThread -ne $foregroundThread){[V2GameWindow]::AttachThreadInput($ownThread,$targetThread,$true)|Out-Null}
try{
 [V2GameWindow]::ShowWindow($window,9)|Out-Null
 [V2GameWindow]::BringWindowToTop($window)|Out-Null
 [V2GameWindow]::SetForegroundWindow($window)|Out-Null
}finally{
 if($targetThread -ne $ownThread -and $targetThread -ne $foregroundThread){[V2GameWindow]::AttachThreadInput($ownThread,$targetThread,$false)|Out-Null}
 if($foregroundThread -ne $ownThread){[V2GameWindow]::AttachThreadInput($ownThread,$foregroundThread,$false)|Out-Null}
}
Start-Sleep -Milliseconds 400
if([V2GameWindow]::GetForegroundWindow() -ne $window){throw 'Target did not gain focus; no input/capture sent.'}
if($Action -eq 'resize'){
 [V2GameWindow]::MoveWindow($window,80,80,$Width,$Height,$true)|Out-Null
 Start-Sleep -Milliseconds 500
}
if($Action -eq 'click'){
 $origin=New-Object V2GameWindow+Point
 [V2GameWindow]::ClientToScreen($window,[ref]$origin)|Out-Null
 [V2GameWindow]::SetCursorPos($origin.X+$MouseX,$origin.Y+$MouseY)|Out-Null
 [V2GameWindow]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
 try{Start-Sleep -Milliseconds $HoldMs}finally{[V2GameWindow]::mouse_event(4,0,0,0,[UIntPtr]::Zero)}
}
if($Action -eq 'alt-tab'){
 [V2GameWindow]::keybd_event(0x12,0,0,[UIntPtr]::Zero)
 [V2GameWindow]::keybd_event(0x09,0,0,[UIntPtr]::Zero)
 [V2GameWindow]::keybd_event(0x09,0,2,[UIntPtr]::Zero)
 [V2GameWindow]::keybd_event(0x12,0,2,[UIntPtr]::Zero)
 Start-Sleep -Milliseconds 400
 Write-Output ([pscustomobject]@{pid=$GameProcess;action=$Action;targetLostFocus=([V2GameWindow]::GetForegroundWindow() -ne $window)}|ConvertTo-Json -Compress)
 exit 0
}
$codes=@{Enter=0x0D;Escape=0x1B;Up=0x26;Down=0x28;Left=0x25;Right=0x27;Space=0x20;F5=0x74;F6=0x75;F9=0x78;F10=0x79;Home=0x24;End=0x23;Q=0x51;R=0x52;E=0x45;F=0x46;W=0x57;A=0x41;D=0x44;S=0x53;Shift=0x10;Tab=0x09}
foreach($key in $Keys){
 if(-not $codes.ContainsKey($key)){throw "Unsupported test key $key"}
 if([V2GameWindow]::GetForegroundWindow() -ne $window){throw 'Focus changed; no further input sent.'}
 $scan=[byte][V2GameWindow]::MapVirtualKey($codes[$key],0)
 $flags=if($key -in @('Up','Down','Left','Right')){[uint32]1}else{[uint32]0}
 [V2GameWindow]::keybd_event([byte]$codes[$key],$scan,$flags,[UIntPtr]::Zero)
 try {Start-Sleep -Milliseconds $HoldMs}
 finally {[V2GameWindow]::keybd_event([byte]$codes[$key],$scan,($flags -bor 2),[UIntPtr]::Zero)}
 Start-Sleep -Milliseconds 250
}
if($Action -ne 'click' -and ($MouseX -ne 0 -or $MouseY -ne 0)){[V2GameWindow]::mouse_event(1,$MouseX,$MouseY,0,[UIntPtr]::Zero)}
Start-Sleep -Milliseconds 400
if([V2GameWindow]::GetForegroundWindow() -ne $window){throw 'Focus changed; no capture sent.'}
$rect=New-Object V2GameWindow+Rect
$point=New-Object V2GameWindow+Point
[V2GameWindow]::GetClientRect($window,[ref]$rect)|Out-Null
[V2GameWindow]::ClientToScreen($window,[ref]$point)|Out-Null
$bitmap=New-Object Drawing.Bitmap $rect.Right,$rect.Bottom
$graphics=[Drawing.Graphics]::FromImage($bitmap)
try{
 $graphics.CopyFromScreen($point.X,$point.Y,0,0,$bitmap.Size)
 $captureStream=[IO.File]::Open($outputPath,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::Read)
 try{$bitmap.Save($captureStream,[Drawing.Imaging.ImageFormat]::Png);$captureStream.Flush($true)}
 finally{$captureStream.Dispose()}
}finally{$graphics.Dispose();$bitmap.Dispose()}
$record=[pscustomobject]@{at=[DateTimeOffset]::Now.ToString('o');pid=$GameProcess;hwnd=$window.ToInt64();action=$Action;
 capture=$outputPath;sha256=(Get-FileHash -LiteralPath $outputPath).Hash.ToLowerInvariant();
 executable=$game.Path;executableSha256=(Get-FileHash -LiteralPath $game.Path).Hash.ToLowerInvariant();
 processStartedUtc=$game.StartTime.ToUniversalTime().ToString('o');
 captureMethod='Windows client rectangle CopyFromScreen; display compositor output';
 keys=$Keys;mouseX=$MouseX;mouseY=$MouseY;holdMs=$HoldMs;foreground=$true;width=$rect.Right;height=$rect.Bottom}
$metadataStream=[IO.File]::Open($outputPath+'.jsonl',[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::Read)
try{
 $encoded=[Text.Encoding]::UTF8.GetBytes(($record|ConvertTo-Json -Compress)+[Environment]::NewLine)
 $metadataStream.Write($encoded,0,$encoded.Length)
 $metadataStream.Flush($true)
}finally{$metadataStream.Dispose()}
Write-Output $Output
