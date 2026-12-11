param([int]$ProcessId, [string]$FilePath)
$ErrorActionPreference = 'Stop'
if (-not [IO.Path]::IsPathRooted($FilePath) -or -not [IO.File]::Exists($FilePath)) { throw 'Select an existing absolute fixture file.' }
# Restrict automation to this process's native file dialog. Walking the parent
# WebView's accessibility tree can stall before reaching the separate dialog.
Add-Type @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class ArgenlarpFilePicker {
  public delegate bool Visit(IntPtr window, IntPtr data);
  [DllImport("user32.dll")] static extern bool EnumWindows(Visit visit, IntPtr data);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, Visit visit, IntPtr data);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr window, StringBuilder name, int count);
  [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr window);
  [DllImport("user32.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern IntPtr SendMessageTimeout(IntPtr window, uint message, UIntPtr wparam, string text, uint flags, uint timeout, out UIntPtr result);
  [DllImport("user32.dll", SetLastError=true)] static extern bool PostMessage(IntPtr window, uint message, IntPtr wparam, IntPtr lparam);
  public static bool Select(int process, string path) {
    IntPtr edit = IntPtr.Zero, open = IntPtr.Zero;
    EnumWindows((window, data) => {
      uint owner; GetWindowThreadProcessId(window, out owner);
      var name = new StringBuilder(64); GetClassName(window, name, name.Capacity);
      if (owner != (uint)process || name.ToString() != "#32770") return true;
      EnumChildWindows(window, (child, unused) => {
        var kind = new StringBuilder(64); GetClassName(child, kind, kind.Capacity);
        int id = GetDlgCtrlID(child);
        if (id == 1148 && kind.ToString() == "Edit") edit = child;
        if (id == 1 && kind.ToString() == "Button") open = child;
        return true;
      }, IntPtr.Zero);
      return edit == IntPtr.Zero || open == IntPtr.Zero;
    }, IntPtr.Zero);
    if (edit == IntPtr.Zero || open == IntPtr.Zero) return false;
    UIntPtr result;
    if (SendMessageTimeout(edit, 0x000C, UIntPtr.Zero, path, 2, 1000, out result) == IntPtr.Zero || result == UIntPtr.Zero) throw new Exception("Cannot fill the native filename field");
    if (!PostMessage(open, 0x00F5, IntPtr.Zero, IntPtr.Zero)) throw new Exception("Cannot activate the native Open button");
    return true;
  }
}
'@
$deadline = [DateTime]::UtcNow.AddSeconds(8)
while ([DateTime]::UtcNow -lt $deadline) {
  if ([ArgenlarpFilePicker]::Select($ProcessId, $FilePath)) {
    Write-Output 'Selected a file through the native Windows dialog.'
    exit 0
  }
  Start-Sleep -Milliseconds 100
}
throw 'Native Windows file dialog was not found for the launcher process.'
