#Requires -Version 7.2
param([switch]$SkipInstall, [string]$OutputDirectory = 'release')
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
if (Test-Path -LiteralPath '.tools\cargo\bin\rustup.exe') {
    $env:RUSTUP_HOME = Join-Path $PWD '.tools\rustup'
    $env:CARGO_HOME = Join-Path $PWD '.tools\cargo'
    $env:PATH = "$env:CARGO_HOME\bin;$env:PATH"
}
if (-not $SkipInstall) {
    npm.cmd ci --no-audit --no-fund --cache .tools/npm-cache
    if ($LASTEXITCODE) {throw 'npm ci failed'}
}
npm.cmd run build
if ($LASTEXITCODE) {throw 'Frontend failed'}
cargo test --release --workspace --locked
if ($LASTEXITCODE) {throw 'Workspace tests failed'}
cargo build --release --workspace --locked
if ($LASTEXITCODE) {throw 'Rust build failed'}
$version = (Get-Content -LiteralPath package.json -Raw | ConvertFrom-Json).version
if ($version -match '-preview\.') {
    & "$PSScriptRoot/package-preview.ps1" -OutputDirectory $OutputDirectory
} else {
    # Stable packaging and signing are explicit operations on a release machine.
    Write-Host "Built $version. Use package-release.ps1 for a signed release."
}
