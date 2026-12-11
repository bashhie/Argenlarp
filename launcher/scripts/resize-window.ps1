param([int]$ProcessId, [int]$Width = 1320, [int]$Height = 860)
$ErrorActionPreference = 'Stop'
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class ArgenlarpWindow {
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr handle, int x, int y, int width, int height, bool repaint);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr handle);
}
'@
$launcherProcess = Get-Process -Id $ProcessId
if ($launcherProcess.MainWindowHandle -eq [IntPtr]::Zero) { throw 'Launcher window is unavailable' }
[ArgenlarpWindow]::MoveWindow($launcherProcess.MainWindowHandle, 40, 40, $Width, $Height, $true) | Out-Null
[ArgenlarpWindow]::SetForegroundWindow($launcherProcess.MainWindowHandle) | Out-Null
