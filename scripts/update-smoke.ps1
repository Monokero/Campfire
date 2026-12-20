# Run in a fresh Windows PowerShell 5.1 process after package-release.ps1.
# All simulated versions use the real signed package. No project key is needed.
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$work = Join-Path $repo ('.tools\update-test-' + [guid]::NewGuid().ToString('N'))
$env:CAMPFIRE_BIN = Join-Path $work 'portable'
$env:CAMPFIRE_CACHE = Join-Path $work 'cache'
$env:CAMPFIRE_PUBLIC_KEY = [IO.File]::ReadAllText((Join-Path $repo 'crates/core/src/update-public.txt')).Trim()
$env:CAMPFIRE_VERSION = '0.0.0'
$env:CAMPFIRE_INSTALL = ''
$env:CAMPFIRE_PARENT = '1'
[void][IO.Directory]::CreateDirectory($env:CAMPFIRE_BIN)
$feedDir = Join-Path $repo 'release'
$signed = [IO.File]::ReadAllText((Join-Path $feedDir 'latest.json'))
$releaseVersion = ($signed | ConvertFrom-Json).version
$zip = [IO.File]::ReadAllBytes((Join-Path $feedDir 'Campfire-windows-x64.zip'))
$scriptPath = Join-Path $repo 'crates/core/src/update.ps1'
$source = [IO.File]::ReadAllText($scriptPath)
# Test only local code. Replace network, parent wait, and restart at the boundary.
$functions = $source.Substring(0, $source.IndexOf('$manifest = Join-Path'))
$functions = $functions.Replace('$parent = [Diagnostics.Process]::GetProcessById([int]$env:CAMPFIRE_PARENT)', '')
$functions = $functions.Replace('$parent.WaitForExit(15000)', '$true')
. ([ScriptBlock]::Create($functions))
$manifest = Join-Path $cache 'latest.json'
function Get-ReleaseBytes([string]$url, [int]$limit) {
    if ($url -eq "$feed/latest/download/latest.json") { return ,$utf8.GetBytes($signed) }
    if ($url -ne "$feed/download/v$releaseVersion/$asset" -or $limit -ne $zip.Length) { throw 'Unexpected URL or size' }
    return ,$zip
}
function Start-Process($FilePath, $WorkingDirectory) {
    if ($WorkingDirectory -ne $root -or $FilePath -ne (Join-Path $root 'campfire.exe')) { throw 'Wrong restart target' }
    $script:restarts++
}
function Assert-Rejected([scriptblock]$action) {
    try { & $action } catch { return }
    throw 'Unexpected acceptance'
}
$script:restarts = 0
Assert-Rejected { Read-Manifest ($signed.Replace($releaseVersion, '999.0.0')) }
$env:CAMPFIRE_VERSION = $releaseVersion
if ((Save-Release) -ne 'current') { throw 'Should not reinstall same version' }
$env:CAMPFIRE_VERSION = '0.0.0'
if ((Save-Release) -ne $releaseVersion) { throw 'Release not staged' }
$env:CAMPFIRE_INSTALL = '999.0.0'
Assert-Rejected { Install-Release }
$env:CAMPFIRE_INSTALL = $releaseVersion
$staged = Join-Path $cache ($releaseVersion + '.zip')
$corrupt = $zip.Clone()
$corrupt[10] = $corrupt[10] -bxor 1
[IO.File]::WriteAllBytes($staged,$corrupt)
Assert-Rejected { Install-Release }
if ((Save-Release) -ne $releaseVersion) { throw 'Missing repaired release' }
$old = Join-Path $root 'campfire.exe'
[IO.File]::WriteAllText($old, 'original')
$block = Join-Path $root 'START.txt'
[void][IO.Directory]::CreateDirectory($block)
# The real helper exits after one attempt and clears the updater environment
# before relaunching. Restore it for the next simulated attempt in this test.
$saved = Get-ChildItem Env:CAMPFIRE_*
Install-Release
foreach ($item in $saved) { [Environment]::SetEnvironmentVariable($item.Name, $item.Value) }
if ([IO.File]::ReadAllText($old) -ne 'original' -or [IO.File]::Exists((Join-Path $root 'campfire-core.exe'))) { throw 'Rollback incomplete' }
[IO.Directory]::Delete($block)
[IO.File]::Delete((Join-Path $cache 'failed'))
Install-Release
if ($script:restarts -ne 2) { throw 'Restart not requested' }
foreach ($file in $files) {
    if (![IO.File]::Exists((Join-Path $root $file))) { throw "Not installed: $file" }
}
Write-Host 'PASS: signature, version, consent, corrupted cache, rollback, six files and restart requests'
