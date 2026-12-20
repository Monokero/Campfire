param([switch] $SkipInstall)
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
cargo test --release --locked -p campfire-core
if ($LASTEXITCODE) {throw 'Core tests failed'}
cargo build --release --workspace --locked
if ($LASTEXITCODE) {throw 'Rust build failed'}
$target = (cargo metadata --no-deps --format-version 1 | ConvertFrom-Json).target_directory
New-Item -Path portable -ItemType Directory -Force | Out-Null
foreach ($exe in 'campfire.exe','campfire-core.exe') {
    Copy-Item -LiteralPath (Join-Path $target "release\$exe") -Destination portable -Force
}
Copy-Item -LiteralPath docs/START.txt -Destination portable -Force
Copy-Item -LiteralPath docs/poe2-act1-2.md -Destination portable -Force
Write-Host "Ready: $PWD\portable\campfire.exe"
