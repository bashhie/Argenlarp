# Shared by Windows build entry points. Relative arguments are repository-relative.
function Resolve-ArgenLARPPath {
    param([Parameter(Mandatory=$true)][string]$Path,
          [Parameter(Mandatory=$true)][string]$Repository,
          [switch]$Existing)
    if ($Path -match '^[A-Za-z]:(?![\\/])' -or $Path -match '^[\\/](?![\\/])') {
        throw 'Drive-relative and root-relative paths are ambiguous; select an absolute C: or D: path'
    }
    if (-not [IO.Path]::IsPathRooted($Path)) { $Path = Join-Path $Repository $Path }
    $resolved = [IO.Path]::GetFullPath($Path)
    if ($resolved -notmatch '^[CD]:[\\/]') {
        throw 'Windows workflows require an absolute C: or D: path; choose the physical location instead of a drive alias'
    }
    if ($Existing -and -not (Test-Path -LiteralPath $resolved)) { throw "Required path does not exist: $resolved" }
    return $resolved
}

function Assert-ArgenLARPBuildEnvironment {
    foreach ($name in @('CARGO_HOME','RUSTUP_HOME','CARGO_TARGET_DIR','TEMP','TMP')) {
        $value = [Environment]::GetEnvironmentVariable($name, 'Process')
        if ($value -and $value -notmatch '^[CD]:[\\/]') {
            throw "${name} must use a physical C: or D: path"
        }
    }
    foreach ($entry in ($env:PATH -split ';')) {
        if ($entry.Trim('"') -match '^[RS]:[\\/]') { throw 'PATH contains an unsupported drive alias' }
    }
}
