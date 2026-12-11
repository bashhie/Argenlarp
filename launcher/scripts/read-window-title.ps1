param([Parameter(Mandatory=$true)][int]$ProcessId)
$ErrorActionPreference = 'Stop'
Add-Type @'
using System;
using System.Text;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class ArgenLarpTitleReader {
  public delegate bool Callback(IntPtr window, IntPtr parameter);
  [DllImport("user32.dll")] static extern bool EnumWindows(Callback callback, IntPtr parameter);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint owner);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr window, StringBuilder text, int length);
  public static string[] Read(uint pid) {
    var titles = new List<string>();
    EnumWindows((window, parameter) => {
      uint owner; GetWindowThreadProcessId(window, out owner);
      if (owner == pid) { var text = new StringBuilder(1024); GetWindowText(window, text, text.Capacity); if (text.Length > 0) titles.Add(text.ToString()); }
      return true;
    }, IntPtr.Zero);
    return titles.ToArray();
  }
}
'@
ConvertTo-Json -InputObject @([ArgenLarpTitleReader]::Read($ProcessId)) -Compress
