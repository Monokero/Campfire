#Requires -Version 7.2
# Self-contained Win32 smoke test. No game, input injection, or desktop capture.
param([string]$Bin = 'target/release', [string]$OutputDirectory = '', [switch]$AllMaps, [switch]$ProfilesOnly)
$ErrorActionPreference = 'Stop'
$fixture = Join-Path (Get-Location) ('.tools\checklist-qa-' + [guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($fixture)
$bmp = Join-Path $fixture 'panel.bmp'
$log = Join-Path $fixture 'preview.log'
[IO.File]::WriteAllText($log, '')
$exe = Join-Path $fixture 'campfire-core.exe'
Copy-Item -LiteralPath (Join-Path $Bin 'campfire-core.exe') -Destination $exe
Copy-Item -LiteralPath (Join-Path $Bin 'campfire.exe') -Destination $fixture
if (!$OutputDirectory) { $OutputDirectory = $fixture }
[void][IO.Directory]::CreateDirectory($OutputDirectory)

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class ChecklistProbe {
    [StructLayout(LayoutKind.Sequential)] public struct Bounds {public int x,y,right,bottom;}
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr parent, IntPtr prev,string name,string title);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd,out int pid);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hwnd,out Bounds rect);
    [DllImport("user32.dll")] static extern int GetWindowLongW(IntPtr hwnd,int index);
    [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr hwnd,uint msg,IntPtr w,int l);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr hwnd,uint msg,int w,int l);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr mode);
    public static IntPtr Find(int process) {
        IntPtr h=IntPtr.Zero;
        while((h=FindWindowEx(IntPtr.Zero,h,"CampfireChecklist",null))!=IntPtr.Zero) {
            int pid;
            GetWindowThreadProcessId(h, out pid);
            if(pid==process) return h;
        }
        return IntPtr.Zero;
    }
    public static Bounds Rect(IntPtr h) {
        Bounds r;
        if(!GetWindowRect(h,out r)) throw new Exception("Window closed");
        return r;
    }
    public static bool NonActivating(IntPtr h) {
        // WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST
        return (GetWindowLongW(h,-20) & 0x08000088)==0x08000088;
    }
    public static bool PassThrough(IntPtr h) {
        return (GetWindowLongW(h,-20) & 0x20) != 0;
    }
}
'@

function Wait-Check([string]$reason, [scriptblock]$condition) {
    for ($i=0; $i -lt 60; $i++) {
        if ($daemon.HasExited) {throw 'Test daemon exited'}
        if (& $condition) {return}
        Start-Sleep -Milliseconds 100
    }
    throw "Timed out: $reason"
}
function Test-Height([int]$height) {
    if ($daemon.HasExited -or [ChecklistProbe]::Find($daemon.Id) -ne $window) {throw 'Lost QA window'}
    $r = [ChecklistProbe]::Rect($window)
    if ([ChecklistProbe]::IsWindowVisible($window)) {throw 'QA must stay hidden'}
    if ($height -eq 1) {return $r.bottom-$r.y -eq 1}
    $dpi = [ChecklistProbe]::GetDpiForWindow($window)
    return ($r.bottom-$r.y) -eq [math]::Floor(($height*$dpi+48)/96) -and
        ($r.right-$r.x) -eq [math]::Floor((224*$dpi+48)/96)
}
function Add-TestArea($area,$name) {
    $script:lastFrame = [IO.File]::GetLastWriteTimeUtc($bmp)
    $tick = [Environment]::TickCount64
    $lines = "2026/12/19 11:22:00 $tick c0de0000 [DEBUG Client 123] Generating level 21 area ""$area"" with seed 0"
    $lines += [Environment]::NewLine + "2026/12/19 11:22:00 $tick c0de0000 [INFO Client 123] [LOADING SCREEN] ($name) Duration = 1.25 seconds" + [Environment]::NewLine
    [IO.File]::AppendAllText($log,$lines)
}
function Send-PanelEvent([int]$message,[int]$x,[int]$y) {
    if ($daemon.HasExited -or [ChecklistProbe]::Find($daemon.Id) -ne $window) {throw 'Lost QA window'}
    $scale = [ChecklistProbe]::GetDpiForWindow($window) / 96.0
    $location = ([int]($x*$scale)) -bor ([int]($y*$scale) -shl 16)
    if (![ChecklistProbe]::PostMessageW($window,$message,([int]($message -ne 0x202)),$location)) {throw 'Panel click failed'}
}
function Send-RowClick([int]$at) {
    Send-PanelEvent 0x201 89 $at
    Send-PanelEvent 0x202 89 $at
}
function Get-Marks {
    (& $exe --status | ConvertFrom-Json).campaign.marks
}
function Send-Action($type,$value) {
    $json = @{type=$type;value=$value} | ConvertTo-Json -Compress
    if ($PSVersionTable.PSVersion -lt [Version]'7.3' -or $PSNativeCommandArgumentPassing -eq 'Legacy') {
        $json = $json.Replace('"','\"')
    }
    $response = & $exe --send $json | ConvertFrom-Json
    if (!$response) { throw "No snapshot after $type" }
    return $response
}
function Save-Panel([string]$name) {
    # Win32 DC handles are process-local. Hidden mode renders the panel to a
    # fixture bitmap using its own paint code, never capturing any desktop.
    $r = [ChecklistProbe]::Rect($window)
    Wait-Check "rendered $name" {
        if ([IO.File]::GetLastWriteTimeUtc($bmp) -le $script:lastFrame) { return $false }
        # Wait for Windows to finish replacing the preceding frame.
        try { $stream = [IO.MemoryStream]::new([IO.File]::ReadAllBytes($bmp)) }
        catch [IO.IOException] { return $false }
        try {
            $surface = [Drawing.Bitmap]::FromStream($stream)
            try {
                if ($surface.Width -ne $r.right-$r.x -or $surface.Height -ne $r.bottom-$r.y) { return $false }
                if ($surface.GetPixel(6,6).R -eq 0) { throw 'Panel was not painted' }
                $surface.Save((Join-Path $OutputDirectory "$name.png"),[Drawing.Imaging.ImageFormat]::Png)
                return $true
            } finally { $surface.Dispose() }
        } finally { $stream.Dispose() }
    }
}

Write-Host $fixture
Add-TestArea 'G2_4_1' '克斯'
$dpiMode = [ChecklistProbe]::SetThreadDpiAwarenessContext([IntPtr](-4))
$oldEnv = @{}
$daemon = $null
try {
    foreach ($key in 'CAMPFIRE_DATA_DIR','CAMPFIRE_OVERLAY_PREVIEW','CAMPFIRE_POE2_LOG','CAMPFIRE_UPDATES') {
        $oldEnv[$key] = [Environment]::GetEnvironmentVariable($key)
    }
    $env:CAMPFIRE_DATA_DIR = $fixture
    $env:CAMPFIRE_OVERLAY_PREVIEW = 'hidden'
    $env:CAMPFIRE_POE2_LOG = $log
    $env:CAMPFIRE_UPDATES = 'off'
    $daemon = Start-Process -FilePath $exe -WindowStyle Hidden -PassThru
    Wait-Check 'window owner' { [ChecklistProbe]::Find($daemon.Id) -ne [IntPtr]::Zero }
    $window = [ChecklistProbe]::Find($daemon.Id)
    Wait-Check 'history' {(& $exe --status | ConvertFrom-Json).sensing.historical}
    Start-Sleep -Milliseconds 220
    if (!(Test-Height 1) -or ![ChecklistProbe]::NonActivating($window)) {throw 'Initial size/style'}
    if ([ChecklistProbe]::SendMessageW($window, 0x21, [IntPtr]::Zero, 0).ToInt64() -ne 3) {throw 'Expected MA_NOACTIVATE'}
    if ($ProfilesOnly) {
        # Keep the real pointer untouched. Only the hidden window of this
        # private daemon receives the synthetic down/up pair.
        function Add-ProfileLogin([string]$name) {
            $tick = [Environment]::TickCount64
            $prefix = "2026/12/19 11:22:05 $tick c0de0000 [INFO Client 123] "
            $rows = @('Connected to example.invalid')
            if ($name) { $rows += ": $name 被击败了。",": $name 被 虚拟首领 击败了。" }
            $text = ($rows | ForEach-Object { $prefix + $_ + [Environment]::NewLine }) -join ''
            [IO.File]::AppendAllText($log,$text)
        }
        function Get-ActiveProfile {
            $campaign = (& $exe --status | ConvertFrom-Json).campaign
            if ($campaign.identity -eq 'matched') { return $campaign.profiles[$campaign.profile - 1].name }
        }
        Add-ProfileLogin '虚构甲'
        Wait-Check 'first actor' { (Get-ActiveProfile) -eq '虚构甲' }
        Add-TestArea 'G2_4_1' '克斯'
        Wait-Check 'actor one' { Test-Height 88 }
        Save-Panel 'first'
        Send-PanelEvent 0x201 80 45
        Add-ProfileLogin '虚构乙'
        Wait-Check 'second actor' { (Get-ActiveProfile) -eq '虚构乙' }
        Wait-Check 'no stale panel' { Test-Height 1 }
        Add-TestArea 'G2_4_1' '克斯'
        Wait-Check 'actor two, same location' { Test-Height 88 }
        Send-PanelEvent 0x202 80 45
        Start-Sleep -Milliseconds 400
        if ((Get-Marks).queen) { throw 'Stale release crossed characters' }
        Send-RowClick 45
        Wait-Check 'actor two accepted new click' { (Get-Marks).queen -eq 'done' }
        Start-Sleep -Milliseconds 500
        Save-Panel 'second'
        Add-ProfileLogin ''
        Wait-Check 'unconfirmed login' { (& $exe --status | ConvertFrom-Json).campaign.locked }
        Add-TestArea 'G2_4_1' '克斯'
        Start-Sleep -Milliseconds 650
        if (!(Test-Height 1)) { throw 'Panel remained active without identity' }
        Add-ProfileLogin '虚构甲'
        Wait-Check 'back on first actor' { (Get-ActiveProfile) -eq '虚构甲' }
        if ((Get-Marks).queen) { throw 'Marks bled into first actor' }
        Write-Host 'PASS: hidden panel A down, switch to B, same-map B up rejected, fresh B click, identity lock and A recovery'
        return
    }
    Add-TestArea 'G2_12' '无畏战车'
    Wait-Check 'brief route notice' {Test-Height 32}
    $duration = [Diagnostics.Stopwatch]::StartNew()
    Save-Panel 'quiet'
    $info = (& $exe --status | ConvertFrom-Json).overlay
    if ($info.reason -ne 'quiet' -or $info.pending -or $info.filtered -or ![ChecklistProbe]::PassThrough($window)) {
        throw 'Notice must have no rows and allow clicks to pass through'
    }
    Send-RowClick 16
    Wait-Check 'notice expired automatically' {Test-Height 1}
    if ($duration.ElapsedMilliseconds -lt 3300 -or $duration.ElapsedMilliseconds -gt 4800) {throw 'Wrong notice duration'}
    Write-Host "PASS: noninteractive route notice disappeared after $($duration.ElapsedMilliseconds) ms"
    Add-TestArea 'G2_12' '无畏战车'
    Start-Sleep -Milliseconds 650
    if (!(Test-Height 1)) { throw 'Duplicate notice during cooldown' }
    Add-TestArea 'G3_17' '暗胧殿堂'
    Wait-Check 'next chapter notice' {Test-Height 32}
    Save-Panel 'quiet-third'
    Add-TestArea 'G3_town' '金字塔营地'
    Wait-Check 'town interrupts notice' {Test-Height 1}
    if ((& $exe --status | ConvertFrom-Json).overlay.reason -ne 'town') {throw 'Act three town was not recognized'}
    Add-TestArea 'G3_1' '飞沙沼泽'
    Wait-Check 'third chapter default currency and gem' {Test-Height 88}
    Save-Panel 'marsh'
    Add-TestArea 'G3_3' '丛林废墟'
    Wait-Check 'third chapter permanent' {Test-Height 62}
    Save-Panel 'jungle'
    Add-TestArea 'G2_4_1' '克斯'
    Wait-Check 'two pending' {Test-Height 88}
    if ([ChecklistProbe]::PassThrough($window)) { throw 'Checklist remained noninteractive' }
    Save-Panel 'two'
    $before = [ChecklistProbe]::Rect($window)
    Send-PanelEvent 0x201 20 15
    Send-PanelEvent 0x200 75 33
    Send-PanelEvent 0x202 20 15
    Wait-Check 'drag' {([ChecklistProbe]::Rect($window)).x -gt $before.x}
    $dragged = ([ChecklistProbe]::Rect($window)).y
    Send-RowClick 16
    Wait-Check 'fold' {Test-Height 32}
    Save-Panel 'folded'
    if (([ChecklistProbe]::Rect($window)).y -ne $dragged) {throw 'Header moved during collapse'}
    Start-Sleep -Milliseconds 350
    Send-RowClick 16
    Wait-Check 'expand' {Test-Height 88}
    $script:lastFrame = [IO.File]::GetLastWriteTimeUtc($bmp)
    Send-RowClick 45
    Wait-Check 'queen checked' {(Get-Marks).queen -eq 'done'}
    Start-Sleep -Milliseconds 600
    Save-Panel 'undo'
    if ((Get-Marks).kabala) {throw 'Wrong row touched'}
    Send-RowClick 45
    Wait-Check 'queen undone' {!(Get-Marks).queen}
    Start-Sleep -Milliseconds 450
    Send-RowClick 45
    Send-RowClick 45
    Wait-Check 'queen done once' {(Get-Marks).queen -eq 'done'}
    Start-Sleep -Milliseconds 300
    Send-RowClick 71
    Wait-Check 'both done' { $m = Get-Marks; $m.queen -eq 'done' -and $m.kabala -eq 'done' }
    $time = [Diagnostics.Stopwatch]::StartNew()
    Wait-Check 'hide after undo interval' {Test-Height 1}
    if ($time.ElapsedMilliseconds -lt 4300) {throw 'Last undo expired too early'}
    Write-Host "Last undo hidden after $($time.ElapsedMilliseconds) ms from observed mark"
    Add-TestArea 'G2_6' '巨人之谷'
    Wait-Check 'one linked goal' {Test-Height 62}
    Save-Panel 'linked'
    Add-TestArea 'G1_10' '盘根幽穴'
    Wait-Check 'unlisted route notice' {Test-Height 32}
    if ((& $exe --status | ConvertFrom-Json).overlay.reason -ne 'unlisted') {throw 'Expected a route-only map'}
    if (![ChecklistProbe]::PassThrough($window)) { throw 'Route notice must be noninteractive' }
    Save-Panel 'route'
    Add-TestArea 'G2_8' '德莎尔'
    Wait-Check 'Deshar permanent and two recommended' {Test-Height 114}
    Save-Panel 'deshar'
    Send-PanelEvent 0x201 80 45
    Add-TestArea 'G2_town' '阿杜拉的商队'
    Wait-Check 'town' {Test-Height 1}
    Send-PanelEvent 0x202 80 45
    if ((Get-Marks).letter) {throw 'Stale click was accepted'}

    Add-TestArea 'G2_8' '德莎尔'
    Wait-Check 'field' {Test-Height 114}
    $away = Join-Path $fixture 'rotated.log'
    [IO.File]::Move($env:CAMPFIRE_POE2_LOG, $away)
    Wait-Check 'missing log' {Test-Height 1}
    [IO.File]::Move($away, $env:CAMPFIRE_POE2_LOG)
    Wait-Check 'reconnected history' {(& $exe --status | ConvertFrom-Json).sensing.status -eq 'watching'}
    if (!(Test-Height 1)) {throw 'Historical replay must not show panel'}
    Add-TestArea 'G2_8' '德莎尔'
    Wait-Check 'fresh visit' {Test-Height 114}
    Send-PanelEvent 0x201 80 45
    $second = Send-Action 'profile' '2'
    Wait-Check 'profile invalidation' {Test-Height 1}
    Send-PanelEvent 0x202 80 45
    if ($second.campaign.profile -ne 2 -or (Get-Marks).queen -or (Get-Marks).letter) {throw 'Profiles crossed'}
    Add-TestArea 'G2_4_1' '克斯'
    Wait-Check 'profile 2 unmarked' {Test-Height 88}
    [void](Send-Action 'mark' 'queen:skipped')
    Wait-Check 'skipped' {Test-Height 62}
    Save-Panel 'remaining'
    $prior = [IO.File]::GetLastWriteTimeUtc($bmp)
    [void](Send-Action 'mark' 'kabala:pending')
    Wait-Check 'replaced row token' {[IO.File]::GetLastWriteTimeUtc($bmp) -gt $prior}
    Send-RowClick 45
    Wait-Check 'pending checked' {(Get-Marks).kabala -eq 'done'}
    Start-Sleep -Milliseconds 400
    Send-RowClick 45
    Wait-Check 'restore pending' {(Get-Marks).kabala -eq 'pending'}
    [void](Send-Action 'profile' '1')
    Wait-Check 'profile 1 restored' {Test-Height 1}
    Add-TestArea 'G1_11' '猎场'
    Wait-Check 'three Hunting Grounds rows' {Test-Height 114}
    Save-Panel 'hunting'
    $script:lastFrame = [IO.File]::GetLastWriteTimeUtc($bmp)
    Send-RowClick 71
    Wait-Check 'ritual only' {(Get-Marks).'hunting-ritual' -eq 'done'}
    $state = & $exe --status | ConvertFrom-Json
    if ($state.campaign.marks.crow -or $state.campaign.marks.'hunting-dryad' -or
        $state.campaign.next -ne 'crow' -or $state.overlay.pending -ne 2) {throw 'Ritual affected another row'}
    Save-Panel 'hunting-undo'
    Send-RowClick 97
    Wait-Check 'both gems' {(Get-Marks).'hunting-dryad' -eq 'done'}
    $m = Get-Marks
    if ($m.crow -or $m.'hunting-ritual' -ne 'done') {throw 'Dryad affected another row'}
    Send-RowClick 45
    Wait-Check 'crow' {(Get-Marks).crow -eq 'done'}
    Send-RowClick 71
    Wait-Check 'ritual undone independently' {!(Get-Marks).'hunting-ritual'}
    $m = Get-Marks
    if ($m.crow -ne 'done' -or $m.'hunting-dryad' -ne 'done') {throw 'Undo affected another row'}
    # Changing the filter must dismiss even an undo chip in the hidden group.
    [void](Send-Action 'mark' 'crow:done')
    [void](Send-Action 'overlay_priority' 'recommended:off')
    Wait-Check 'no empty panel after filtering' {Test-Height 1}
    $info = (& $exe --status | ConvertFrom-Json).overlay
    if ($info.reason -ne 'filtered' -or $info.filtered -ne 1 -or $info.pending -ne 0) {throw 'Filtered count'}
    [void](Send-Action 'overlay_priority' 'optional:on')
    [void](Send-Action 'overlay_priority' 'exploration:on')
    Add-TestArea 'G1_7' '永恒园林'
    Wait-Check 'exploration without recommended rows' {Test-Height 62}
    # Press a row, change the visible rows under it, then release on the new row.
    Send-PanelEvent 0x201 80 45
    [void](Send-Action 'overlay_priority' 'recommended:on')
    Wait-Check 'all four rows' {Test-Height 140}
    Send-PanelEvent 0x202 80 45
    Save-Panel 'cemetery'
    Start-Sleep -Milliseconds 300
    $m = Get-Marks
    if ($m.hood -or $m.lachlann -or $m.'ruin-ring') {throw 'Stale filtered click was accepted'}
    [void](Send-Action 'overlay_priority' 'recommended:off')
    & $exe --stop | Out-Null
    if (!$daemon.WaitForExit(4000) -or [ChecklistProbe]::Find($daemon.Id) -ne [IntPtr]::Zero) {throw 'Window survived exit'}
    $daemon = Start-Process -FilePath $exe -WindowStyle Hidden -PassThru
    Wait-Check 'restart' { [ChecklistProbe]::Find($daemon.Id) -ne [IntPtr]::Zero }
    $window = [ChecklistProbe]::Find($daemon.Id)
    $stored = Get-Marks
    if ($stored.queen -ne 'done' -or $stored.kabala -ne 'done') {throw 'Progress lost on restart'}
    if ($stored.crow -ne 'done' -or $stored.'hunting-dryad' -ne 'done' -or $stored.'hunting-ritual') {throw 'Hunting progress lost'}
    $p = (& $exe --status | ConvertFrom-Json).overlay.priorities
    if ($p.recommended -ne $false -or !$p.optional -or !$p.exploration) {throw 'Lost category settings'}
    [void](Send-Action 'overlay_priority' 'recommended:on')
    [void](Send-Action 'overlay_priority' 'optional:off')
    [void](Send-Action 'overlay_priority' 'exploration:off')
    Add-TestArea 'G2_4_1' '克斯'
    Wait-Check 'fresh completed map' { (& $exe --status | ConvertFrom-Json).location -eq 'field' }
    Start-Sleep -Milliseconds 220
    if (!(Test-Height 1)) {throw 'No remaining tasks'}
    if ($AllMaps) {
        [void](Send-Action 'profile' '3')
        [void](Send-Action 'overlay_priority' 'optional:on')
        [void](Send-Action 'overlay_priority' 'exploration:on')
        $maps = (Get-Content -LiteralPath (Join-Path $PSScriptRoot '../data/poe2-cn.json') -Raw | ConvertFrom-Json).maps
        $count = 0
        foreach ($map in ($maps | Where-Object { $_.rewards.Count -gt 0 })) {
            $ids = if ($map.rewards | Where-Object { $_.overlayIds }) { $map.ids } else { $map.ids[0] }
            foreach ($id in $ids) {
                $rows = @($map.rewards | Where-Object { !$_.overlayIds -or $_.overlayIds -ccontains $id })
                $beforeEvents = (& $exe --status | ConvertFrom-Json).sensing.events
                Add-TestArea $id $map.name
                # Different instances can share the same area name and height.
                Wait-Check "fresh visit $id" {
                    $state = & $exe --status | ConvertFrom-Json
                    $state.sensing.events -gt $beforeEvents -and $state.sensing.area -eq $map.name
                }
                if (!$rows.Count) {
                    Wait-Check "restricted $id" {Test-Height 1}
                    if ((& $exe --status | ConvertFrom-Json).overlay.reason -ne 'restricted') {throw "Wrong reason for $id"}
                    continue
                }
                Wait-Check "area $id" {Test-Height (36 + 26 * $rows.Count)}
                Save-Panel ("map-" + $rows[0].key)
            }
            $count++
        }
        Write-Host "PASS: $count reward maps, all categories"
        Add-TestArea 'G2_3' '哈拉尼之门'
        Wait-Check 'Zarka pending' {Test-Height 62}
        Save-Panel 'halani-before'
        $script:lastFrame = [IO.File]::GetLastWriteTimeUtc($bmp)
        Send-RowClick 45
        Wait-Check 'Zarka checked' {(Get-Marks).'halani-zarka' -eq 'done'}
        Start-Sleep -Milliseconds 350
        Save-Panel 'halani-undo'
        Add-TestArea 'G2_3a' '哈拉尼之门'
        Wait-Check 'no undo in another instance' {Test-Height 1}
        Add-TestArea 'G2_3' '哈拉尼之门'
        Wait-Check 'Zarka not offered again' {(& $exe --status | ConvertFrom-Json).overlay.reason -eq 'empty'}
        if (!(Test-Height 1)) {throw 'Completed Zarka item returned'}
        Write-Host 'PASS: Halani Gates battle area only, checked without duplicates'
    }
    Write-Host 'PASS: hidden daemon-only panel, history, non-activation, drag, fold, expand, mark, undo, double-click, timeout, linked goals, no tasks, town, log rotation, profiles, skip, pending, persistence and exit'
} finally {
    try {
        if ($daemon -and !$daemon.HasExited) {
            & $exe --stop | Out-Null
            if (!$daemon.WaitForExit(4000)) {throw 'QA daemon did not exit'}
        }
    } finally {
        foreach ($key in $oldEnv.Keys) { [Environment]::SetEnvironmentVariable($key,$oldEnv[$key]) }
        [void][ChecklistProbe]::SetThreadDpiAwarenessContext($dpiMode)
    }
}
