#Requires -Version 7.2
#Requires -PSEdition Core
using namespace System.Security.Cryptography
using namespace System.IO.Compression

param([switch]$SkipBuild, [string]$BinDir)
$ErrorActionPreference = 'Stop'
if (!$IsWindows -or ![Environment]::Is64BitProcess) { throw 'Run with 64-bit PowerShell on Windows.' }
$root = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $root
$version = (Get-Content -LiteralPath package.json -Raw | ConvertFrom-Json).version
if ($version -cnotmatch '\A(0|[1-9][0-9]{0,7})(\.(0|[1-9][0-9]{0,7})){2}\z') { throw 'Expected a stable x.y.z version.' }

if (!$SkipBuild) {
    if ($BinDir) { throw 'Use -SkipBuild with a custom -BinDir.' }
    & "$PSScriptRoot/build.ps1"
} elseif (Test-Path -LiteralPath '.tools/cargo/bin/rustup.exe') {
    $env:RUSTUP_HOME = Join-Path $root '.tools/rustup'
    $env:CARGO_HOME = Join-Path $root '.tools/cargo'
    $env:PATH = "$env:CARGO_HOME\bin;$env:PATH"
}
$meta = cargo metadata --locked --offline --format-version 1 --no-deps
if ($LASTEXITCODE) { throw 'Could not read Cargo versions.' }
$workspace = $meta | ConvertFrom-Json -AsHashtable
if (!$BinDir) { $BinDir = Join-Path $workspace.target_directory 'release' }
$bin = (Resolve-Path -LiteralPath $BinDir).Path
$versions = @(
    (Get-Content -LiteralPath package-lock.json -Raw | ConvertFrom-Json -AsHashtable).version
    (Get-Content -LiteralPath src-tauri/tauri.conf.json -Raw | ConvertFrom-Json).version
    (Get-Item -LiteralPath (Join-Path $bin 'campfire.exe')).VersionInfo.ProductVersion
    (Get-Item -LiteralPath (Join-Path $bin 'campfire-core.exe')).VersionInfo.ProductVersion
)
$versions += $workspace.packages.version
if (@($versions | Where-Object { $_ -cne $version }).Count) {
    throw "Expected all packages and both executables at $version. Rebuild before signing."
}

# Only these six named files enter the signed release.
$notices = & "$PSScriptRoot/third-party-notices.ps1" -Version $version
$utf8 = [Text.UTF8Encoding]::new($false)
$assets = [ordered]@{
    'campfire.exe'            = Join-Path $bin 'campfire.exe'
    'campfire-core.exe'       = Join-Path $bin 'campfire-core.exe'
    'START.txt'               = Join-Path $root 'docs/START.txt'
    'poe2-act1-2.md'          = Join-Path $root 'docs/poe2-act1-2.md'
    'LICENSE'                 = Join-Path $root 'LICENSE'
    'THIRD-PARTY-NOTICES.txt' = $null
}
$stream = [IO.MemoryStream]::new()
try {
    $archive = [ZipArchive]::new($stream, [ZipArchiveMode]::Create, $true)
    try {
        foreach ($item in $assets.GetEnumerator()) {
            $entry = $archive.CreateEntry($item.Key, [CompressionLevel]::Optimal)
            $entry.LastWriteTime = [DateTimeOffset]::new(2000,1,1,0,0,0,[TimeSpan]::Zero)
            $file = $entry.Open()
            try {
                $bytes = if ($item.Value) {
                    ,([IO.File]::ReadAllBytes($item.Value))
                } else {
                    ,($utf8.GetBytes($notices))
                }
                $file.Write($bytes, 0, $bytes.Length)
            } finally { $file.Dispose() }
        }
    } finally { $archive.Dispose() }
    $zip = $stream.ToArray()
} finally { $stream.Dispose() }

$sha256 = [Convert]::ToHexString([SHA256]::HashData($zip)).ToLowerInvariant()
$size = $zip.Length
if ($size -gt 64MB) { throw 'ZIP exceeds the updater size limit.' }
$payload = $utf8.GetBytes("Campfire-windows-x64`n$version`n$sha256`n$size`n")
$publicKey = (Get-Content -LiteralPath 'crates/core/src/update-public.txt' -Raw).Trim()
$key = [CngKey]::Open('Campfire.Release.Monokero.v1')
try {
    if ($key.ExportPolicy -ne [CngExportPolicies]::None -or $key.AlgorithmGroup -ne [CngAlgorithmGroup]::ECDsa -or $key.KeySize -ne 256) {
        throw 'Signing requires the non-exportable local ECDSA P-256 key.'
    }
    if ([Convert]::ToBase64String($key.Export([CngKeyBlobFormat]::EccPublicBlob)) -cne $publicKey) {
        throw 'Signing key does not match the pinned public key.'
    }
    $signer = [ECDsaCng]::new($key)
    try {
        $format = [DSASignatureFormat]::IeeeP1363FixedFieldConcatenation
        $signature = $signer.SignData($payload, [HashAlgorithmName]::SHA256, $format)
        if ($signature.Length -ne 64 -or !$signer.VerifyData($payload, $signature, [HashAlgorithmName]::SHA256, $format)) {
            throw 'Signature verification failed.'
        }
    } finally { $signer.Dispose() }
} finally { $key.Dispose() }

$manifest = [ordered]@{
    version = $version
    sha256 = $sha256
    size = $size
    signature = [Convert]::ToBase64String($signature)
} | ConvertTo-Json -Compress
$out = Join-Path $root 'release'
[void][IO.Directory]::CreateDirectory($out)
[IO.File]::WriteAllBytes((Join-Path $out 'Campfire-windows-x64.zip'), $zip)
[IO.File]::WriteAllText((Join-Path $out 'latest.json'), $manifest, $utf8)
Write-Host "Campfire v$version signed. Windows x64 ZIP, $size bytes, SHA256 $sha256"
Write-Host "Ready in $out"
