# Builds the release exe and the installer (dist\SolidCraftRPC-Setup-<version>.exe).
# Requires Rust and Inno Setup 6 (ISCC.exe).
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

cargo build --release

# Plain-text versions of the markdown for the installer pages.
function ConvertTo-PlainText($path) {
    (Get-Content $path -Raw -Encoding UTF8) `
        -replace '\[([^\]]+)\]\(([^)]+)\)', '$1 ($2)' `
        -replace '\*\*', '' `
        -replace '(?m)^#+\s*', '' `
        -replace '(?m)^_(.*)_$', '$1'
}
ConvertTo-PlainText "$root\TERMS.md"   | Set-Content "$PSScriptRoot\terms.txt"   -Encoding UTF8
ConvertTo-PlainText "$root\PRIVACY.md" | Set-Content "$PSScriptRoot\privacy.txt" -Encoding UTF8

$iscc = @(
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 not found. Install it from https://jrsoftware.org/isdl.php' }

& $iscc "$PSScriptRoot\solidcraft-rpc.iss"
