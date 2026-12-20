# Bundled into campfire-core.exe. No downloaded script is ever evaluated.
# Compatible with the Windows PowerShell 5.1 shipped on Windows 10 and 11.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$cache = $env:CAMPFIRE_CACHE
$root = $env:CAMPFIRE_BIN
$feed = 'https://github.com/Monokero/Campfire/releases'
$asset = 'Campfire-windows-x64.zip'
$files = @('campfire.exe','campfire-core.exe','START.txt','poe2-act1-2.md','LICENSE','THIRD-PARTY-NOTICES.txt')
$utf8 = [Text.UTF8Encoding]::new($false)

function Get-ReleaseBytes([string]$url, [int]$limit) {
    Add-Type -AssemblyName System.Net.Http
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    $handler = [Net.Http.HttpClientHandler]::new()
    if ($env:HTTPS_PROXY) { $handler.Proxy = [Net.WebProxy]::new($env:HTTPS_PROXY) }
    $client = [Net.Http.HttpClient]::new($handler)
    try {
        $client.Timeout = [TimeSpan]::FromSeconds(60)
        $client.MaxResponseContentBufferSize = $limit
        $client.DefaultRequestHeaders.UserAgent.ParseAdd('Campfire-Updater')
        return ,$client.GetByteArrayAsync($url).GetAwaiter().GetResult()
    } finally { $client.Dispose() }
}

function Read-Manifest([string]$text) {
    if ($text.Length -gt 4096) { throw 'Oversized manifest' }
    $m = ConvertFrom-Json -InputObject $text
    $v = [string]$m.version
    $hash = [string]$m.sha256
    $size = [long]$m.size
    if ($v -cnotmatch '\A(0|[1-9][0-9]{0,7})(\.(0|[1-9][0-9]{0,7})){2}\z' -or
        $hash -cnotmatch '\A[a-f0-9]{64}\z' -or $size -le 0 -or $size -gt 67108864) {
        throw 'Invalid manifest'
    }
    $signed = ('Campfire-windows-x64', $v, $hash, $size, '') -join [char]10
    $key = [Security.Cryptography.CngKey]::Import(
        [Convert]::FromBase64String($env:CAMPFIRE_PUBLIC_KEY), [Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob)
    try {
        $verifier = [Security.Cryptography.ECDsaCng]::new($key)
        try {
            $verifier.HashAlgorithm = [Security.Cryptography.CngAlgorithm]::Sha256
            if (!$verifier.VerifyData($utf8.GetBytes($signed), [Convert]::FromBase64String($m.signature))) {
                throw 'Invalid release signature'
            }
        } finally { $verifier.Dispose() }
    } finally { $key.Dispose() }
    return [pscustomobject]@{version=$v; sha256=$hash; size=$size}
}

function Test-Package($m, [byte[]]$data) {
    if ($data.Length -ne $m.size) { return $false }
    $sha = [Security.Cryptography.SHA256]::Create()
    try { return ([BitConverter]::ToString($sha.ComputeHash($data)).Replace('-','') -eq $m.sha256) }
    finally { $sha.Dispose() }
}

function Save-Release {
    try {
        $text = $utf8.GetString((Get-ReleaseBytes ($feed + '/latest/download/latest.json') 4096))
        $m = Read-Manifest $text
    } catch {
        if (!(Test-Path -LiteralPath $manifest)) { throw }
        $text = [IO.File]::ReadAllText($manifest)
        $m = Read-Manifest $text
        if ([version]$m.version -le [version]$env:CAMPFIRE_VERSION) { throw }
    }
    if ([version]$m.version -le [version]$env:CAMPFIRE_VERSION) { return 'current' }
    [void][IO.Directory]::CreateDirectory($cache)
    $path = Join-Path $cache ($m.version + '.zip')
    if (!([IO.File]::Exists($path) -and (Test-Package $m ([IO.File]::ReadAllBytes($path))))) {
        $data = Get-ReleaseBytes ($feed + '/download/v' + $m.version + '/' + $asset) $m.size
        if (!(Test-Package $m $data)) { throw 'Package digest mismatch' }
        [IO.File]::WriteAllBytes($path, $data)
    }
    [IO.File]::WriteAllText($manifest, $text, $utf8)
    return $m.version
}

# Only the six signed files in the portable distribution are eligible for replacement.
function Expand-Release([byte[]]$bytes, [string]$dir) {
    Add-Type -AssemblyName System.IO.Compression
    $zip = [IO.Compression.ZipArchive]::new([IO.MemoryStream]::new($bytes, $false))
    try {
        if ($zip.Entries.Count -ne $files.Count) { throw 'Unexpected file count' }
        foreach ($name in $files) {
            $entry = $zip.GetEntry($name)
            if (!$entry -or $entry.Length -lt 1 -or $entry.Length -gt 134217728) { throw 'Bad entry' }
            $output = [IO.File]::Open((Join-Path $dir $name), [IO.FileMode]::CreateNew)
            try {
                $inputStream = $entry.Open()
                try { $inputStream.CopyTo($output) } finally { $inputStream.Dispose() }
            } finally { $output.Dispose() }
        }
    } finally { $zip.Dispose() }
}

function Install-Release {
    $parent = [Diagnostics.Process]::GetProcessById([int]$env:CAMPFIRE_PARENT)
    $m = Read-Manifest ([IO.File]::ReadAllText($manifest))
    if ($m.version -cne $env:CAMPFIRE_INSTALL -or [version]$m.version -le [version]$env:CAMPFIRE_VERSION) {
        throw 'Unconfirmed version'
    }
    $path = Join-Path $cache ($m.version + '.zip')
    $bytes = [IO.File]::ReadAllBytes($path)
    if (!(Test-Package $m $bytes)) { throw 'Invalid archive' }
    $temp = Join-Path $root ('.campfire-' + [Guid]::NewGuid().ToString('N'))
    $backup = Join-Path $temp 'previous'
    [void][IO.Directory]::CreateDirectory($backup)
    $moved = @()
    $placed = @()
    $keep = $false
    try {
        Expand-Release $bytes $temp
        [Console]::WriteLine('prepared')
        if (!$parent.WaitForExit(15000)) { throw 'App still running' }
        try {
            foreach ($name in $files) {
                $dest = Join-Path $root $name
                if ([IO.File]::Exists($dest)) {
                    for ($attempt = 0; ; $attempt++) {
                        try { [IO.File]::Move($dest, (Join-Path $backup $name)); break }
                        catch { if ($attempt -ge 50) { throw }; Start-Sleep -Milliseconds 150 }
                    }
                    $moved += $name
                }
                [IO.File]::Move((Join-Path $temp $name), $dest)
                $placed += $name
            }
        } catch {
            $keep = $true
            foreach ($name in $placed) { [IO.File]::Move((Join-Path $root $name),(Join-Path $temp $name)) }
            foreach ($name in $moved) { [IO.File]::Move((Join-Path $backup $name),(Join-Path $root $name)) }
            $keep = $false
            [IO.File]::WriteAllText((Join-Path $cache 'failed'), $m.version)
        }
        foreach ($envName in @('BIN','PARENT','INSTALL','CACHE','VERSION','PUBLIC_KEY')) {
            [Environment]::SetEnvironmentVariable(('CAMPFIRE_' + $envName), $null)
        }
        Start-Process -FilePath (Join-Path $root 'campfire.exe') -WorkingDirectory $root
        if (![IO.File]::Exists((Join-Path $cache 'failed'))) { [IO.File]::Delete($path) }
    } finally {
        if (!$keep) {
            foreach ($name in $files) {
                [IO.File]::Delete((Join-Path $backup $name))
                [IO.File]::Delete((Join-Path $temp $name))
            }
            [IO.Directory]::Delete($backup)
            [IO.Directory]::Delete($temp)
        }
    }
}

$manifest = Join-Path $cache 'latest.json'
if ($env:CAMPFIRE_INSTALL) { Install-Release }
else { [Console]::WriteLine((Save-Release)) }
