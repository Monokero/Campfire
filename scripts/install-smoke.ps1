#Requires -Version 7.2
# Run from PowerShell 7 on Windows against an unpacked preview. No user's profile,
# game, pinning settings or live daemon. Queries only this fixture's tray GUID.
param([Parameter(Mandatory)][string]$Bin, [string]$Previous, [switch]$MockLocalAppData)
$ErrorActionPreference = 'Stop'
if (!$IsWindows) { throw 'Requires Windows Explorer' }
$files = 'campfire.exe','campfire-core.exe','克斯清单演示.exe','START.txt','LICENSE','THIRD-PARTY-NOTICES.txt','poe2-act1-2.md'
$pkg = (Resolve-Path -LiteralPath $Bin).Path
$version = (Get-Item -LiteralPath (Join-Path $pkg 'campfire.exe')).VersionInfo.ProductVersion
if ($version -notmatch '^\d+\.\d+\.\d+-preview\.\d+$' -or
    $version -cne (Get-Content -LiteralPath (Join-Path $PSScriptRoot '..\package.json') -Raw | ConvertFrom-Json).version) {
    throw 'Use the packaged preview matching the workspace version.'
}
$root = Join-Path (Split-Path -Parent $PSScriptRoot) ('.tools\tray-qa-' + [guid]::NewGuid().ToString('N'))
$mock = Join-Path $root '模拟用户'
$appData = if ($MockLocalAppData) { Join-Path $mock 'Campfire' } else { Join-Path $root '私有数据' }
$testData = if ($MockLocalAppData) { Join-Path $appData 'v1' } else { $appData }
$testLog = Join-Path $testData 'preview.log'
$target = Join-Path $appData 'app-preview'
$real = Join-Path $target 'campfire-core.exe'
$endpoint = Join-Path $testData 'endpoint.json'
$one = Join-Path $root '解压 A'
$two = Join-Path $root '更新 B'
$bad = Join-Path $root '缺失文件'
function Copy-Package([string]$from,[string]$to,[string]$except = '') {
    [void][IO.Directory]::CreateDirectory($to)
    foreach ($file in $files) {
        if ($file -cne $except) { Copy-Item -LiteralPath (Join-Path $from $file) -Destination $to }
    }
}
function Start-Packaged([string]$from,[int]$expected) {
    $app = Start-Process -FilePath (Join-Path $from 'campfire.exe') -ArgumentList '--background' -WindowStyle Hidden -PassThru
    if (!$app.WaitForExit(12000) -or $app.ExitCode -ne $expected) { throw "Unexpected launcher exit code from $from" }
}
function Invoke-PrivateCli([string]$action) {
    # PowerShell may close a Windows GUI program's output pipe before it exits.
    $info = [Diagnostics.ProcessStartInfo]::new($real,$action)
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardOutput = $true
    $info.StandardOutputEncoding = [Text.Encoding]::UTF8
    $child = [Diagnostics.Process]::Start($info)
    try {
        $text = $child.StandardOutput.ReadToEndAsync()
        if (!$child.WaitForExit(5000) -or $child.ExitCode) { throw "Private CLI failed: $action" }
        return $text.GetAwaiter().GetResult()
    } finally { $child.Dispose() }
}
function Assert-WaitFor([scriptblock]$test, [string]$what) {
    for ($i=0;$i -lt 100;$i++) {
        if (& $test) { return }
        Start-Sleep -Milliseconds 100
    }
    throw "Timed out waiting for $what"
}
function Test-Installed {
    foreach ($file in $files) {
        if ((Get-FileHash -LiteralPath (Join-Path $pkg $file)).Hash -cne
            (Get-FileHash -LiteralPath (Join-Path $target $file)).Hash) {
            throw "Incorrect installed file $file"
        }
    }
}
function Get-TrayGuid([string]$role) {
    $path = '\\?\' + [IO.Path]::GetFullPath($real)
    $path = [regex]::Replace($path, '[A-Z]', { param($m) $m.Value.ToLowerInvariant() })
    $prefix = [Text.Encoding]::ASCII.GetBytes("Campfire/Windows/Tray/v1" + [char]0 + $role + [char]0)
    $hash = [Security.Cryptography.SHA256]::HashData([byte[]]($prefix + [Text.Encoding]::Unicode.GetBytes($path)))
    $hash[6] = 128 -bor ($hash[6] -band 15)
    $hash[8] = 128 -bor ($hash[8] -band 63)
    return [guid]::ParseExact([Convert]::ToHexString([byte[]]$hash[0..15]),'N')
}
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class TrayProbe {
    [StructLayout(LayoutKind.Sequential)] struct Identifier { public uint size; public IntPtr window; public uint id; public Guid guid; }
    [StructLayout(LayoutKind.Sequential)] struct Bounds { public int left, top, right, bottom; }
    [DllImport("shell32.dll")] static extern int Shell_NotifyIconGetRect(ref Identifier id, out Bounds bounds);
    public static bool Present(Guid guid) {
        var query = new Identifier { size = (uint)Marshal.SizeOf(typeof(Identifier)), guid = guid };
        Bounds rect;
        return Shell_NotifyIconGetRect(ref query, out rect) >= 0;
    }
}
'@
Copy-Package $pkg $one
Copy-Package $pkg $two
Copy-Package $pkg $bad 'poe2-act1-2.md'
[void][IO.Directory]::CreateDirectory($testData)
[IO.File]::WriteAllText($testLog,'')
$role = if ($MockLocalAppData) { 'main' } else { 'isolated' }
$other = if ($MockLocalAppData) { 'isolated' } else { 'main' }
$guid = Get-TrayGuid $role
$prev = @{}
try {
    foreach ($key in 'CAMPFIRE_DATA_DIR','CAMPFIRE_OVERLAY_PREVIEW','CAMPFIRE_POE2_LOG','CAMPFIRE_UPDATES','LOCALAPPDATA','APPDATA','WEBVIEW2_USER_DATA_FOLDER','TEMP','TMP') {
        $prev[$key] = [Environment]::GetEnvironmentVariable($key)
    }
    $env:CAMPFIRE_DATA_DIR = $testData
    $env:CAMPFIRE_POE2_LOG = $testLog
    $env:CAMPFIRE_OVERLAY_PREVIEW = $null
    $env:CAMPFIRE_UPDATES = 'off'
    $env:LOCALAPPDATA = $env:APPDATA = $env:TEMP = $env:TMP = $root
    $env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $root 'web'
    if ($MockLocalAppData) {
        # Only this child environment sees the temporary user root. Exercise
        # production CLI redaction without reading any real user data.
        $env:LOCALAPPDATA = $mock
        if ((Join-Path $env:LOCALAPPDATA 'Campfire\v1') -cne $testData) { throw 'Mock profile required' }
        $env:CAMPFIRE_DATA_DIR = $null
    }
    if ([TrayProbe]::Present($guid)) { throw 'Fixture GUID already registered' }
    Start-Packaged $bad 1
    if ((Test-Path -LiteralPath $target) -or (Test-Path -LiteralPath $endpoint)) { throw 'Partial install after failed copy' }
    if ($Previous) {
        $old = (Resolve-Path -LiteralPath $Previous).Path
        Copy-Package $old $target
        if ((Get-FileHash -LiteralPath $real).Hash -ceq (Get-FileHash -LiteralPath (Join-Path $one 'campfire-core.exe')).Hash) {
            throw 'Previous package must differ'
        }
    }
    $lock = [IO.File]::Open((Join-Path $testData 'daemon.lock'),'OpenOrCreate','ReadWrite','None')
    try { Start-Packaged $one 1 } finally { $lock.Dispose() }
    if (Test-Path -LiteralPath $endpoint) { throw 'Should not replace a locked daemon' }
    Write-Host 'PASS incomplete package and active lock do not start an unsafe replacement'
    foreach ($dir in $one,$two) {
        Start-Packaged $dir 0
        Test-Installed
        Assert-WaitFor { Test-Path -LiteralPath $endpoint } 'isolated endpoint'
        Assert-WaitFor { [TrayProbe]::Present($guid) } 'isolated Windows tray registration'
        if ([TrayProbe]::Present((Get-TrayGuid $other)) -or [TrayProbe]::Present((Get-TrayGuid 'demo'))) { throw 'Tray role collision' }
        if (((Invoke-PrivateCli '--status') | ConvertFrom-Json).sensing.status -ne 'watching') { throw 'Private daemon did not attach' }
        if ($MockLocalAppData) {
            $prefix = '2026/12/19 11:22:05 ' + [Environment]::TickCount64 + ' c0de0000 [INFO Client 123] '
            $rows = 'Connected to example.invalid',': 虚构甲 被击败了。',': 虚构甲 被 虚拟首领 击败了。',': 虚构乙（游侠）目前等级： 17','@虚构丙: 私密测试'
            $logText = ($rows | ForEach-Object { $prefix + $_ + [Environment]::NewLine }) -join ''
            [IO.File]::AppendAllText($testLog,$logText)
            Assert-WaitFor { ((Invoke-PrivateCli '--status') | ConvertFrom-Json).campaign.identity -eq 'matched' } 'mock identity'
            $json = Invoke-PrivateCli '--status'
            $state = $json | ConvertFrom-Json
            if ($json -match '虚构|私密测试|虚拟首领' -or $state.campaign.profiles.Count -or $state.campaign.candidates.Count) {
                throw 'Identity leaked to ordinary CLI'
            }
            if ((Get-Content -LiteralPath (Join-Path $testData 'poe2-progress-v3.json') -Raw) -notmatch '虚构甲') {
                throw 'The synthetic character was not saved under the mock root'
            }
        }
        $null = Invoke-PrivateCli '--stop'
        Assert-WaitFor { !(Test-Path -LiteralPath $endpoint) -and ![TrayProbe]::Present($guid) } 'tray cleanup'
        Write-Host "PASS $version $([IO.Path]::GetFileName($dir)) stable installed files and GUID $guid"
    }
} finally {
    if ((Test-Path -LiteralPath $endpoint) -and (Test-Path -LiteralPath $real)) {
        $null = Invoke-PrivateCli '--stop'
    }
    foreach ($key in $prev.Keys) { [Environment]::SetEnvironmentVariable($key,$prev[$key]) }
}
