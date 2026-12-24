#Requires -Version 7.2
# Builds a local preview only. Never signs, publishes or touches a live installation.
param([switch]$CheckOnly, [string]$OutputDirectory = 'release')
$ErrorActionPreference = 'Stop'
if (!$IsWindows -or ![Environment]::Is64BitProcess) { throw 'Use Windows x64 PowerShell.' }
$root = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $root
$version = (Get-Content -LiteralPath package.json -Raw | ConvertFrom-Json).version
if ($version -cnotmatch '\A(0|[1-9]\d{0,4})(\.(0|[1-9]\d{0,4})){2}-preview\.(0|[1-9]\d{0,4})\z') {
    throw 'Expected x.y.z-preview.N. Use package-release.ps1 for a stable release.'
}
$revision = [version]$version.Replace('-preview.', '.')
$launcher = '克斯清单演示.exe'
$files = @('campfire.exe','campfire-core.exe',$launcher,'START.txt','poe2-act1-2.md','LICENSE','THIRD-PARTY-NOTICES.txt')

# The only alternate destination is a child of the local test area.
if ($OutputDirectory -cne 'release' -and $OutputDirectory -cnotmatch '\A\.tools[\\/][a-zA-Z0-9_-]+\z') {
    throw 'Use release or .tools/<test-name>.'
}
$base = [IO.Path]::GetFullPath($OutputDirectory, $root)
$out = Join-Path $base 'Campfire'
$zip = Join-Path $base 'Campfire.zip'
$qa = Join-Path $base ('.pack-' + [guid]::NewGuid().ToString('N'))
$stage = Join-Path $qa 'staging'
$archive = Join-Path $qa 'Campfire.zip'
$backup = Join-Path $qa 'previous'

function Assert-PlainPath([string] $path) {
    if (Test-Path -LiteralPath $path) {
        $item = Get-Item -LiteralPath $path -Force
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Refusing a linked path: $path" }
    }
}
function Assert-Contents($names) {
    if ($names.Count -ne $files.Count -or (Compare-Object $files $names -CaseSensitive)) {
        throw 'Unexpected package contents. No files replaced.'
    }
}
function Assert-Archive([string]$path) {
    $reader = [IO.Compression.ZipFile]::OpenRead($path)
    try { Assert-Contents $reader.Entries.FullName } finally { $reader.Dispose() }
}
function Assert-Output {
    # Do not replace a user's unrelated directory, ZIP, symlinks or newer preview.
    Assert-PlainPath $out
    Assert-PlainPath $zip
    if (Test-Path -LiteralPath $zip) { Assert-Archive $zip }
    if (Test-Path -LiteralPath $out) {
        $items = @(Get-ChildItem -LiteralPath $out -Force)
        Assert-Contents $items.Name
        foreach ($item in $items) {
            if ($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
                throw "Unexpected directory or linked file: $($item.Name)"
            }
            if ($item.Extension -eq '.exe') {
                $prior = $item.VersionInfo.ProductVersion
                if ($prior -cnotmatch '^\d+\.\d+\.\d+-preview\.\d+$' -or
                    [version]$prior.Replace('-preview.', '.') -gt $revision) {
                    throw "Refusing to overwrite $($item.Name) version $prior."
                }
            }
        }
    }
}

function New-Preview {
    if (Test-Path -LiteralPath '.tools\cargo\bin\rustup.exe') {
        $env:RUSTUP_HOME = Join-Path $root '.tools\rustup'
        $env:CARGO_HOME = Join-Path $root '.tools\cargo'
        $env:PATH = "$env:CARGO_HOME\bin;$env:PATH"
    }
    $meta = cargo metadata --locked --offline --format-version 1 --no-deps
    if ($LASTEXITCODE) { throw 'Could not read Cargo versions.' }
    $workspace = $meta | ConvertFrom-Json -AsHashtable
    $versions = @(
        (Get-Content -LiteralPath package-lock.json -Raw | ConvertFrom-Json -AsHashtable).version
        (Get-Content -LiteralPath src-tauri/tauri.conf.json -Raw | ConvertFrom-Json).version
    ) + $workspace.packages.version
    if (@($versions | Where-Object { $_ -cne $version }).Count) { throw 'Workspace version mismatch.' }
    [void][IO.Directory]::CreateDirectory($stage)
    foreach ($name in 'campfire.exe','campfire-core.exe') {
        $bin = Get-Item -LiteralPath (Join-Path $workspace.target_directory "release\$name")
        if ($bin.VersionInfo.ProductVersion -cne $version) { throw "Rebuild $name for $version." }
        Copy-Item -LiteralPath $bin.FullName -Destination $stage
    }
    $compiler = Join-Path $env:SystemRoot 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
    $demo = Join-Path $stage $launcher
    $resource = Join-Path $qa 'Version.cs'
    [IO.File]::WriteAllText($resource, "internal static class PreviewVersion { public const string Product = ""$version""; public const string FileVersion = ""$revision""; }")
    & $compiler /nologo /target:winexe /platform:x64 /optimize+ /codepage:65001 /reference:System.Windows.Forms.dll /win32icon:src-tauri\icons\icon.ico "/out:$demo" 'scripts\KethDemo.cs' $resource
    if ($LASTEXITCODE) { throw 'Failed to compile the demo.' }
    Copy-Item -LiteralPath 'docs\START.txt','docs\poe2-act1-2.md','LICENSE' -Destination $stage
    $notices = & "$PSScriptRoot\third-party-notices.ps1" -Version $version
    [IO.File]::WriteAllText((Join-Path $stage 'THIRD-PARTY-NOTICES.txt'), $notices)
    [IO.Compression.ZipFile]::CreateFromDirectory($stage,$archive,[IO.Compression.CompressionLevel]::Optimal,$false,[Text.Encoding]::UTF8)
}

function Test-Preview([string]$folder, [string]$package) {
    $extracted = Join-Path $qa '解压 验收'
    $temp = Join-Path $qa 'demo-temp'
    [void][IO.Directory]::CreateDirectory($temp)
    Assert-Archive $package
    [IO.Compression.ZipFile]::ExtractToDirectory($package,$extracted)
    foreach ($name in $files) {
        $original = Join-Path $folder $name
        $copy = Join-Path $extracted $name
        if ((Get-FileHash -LiteralPath $original).Hash -ne (Get-FileHash -LiteralPath $copy).Hash) {
            throw "ZIP file mismatch: $name"
        }
        if ($name.EndsWith('.exe') -and (Get-Item -LiteralPath $copy).VersionInfo.ProductVersion -cne $version) {
            throw "Version mismatch: $name"
        }
    }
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
}

function Install-Preview {
    # Same-volume directory swap. The ZIP rename is the last fallible operation.
    # If either move fails, restore the original directory and leave the ZIP alone.
    $existing = [IO.Directory]::Exists($out)
    if ($existing) { [IO.Directory]::Move($out, $backup) }
    $moved = $false
    try {
        [IO.Directory]::Move($stage, $out)
        $moved = $true
        [IO.File]::Move($archive, $zip, $true)
    } catch {
        if ($moved) { [IO.Directory]::Move($out, $stage) }
        if ($existing) { [IO.Directory]::Move($backup, $out) }
        throw
    }
}

Assert-PlainPath (Split-Path -Parent $base)
Assert-PlainPath $base
if (!$CheckOnly) { [void][IO.Directory]::CreateDirectory($base) }
if (!(Test-Path -LiteralPath $base -PathType Container)) { throw 'No packaged preview found.' }
$lock = [IO.FileStream]::new((Join-Path $base '.pack.lock'), [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None, 4096, [IO.FileOptions]::DeleteOnClose)
$done = $false
try {
    Assert-Output
    if (Test-Path -LiteralPath $qa) { throw 'Temporary path already in use.' }
    [void][IO.Directory]::CreateDirectory($qa)
    try {
        if ($CheckOnly) {
            Test-Preview $out $zip
        } else {
            New-Preview
            Test-Preview $stage $archive
            Assert-Output
            Install-Preview
        }
        $done = $true
    } finally {
        if (!$done -and (Test-Path -LiteralPath $backup)) {
            Write-Warning "Rollback interrupted. Prior package retained at $backup"
        } else {
            Assert-PlainPath $qa
            if ((Resolve-Path -LiteralPath $qa).Path -ne $qa -or (Split-Path -Parent $qa) -ne $base -or
                (Split-Path -Leaf $qa) -cnotmatch '^\.pack-[0-9a-f]{32}$') { throw 'Unsafe temporary path.' }
            Remove-Item -LiteralPath $qa -Recurse -Force
        }
    }
    Write-Host "PASS $version - $($files.Count) files, hidden demo, clean exit"
    Write-Host "Ready: $out\campfire.exe"
    Get-FileHash -LiteralPath $zip -Algorithm SHA256 | Format-List Hash,Path
} finally { $lock.Dispose() }
