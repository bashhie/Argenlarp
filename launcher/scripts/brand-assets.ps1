# Argenlarp project logo fitted without distortion. Outputs are build artifacts.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
function Get-Sha256([string] $path) {
  $sha = [Security.Cryptography.SHA256]::Create()
  try {
    return ([BitConverter]::ToString($sha.ComputeHash([IO.File]::ReadAllBytes($path)))).Replace('-', '')
  } finally {
    $sha.Dispose()
  }
}
$launcherRoot = Split-Path -Parent $PSScriptRoot
$source = Join-Path $launcherRoot '..\docs\argenlarp-logo.png'
$output = Join-Path $launcherRoot 'src-tauri\icons'
[IO.Directory]::CreateDirectory($output) | Out-Null
$manifest = Join-Path $output 'build-manifest.json'
$recipe = Get-Sha256 $PSCommandPath
$sourceHash = Get-Sha256 $source
if (Test-Path -LiteralPath $manifest) {
    $previous = Get-Content -LiteralPath $manifest -Raw | ConvertFrom-Json
    if ($previous.recipe -eq $recipe -and $previous.source -eq $sourceHash) {
        $valid = $true
        foreach ($name in @('icon.png','icon.ico')) {
            $file = Join-Path $output $name
            if (-not (Test-Path -LiteralPath $file) -or (Get-Sha256 $file) -ne $previous.outputs.$name) { $valid = $false }
        }
        if ($valid) { Write-Output 'Reusing verified Argenlarp build icons.'; exit 0 }
    }
}
$logo = [Drawing.Image]::FromFile((Resolve-Path -LiteralPath $source))
try {
    $bitmap = New-Object Drawing.Bitmap 256,256
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $graphics.Clear([Drawing.Color]::FromArgb(16,21,31))
    $graphics.InterpolationMode = [Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $width = 242
    $height = [int]($width * $logo.Height / $logo.Width)
    $graphics.DrawImage($logo,7,([int]((256-$height)/2)),$width,$height)
    $bitmap.Save((Join-Path $output 'icon.png'),[Drawing.Imaging.ImageFormat]::Png)
    $stream = New-Object IO.MemoryStream
    $bitmap.Save($stream,[Drawing.Imaging.ImageFormat]::Png)
    $data = $stream.ToArray()
    $file = [IO.File]::Create((Join-Path $output 'icon.ico'))
    $writer = New-Object IO.BinaryWriter $file
    $writer.Write([uint16]0);$writer.Write([uint16]1);$writer.Write([uint16]1)
    $writer.Write([byte]0);$writer.Write([byte]0);$writer.Write([byte]0);$writer.Write([byte]0)
    $writer.Write([uint16]1);$writer.Write([uint16]32);$writer.Write([uint32]$data.Length);$writer.Write([uint32]22)
    $writer.Write($data);$writer.Dispose();$stream.Dispose();$graphics.Dispose();$bitmap.Dispose()
} finally { $logo.Dispose() }
$outputs = @{}
foreach ($name in @('icon.png','icon.ico')) { $outputs[$name] = Get-Sha256 (Join-Path $output $name) }
@{recipe=$recipe;source=$sourceHash;outputs=$outputs} | ConvertTo-Json | Set-Content -LiteralPath $manifest -Encoding UTF8
Write-Output 'Argenlarp build icons generated from the project logo.'
