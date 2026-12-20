#Requires -Version 7.2
#Requires -PSEdition Core
param([switch]$SkipBuild, [string]$BinDir = 'portable')
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $root

$repo = 'Monokero/Campfire'
$hostRepo = "github.com/$repo"
$version = (Get-Content -Raw -LiteralPath package.json | ConvertFrom-Json).version
if ($version -cnotmatch '\A(0|[1-9][0-9]{0,7})(\.(0|[1-9][0-9]{0,7})){2}\z') {
    throw 'Expected a stable x.y.z version.'
}
$tag = "v$version"

function Get-GitOutput {
    $result = & git @args
    if ($LASTEXITCODE) { throw "Git command failed ($LASTEXITCODE)." }
    $result
}

function Get-GitHubOutput {
    $result = & gh @args
    if ($LASTEXITCODE) { throw "GitHub CLI failed ($LASTEXITCODE). Inspect existing tags and drafts before retrying." }
    $result
}

function Assert-PublicMain([string] $Expected) {
    if ((Get-GitOutput branch --show-current) -cne 'main' -or
        (Get-GitOutput rev-parse HEAD) -cne $Expected -or
        (Get-GitOutput status --porcelain --untracked-files=all)) {
        throw 'Use a clean, committed main checkout.'
    }
    $remoteHead = Get-GitHubOutput api --hostname github.com "repos/$repo/branches/main" --jq '.commit.sha'
    if ($remoteHead -cne $Expected) { throw 'Publish the reviewed main branch to GitHub before releasing.' }
}

# Never publish a branch, legacy history, or local annotated tags as a side effect.
$origins = @(Get-GitOutput remote get-url --push --all origin)
if ($origins.Count -ne 1 -or $origins[0] -notmatch '\A(https://github\.com/|git@github\.com:|ssh://git@github\.com/)Monokero/Campfire(\.git)?/?\z') {
    throw 'Expected a single Monokero/Campfire origin on github.com.'
}
if ((Get-GitOutput rev-parse --is-shallow-repository) -ne 'false') {
    throw 'Use the full public history for the email check.'
}
$head = Get-GitOutput rev-parse HEAD
Assert-PublicMain $head
foreach ($email in (Get-GitOutput log --no-show-signature '--format=%ae%n%ce' HEAD)) {
    if ($email -notmatch '\A([a-z0-9+_.-]+@users\.noreply\.github\.com|noreply@github\.com)\z') {
        throw 'Found an author or committer outside the GitHub noreply address list.'
    }
}
$existing = @(Get-GitHubOutput api --hostname github.com --paginate "repos/$repo/releases?per_page=100" --jq '.[].tag_name')
foreach ($item in $existing) {
    if ($item -eq $tag) { throw "Release or draft $tag already exists." }
    if ($item -match '^v([0-9]+\.[0-9]+\.[0-9]+)$' -and [version]$Matches[1] -ge [version]$version) {
        throw 'Increment the stable release version before publishing.'
    }
}
$tags = @(Get-GitHubOutput api --hostname github.com --paginate "repos/$repo/tags?per_page=100" --jq '.[].name')
if ($tags -contains $tag) { throw "Remote tag $tag already exists. Inspect it before continuing." }

& "$PSScriptRoot/package-release.ps1" -SkipBuild:$SkipBuild -BinDir $BinDir
Assert-PublicMain $head
$files = @('release/Campfire-windows-x64.zip', 'release/latest.json')
$hashes = @{}
foreach ($file in $files) {
    $hashes[(Split-Path -Leaf $file)] = 'sha256:' + (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant()
}

# Point only this lightweight tag at the already-public commit. No force or --tags.
Get-GitOutput -c push.followTags=false push --no-follow-tags origin "$($head):refs/tags/$tag"
$notes = @"
Windows x64 便携版。请下载 Campfire-windows-x64.zip，完整解压到可写目录后打开 campfire.exe。
latest.json 供篝火校验更新，使用时无需单独下载。
本版本完整源码和构建脚本（GPL-3.0-only）
https://github.com/$repo/tree/$tag
"@
Get-GitHubOutput release create $tag @files --repo $hostRepo --draft --verify-tag --target $head --title "篝火 Campfire $tag" --notes $notes

# GitHub computes the digest on receipt. Do not expose a release until both assets match.
$id = Get-GitHubOutput release view $tag --repo $hostRepo --json databaseId --jq '.databaseId'
if ($id -notmatch '^[0-9]+$') { throw 'Could not identify the uploaded draft.' }
$draft = Get-GitHubOutput api --hostname github.com "repos/$repo/releases/$id" | ConvertFrom-Json
if (!$draft.draft -or $draft.tag_name -cne $tag -or $draft.assets.Count -ne 2) {
    throw 'Unexpected release state. Inspect the draft on GitHub.'
}
foreach ($name in $hashes.Keys) {
    $found = @($draft.assets | Where-Object name -CEQ $name)
    if ($found.Count -ne 1 -or $found[0].state -ne 'uploaded' -or $found[0].digest -cne $hashes[$name]) {
        throw "Uploaded $name is missing or different. Inspect the draft."
    }
}
Get-GitHubOutput release edit $tag --repo $hostRepo --draft=false --latest --verify-tag
$published = Get-GitHubOutput api --hostname github.com "repos/$repo/releases/latest" --jq '.tag_name'
if ($published -cne $tag) { throw 'Check which release GitHub marked as latest.' }
Write-Host "Published https://github.com/$repo/releases/tag/$tag"
