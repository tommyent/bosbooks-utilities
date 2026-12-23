# Tests the app and builds dist\Freshbos-Utilities-Windows-<version>-Setup.exe. Run windows/fetch-tools.sh first.
# Needs Rust (MSVC), Visual Studio Build Tools with the x64 C++ tools and a Windows SDK, and Inno Setup 6.7 or later.
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
if (-not (Test-Path tools\windows\LIBRARIES.txt)) { throw 'Run windows/fetch-tools.sh first.' }
$target = 'x86_64-pc-windows-msvc'
function Invoke-Tool($program) {
    & $program @args
    if ($LASTEXITCODE) { throw "$program $args ended with $LASTEXITCODE" }
}
Invoke-Tool cargo test --locked --target $target
Invoke-Tool cargo build --release --locked --target $target
$iscc = "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 is not installed.' }
Invoke-Tool $iscc /Qp windows\setup.iss
Get-FileHash -Algorithm SHA256 dist\*.exe | ForEach-Object { "$($_.Hash.ToLower())  $(Split-Path -Leaf $_.Path)" }
