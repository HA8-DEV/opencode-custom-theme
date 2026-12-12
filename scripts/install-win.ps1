param(
    [switch]$Full
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root "target\release\opencode-custom-theme.exe"

if (-not (Test-Path $exe)) {
    Write-Host "Release binary missing - building with Cargo..."
    Push-Location $root
    try {
        cargo build --release
    } finally {
        Pop-Location
    }
}

if ($Full) {
    & $exe install
} else {
    & $exe install-plugin
    & $exe apply --all --set
}
