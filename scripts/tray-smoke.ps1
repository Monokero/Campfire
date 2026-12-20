param([string] $Bin = 'target/release')
$ErrorActionPreference = 'Stop'
$bin = (Resolve-Path -LiteralPath $bin).Path
$exe = Join-Path $bin 'campfire-core.exe'
$env:CAMPFIRE_DATA_DIR = Join-Path $PWD ('.tools\tray-test-' + [guid]::NewGuid().ToString('N'))
$env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $env:CAMPFIRE_DATA_DIR 'web'
$env:CAMPFIRE_POE2_LOG = 'off'

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;

public static class CampfireTrayTest {
    [DllImport("kernel32.dll")] public static extern uint SetErrorMode(uint mode);
    [StructLayout(LayoutKind.Sequential)]
    struct Identifier { public uint size; public IntPtr window; public uint id; public Guid guid; }
    [StructLayout(LayoutKind.Sequential)]
    struct Rect { public int left, top, right, bottom; }
    [DllImport("shell32.dll")] static extern int Shell_NotifyIconGetRect(ref Identifier id, out Rect rect);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out int pid);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr hwnd, int action);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr hwnd, uint msg, int w, int l);
    [DllImport("user32.dll")] static extern IntPtr SendMessageW(IntPtr hwnd, uint msg, int w, int l);
    [DllImport("user32.dll")] static extern int GetMenuItemID(IntPtr menu, int index);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetMenuString(IntPtr menu, int index, StringBuilder text, int length, int flags);

    public static IntPtr Find(int process, string cls) {
        IntPtr h = IntPtr.Zero;
        while ((h = FindWindowEx(IntPtr.Zero, h, cls, null)) != IntPtr.Zero) {
            int pid;
            GetWindowThreadProcessId(h, out pid);
            if (pid == process) return h;
        }
        return IntPtr.Zero;
    }
    public static int Registered(IntPtr h) {
        var ni = new Identifier { size = (uint)Marshal.SizeOf(typeof(Identifier)), window = h };
        for (ni.id = 1; ni.id <= 8; ni.id++) {
            Rect rect;
            int hr = Shell_NotifyIconGetRect(ref ni, out rect);
            if (hr >= 0) return (int)ni.id;
        }
        return 0;
    }
    public static int Item(IntPtr popup, int index, out string label) {
        IntPtr menu = SendMessageW(popup, 0x1e1, 0, 0); // MN_GETHMENU
        var text = new StringBuilder(100);
        GetMenuString(menu, index, text, text.Capacity, 0x400);
        label = text.ToString();
        return GetMenuItemID(menu, index);
    }
}
'@

function Wait-ForCheck($name, [scriptblock]$check) {
    for ($i=0; $i -lt 65; $i++) {
        if ($daemon.HasExited) { throw "Daemon exited early ($($daemon.ExitCode))" }
        $result = & $check
        if ($result -and !($result -is [IntPtr] -and $result -eq [IntPtr]::Zero)) { return $result }
        Start-Sleep -Milliseconds 120
    }
    throw "Timeout waiting for $name"
}
function Get-TestWindow {
    $children = @(Get-CimInstance Win32_Process -Filter "Name='campfire.exe' AND ParentProcessId=$($daemon.Id)")
    if ($children.Count -gt 1) { throw 'Duplicate UI' }
    if ($children.Count -eq 1) {
        $process = Get-Process -Id $children[0].ProcessId -ErrorAction SilentlyContinue
        # WebView2 can briefly expose an untitled helper HWND before the workbench.
        if ($process -and $process.MainWindowTitle -like '*Campfire') { return $process }
    }
}
# The tray-icon 0.27 Windows callback is 6002. Send only to this isolated daemon.
function Send-TestClick([int]$eventId) {
    if (![CampfireTrayTest]::PostMessageW($h, 6002, $uid, $eventId)) { throw 'Callback failed' }
}
function Invoke-TestMenu([int]$index) {
    Send-TestClick 0x205
    $popup = Wait-ForCheck 'context menu' { [CampfireTrayTest]::Find($daemon.Id, '#32768') }
    $label = ''
    $cmd = [CampfireTrayTest]::Item($popup, $index, [ref]$label)
    [void][CampfireTrayTest]::PostMessageW($h, 0x1f, 0, 0)
    Wait-ForCheck 'menu closed' { [CampfireTrayTest]::Find($daemon.Id, '#32768') -eq [IntPtr]::Zero } | Out-Null
    if ($cmd -le 0 -or !$label) { throw "Missing menu item $index" }
    Write-Host "Menu $index $label"
    [void][CampfireTrayTest]::PostMessageW($h, 0x111, $cmd, 0)
    return $label
}
function Get-TestStatus {
    (& $exe --status | ConvertFrom-Json)
}
# Report loader failures as exit codes in this test process tree.
$priorMode = [CampfireTrayTest]::SetErrorMode(3)
$daemon = Start-Process -FilePath $exe -WindowStyle Hidden -PassThru
try {
    $h = Wait-ForCheck 'tray owner' { [CampfireTrayTest]::Find($daemon.Id, 'tray_icon_app') }
    $uid = Wait-ForCheck 'Shell registration' { [CampfireTrayTest]::Registered($h) }
    Write-Host "Tray HWND $h ID $uid"
    Send-TestClick 0x202
    Send-TestClick 0x202
    $app = Wait-ForCheck 'tray open' { Get-TestWindow }
    Write-Host "Opened $($app.Id)"
    $window = $app.MainWindowHandle
    [void][CampfireTrayTest]::ShowWindowAsync($window, 6)
    Wait-ForCheck 'minimize' { [CampfireTrayTest]::IsIconic($window) } | Out-Null
    Send-TestClick 0x202
    Wait-ForCheck 'restore' { ![CampfireTrayTest]::IsIconic($window) } | Out-Null
    if ((Get-TestWindow).Id -ne $app.Id) { throw 'Main window changed' }
    if (!$app.CloseMainWindow() -or !$app.WaitForExit(5000)) { throw 'UI close failed' }
    if (!(Get-TestStatus)) { throw 'No background daemon' }
    Write-Host 'Restored, then closed UI with background still active'
    $mute = Invoke-TestMenu 1
    Wait-ForCheck 'mute' { (Get-TestStatus).muted } | Out-Null
    $unmute = Invoke-TestMenu 1
    if ($mute -eq $unmute) { throw 'Menu text did not update' }
    Wait-ForCheck 'unmute' { (Get-TestStatus).muted -eq $false } | Out-Null
    Invoke-TestMenu 0 | Out-Null
    $new = Wait-ForCheck 'reopen' { Get-TestWindow }
    Write-Host "Reopened $($new.Id)"
    Invoke-TestMenu 3 | Out-Null
    if (!$daemon.WaitForExit(5000) -or !$new.WaitForExit(5000)) { throw 'Exit failed' }
    Write-Host 'PASS - tray registration, open, restore, close, mute, unmute, reopen, quit'
} finally {
    if (!$daemon.HasExited) {
        $window = Get-TestWindow
        if ($window) {
            [void]$window.CloseMainWindow()
            [void]$window.WaitForExit(3500)
        }
        & $exe --stop | Out-Null
        [void]$daemon.WaitForExit(2500)
    }
    [void][CampfireTrayTest]::SetErrorMode($priorMode)
}
