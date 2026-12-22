#Requires -Version 7.2
# Run locally after building the Rust workspace. Never signs or publishes.
param([switch]$CheckOnly)
$ErrorActionPreference = 'Stop'
if (!$IsWindows -or ![Environment]::Is64BitProcess) { throw 'Use Windows x64 PowerShell.' }
$root = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $root
$version = (Get-Content -LiteralPath package.json -Raw | ConvertFrom-Json).version
if ($version -cne '0.5.0-preview.6') { throw 'This launcher is specific to 0.5.0-preview.6.' }
$label = "Campfire-$version"
$out = Join-Path $root "release\$label"
$zip = "$out.zip"
$launcher = '克斯清单演示.exe'
$files = @('campfire.exe','campfire-core.exe',$launcher,'START.txt','poe2-act1-2.md','LICENSE','THIRD-PARTY-NOTICES.txt')
$qa = Join-Path $root ('.tools\preview-' + [guid]::NewGuid().ToString('N'))
$stage = Join-Path $qa 'staging'
$extracted = Join-Path $qa '解压 验收'
$temp = Join-Path $qa 'demo-temp'
[void][IO.Directory]::CreateDirectory($temp)

if (!$CheckOnly) {
    if ((Test-Path -LiteralPath $out) -or (Test-Path -LiteralPath $zip)) {
        throw 'Preview output already exists. Use -CheckOnly to verify it without overwriting.'
    }
    if (Test-Path -LiteralPath '.tools\cargo\bin\rustup.exe') {
        $env:RUSTUP_HOME = Join-Path $root '.tools\rustup'
        $env:CARGO_HOME = Join-Path $root '.tools\cargo'
        $env:PATH = "$env:CARGO_HOME\bin;$env:PATH"
    }

    [void][IO.Directory]::CreateDirectory($stage)
    foreach ($name in 'campfire.exe','campfire-core.exe') {
        $bin = Get-Item -LiteralPath (Join-Path $root "target\release\$name")
        if ($bin.VersionInfo.ProductVersion -cne $version) { throw "Rebuild $name for $version." }
        Copy-Item -LiteralPath $bin.FullName -Destination $stage
    }
    $compiler = Join-Path $env:SystemRoot 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
    $demo = Join-Path $stage $launcher
    & $compiler /nologo /target:winexe /platform:x64 /optimize+ /codepage:65001 /reference:System.Windows.Forms.dll /win32icon:src-tauri\icons\icon.ico "/out:$demo" 'scripts\KethDemo.cs'
    if ($LASTEXITCODE) { throw 'Failed to compile the demo.' }
    Copy-Item -LiteralPath 'docs\START.txt','docs\poe2-act1-2.md','LICENSE' -Destination $stage
    $notices = & "$PSScriptRoot\third-party-notices.ps1" -Version $version
    [IO.File]::WriteAllText((Join-Path $stage 'THIRD-PARTY-NOTICES.txt'), $notices)
    $archive = Join-Path $qa "$label.zip"
    [IO.Compression.ZipFile]::CreateFromDirectory($stage,$archive,[IO.Compression.CompressionLevel]::Optimal,$false,[Text.Encoding]::UTF8)
} else {
    $stage = $out
    $archive = $zip
}

# Round-trip the exact ZIP in a path with Chinese characters and a space.
$reader = [IO.Compression.ZipFile]::OpenRead($archive)
try {
    if ($reader.Entries.Count -ne $files.Count -or (Compare-Object $files $reader.Entries.FullName -CaseSensitive)) {
        throw 'Unexpected files in preview package.'
    }
} finally { $reader.Dispose() }
[IO.Compression.ZipFile]::ExtractToDirectory($archive,$extracted)
foreach ($name in $files) {
    $original = Join-Path $stage $name
    $copy = Join-Path $extracted $name
    if ((Get-FileHash -LiteralPath $original).Hash -ne (Get-FileHash -LiteralPath $copy).Hash) {
        throw "ZIP file mismatch: $name"
    }
    if ($name.EndsWith('.exe') -and (Get-Item -LiteralPath $copy).VersionInfo.ProductVersion -cne $version) {
        throw "Version mismatch: $name"
    }
}

# Keep the self-test away from the real desktop, home directory and user profile.
$oldTemp,$oldTmp = $env:TEMP,$env:TMP
try {
    $env:TEMP = $env:TMP = $temp
    $test = Start-Process -WindowStyle Hidden -FilePath (Join-Path $extracted $launcher) -WorkingDirectory $extracted -ArgumentList '--self-test' -PassThru
} finally {
    $env:TEMP,$env:TMP = $oldTemp,$oldTmp
}
if (!$test.WaitForExit(40000)) { throw 'Demo self-test timed out.' }
if ($test.ExitCode) { throw "Demo self-test failed ($($test.ExitCode))." }
if (Get-ChildItem -LiteralPath $temp -Filter 'Campfire-Keth-*' -Force) { throw 'Demo session did not clean up.' }
if (!$CheckOnly) {
    New-Item -ItemType Directory -Path $out | Out-Null
    foreach ($name in $files) { [IO.File]::Copy((Join-Path $stage $name),(Join-Path $out $name)) }
    [IO.File]::Copy($archive,$zip)
}
Write-Host "PASS $label - $($files.Count) files, hidden demo, clean exit"
Get-FileHash -LiteralPath $zip -Algorithm SHA256 | Format-List Hash,Path
