#Requires -Version 7.2
# Return one UTF-8-ready notice document. Use the installed, locked packages only.
param([Parameter(Mandatory)][string] $Version)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $root

$metadata = cargo metadata --format-version 1 --filter-platform x86_64-pc-windows-msvc --locked --offline
if ($LASTEXITCODE) { throw 'Missing locked Cargo packages. Run scripts/build.ps1 first.' }
$rust = ($metadata | ConvertFrom-Json -AsHashtable).packages | Where-Object source | Sort-Object name,version
$npm = (Get-Content -LiteralPath package-lock.json -Raw | ConvertFrom-Json -AsHashtable).packages
$index = [Text.StringBuilder]::new()
$texts = [Collections.Generic.List[string]]::new()
$ids = [Collections.Generic.Dictionary[string,int]]::new([StringComparer]::Ordinal)

function Add-DependencyNotice($Name, $License, $Source, $Folder) {
    $notices = Get-ChildItem -LiteralPath $Folder -File |
        Where-Object Name -Match '^(LICEN[CS]E|COPYING|COPYRIGHT|NOTICE)([-._]|$)' |
        Sort-Object Name
    $contents = foreach ($notice in $notices) {
        [IO.File]::ReadAllText($notice.FullName)
    }
    # Some crates ship from a monorepo without the shared license file.
    if (!$contents) {
        switch -Regex ($Name) {
            '^alloc-stdlib@' {
                $shared = $rust | Where-Object name -EQ 'alloc-no-stdlib' | Select-Object -First 1
                $contents = [IO.File]::ReadAllText((Join-Path (Split-Path $shared.manifest_path) 'LICENSE'))
            }
            '^selectors@' {
                $shared = $rust | Where-Object name -EQ 'cssparser' | Select-Object -First 1
                $contents = [IO.File]::ReadAllText((Join-Path (Split-Path $shared.manifest_path) 'LICENSE'))
            }
            '^webview2-com(-macros|-sys)?@' {
                # https://github.com/wravery/webview2-rs/blob/edc2caf886175ccaebe86078c9cfe1ae2a187328/LICENSE
                $mit = [IO.File]::ReadAllText((Join-Path $root 'node_modules/react/LICENSE'))
                if ($mit -notmatch '(?m)^Copyright \(c\) Meta Platforms') { throw 'Check MIT license template.' }
                $contents = $mit -replace '(?m)^Copyright \(c\) Meta Platforms[^\r\n]*', 'Copyright (c) 2021 Bill Avery'
            }
            default { throw "Review license text for $Name before packaging." }
        }
    }
    $refs = foreach ($text in $contents) {
        $normalized = $text.Replace([Environment]::NewLine, [string][char]10).Trim()
        if (!$normalized) { throw "Empty notice for $Name." }
        if (!$ids.ContainsKey($normalized)) {
            $texts.Add($normalized)
            $ids[$normalized] = $texts.Count
        }
        "[$($ids[$normalized])]"
    }
    [void]$index.AppendLine("$Name  $License  $($refs -join ' ')")
    [void]$index.AppendLine("  $Source")
}

foreach ($pkg in $rust) {
    $name = "$($pkg.name)@$($pkg.version)"
    $source = "https://crates.io/crates/$($pkg.name)/$($pkg.version)"
    Add-DependencyNotice $name $pkg.license $source (Split-Path $pkg.manifest_path)
}
foreach ($entry in ($npm.GetEnumerator() | Sort-Object Key)) {
    if (!$entry.Key -or $entry.Value.dev) { continue }
    $dir = Join-Path $root $entry.Key
    $pkg = Get-Content -LiteralPath (Join-Path $dir 'package.json') -Raw | ConvertFrom-Json -AsHashtable
    if ($pkg.version -ne $entry.Value.version) { throw "Out-of-date package $($pkg.name)." }
    Add-DependencyNotice "$($pkg.name)@$($pkg.version)" $entry.Value.license $entry.Value.resolved $dir
}

$sourceInfo = if ($Version -match '-preview\.') {
    'Local preview. Corresponding source and build scripts are in the local Campfire working tree.'
} else {
    "Corresponding source and build scripts for this exact version`nhttps://github.com/Monokero/Campfire/tree/v$Version"
}
$header = @"
Campfire $Version for Windows x64
GPL-3.0-only. See LICENSE for the terms covering Campfire.
$sourceInfo

Third-party notices
This list includes Rust build dependencies for Windows x64 and frontend runtime dependencies.
Package links identify the source versions. Numbers refer to the license texts below.
Path of Exile 2 belongs to its respective rights holders. See poe2-act1-2.md for game data sources.

"@
for ($i = 0; $i -lt $texts.Count; $i++) {
    [void]$index.AppendLine().AppendLine("===== [$($i + 1)] =====").AppendLine($texts[$i])
}
$header + $index.ToString()
