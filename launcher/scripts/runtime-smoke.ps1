param(
  [Parameter(Mandatory=$true)][string]$GameSource,
  [Parameter(Mandatory=$true)][string]$RuntimeExe,
  [Parameter(Mandatory=$true)][string]$RuntimeLibraries,
  [Parameter(Mandatory=$true)][string]$ShaderReplace,
  [Parameter(Mandatory=$true)][string]$Evidence,
  [Parameter(Mandatory=$true)][string]$LauncherExe,
  [string]$ReuseFixture
)
$ErrorActionPreference = 'Stop'
if (Test-Path -LiteralPath $Evidence) { throw 'Choose a new evidence directory; existing data is never deleted.' }
$gameInput = Join-Path $Evidence 'game-input'
$runtimeInput = Join-Path $Evidence 'runtime'
[IO.Directory]::CreateDirectory($Evidence) | Out-Null
if ($ReuseFixture) {
  $gameInput = Join-Path $ReuseFixture 'game-input'
  $runtimeInput = Join-Path $ReuseFixture 'runtime'
  $previous = Get-Content -LiteralPath (Join-Path $ReuseFixture 'launcher-contract.json') -Raw | ConvertFrom-Json
  if ((Get-FileHash -LiteralPath (Join-Path $runtimeInput 'argenlarp.exe') -Algorithm SHA256).Hash -ne $previous.runtimeHash) { throw 'Reusable runtime hash changed' }
  if ((Get-FileHash -LiteralPath $RuntimeExe -Algorithm SHA256).Hash -ne $previous.runtimeHash) { throw 'Reusable runtime is incompatible with the selected executable' }
  $env:ARGENLARP_REAL_CACHE_DIR = Join-Path $ReuseFixture 'cache'
} else {
  [IO.Directory]::CreateDirectory($gameInput) | Out-Null
  [IO.Directory]::CreateDirectory($runtimeInput) | Out-Null
}
$readLocks = New-Object 'System.Collections.Generic.List[System.IO.FileStream]'
$inventoryBefore = @(Get-ChildItem -LiteralPath $GameSource -File -Recurse | ForEach-Object { [PSCustomObject]@{path=$_.FullName;length=$_.Length;modified=$_.LastWriteTimeUtc.Ticks} })
$inventoryBefore | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $Evidence 'original-inventory-before.json') -Encoding UTF8
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class LauncherSmokeLink {
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
  [return: MarshalAs(UnmanagedType.U1)]
  public static extern bool CreateSymbolicLinkW(string link, string target, uint flags);
}
'@
try {
  $inputs = @(Get-ChildItem -LiteralPath $GameSource -File | Where-Object { $_.Extension -in '.exe','.dll','.rpf','.xml','.bin','.Config','.pri' })
  foreach ($sub in @('data','pack')) {
    $directory = Join-Path $GameSource $sub
    if (Test-Path -LiteralPath $directory) { $inputs += @(Get-ChildItem -LiteralPath $directory -File -Recurse) }
  }
  foreach ($inputFile in $inputs) {
    $destination = Join-Path $gameInput $inputFile.FullName.Substring($GameSource.Length + 1)
    if ($inputFile.Length -gt 64MB -and $inputFile.Extension -ne '.exe' -and $inputFile.Extension -ne '.dll') {
      $readLocks.Add([IO.File]::Open($inputFile.FullName, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read))
      if ($ReuseFixture) {
        $item = Get-Item -LiteralPath $destination -Force
        if ($item.LinkType -ne 'SymbolicLink' -or $item.Target -ne $inputFile.FullName) { throw 'Reusable archive does not reference the protected original input' }
        continue
      }
      [IO.Directory]::CreateDirectory((Split-Path -Parent $destination)) | Out-Null
      if (-not [LauncherSmokeLink]::CreateSymbolicLinkW($destination, $inputFile.FullName, 2)) { throw 'Could not create protected archive link' }
    } elseif ($ReuseFixture) {
      if ((Get-FileHash -LiteralPath $inputFile.FullName -Algorithm SHA256).Hash -ne (Get-FileHash -LiteralPath $destination -Algorithm SHA256).Hash) { throw 'Reusable copied game input differs from original' }
    } else {
      [IO.Directory]::CreateDirectory((Split-Path -Parent $destination)) | Out-Null
      Copy-Item -LiteralPath $inputFile.FullName -Destination $destination
    }
  }
  if (-not $ReuseFixture) {
   if ((Split-Path -Leaf $RuntimeExe) -ne 'argenlarp.exe') { throw 'Use the VODKA-derived argenlarp.exe build' }
   Copy-Item -LiteralPath $RuntimeExe -Destination (Join-Path $runtimeInput 'argenlarp.exe')
   Copy-Item -LiteralPath (Join-Path (Split-Path -Parent $RuntimeExe) 'runtime-manifest.json') -Destination $runtimeInput
  foreach ($sub in @('D3D12','dlss','fsr','streamline','dittosr')) {
    $source = Join-Path $RuntimeLibraries $sub
    if (Test-Path -LiteralPath $source) { Copy-Item -LiteralPath $source -Destination (Join-Path $runtimeInput $sub) -Recurse }
  }
  $sdl = Join-Path $RuntimeLibraries 'SDL3.dll'
  if (Test-Path -LiteralPath $sdl) { Copy-Item -LiteralPath $sdl -Destination $runtimeInput }
  }
  $env:ARGENLARP_TEST_EXE = $LauncherExe
  $env:ARGENLARP_SMOKE_HOME = $Evidence
   $env:ARGENLARP_REAL_RUNTIME = Join-Path $runtimeInput 'argenlarp.exe'
  $env:ARGENLARP_REAL_GAME_DIR = $gameInput
  $env:ARGENLARP_REAL_SHADERS = $ShaderReplace
  $env:ARGENLARP_SMOKE_STARTED = [DateTime]::UtcNow.ToString('o')
  node (Join-Path $PSScriptRoot '..\tests\argenlarp-smoke.mjs')
  if ($LASTEXITCODE -ne 0) { throw "Native runtime smoke exited $LASTEXITCODE" }
} finally {
  foreach ($lock in $readLocks) { $lock.Dispose() }
  $inventoryAfter = @(Get-ChildItem -LiteralPath $GameSource -File -Recurse | ForEach-Object { [PSCustomObject]@{path=$_.FullName;length=$_.Length;modified=$_.LastWriteTimeUtc.Ticks} })
  $inventoryAfter | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $Evidence 'original-inventory-after.json') -Encoding UTF8
  $difference = @(Compare-Object $inventoryBefore $inventoryAfter -Property path,length,modified)
  [ordered]@{originalGameInventoryChanges=$difference.Count;gameInput=$gameInput;data=Join-Path $Evidence 'data';cache=$env:ARGENLARP_REAL_CACHE_DIR;reusedFixture=$ReuseFixture;writesToOriginalPermitted=$false} | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $Evidence 'data-safety.json') -Encoding UTF8
  if ($difference.Count -ne 0) { throw 'Original installation inventory changed during the smoke test.' }
}
