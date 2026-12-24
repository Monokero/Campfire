// Offline Windows demo host. Built by package-preview.ps1 as a GUI executable.
// No game process, default profile, network client or global input hook is involved.
using System;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Windows.Forms;

[assembly: System.Reflection.AssemblyTitle("篝火 · 克斯清单演示")]
[assembly: System.Reflection.AssemblyProduct("Campfire")]
[assembly: System.Reflection.AssemblyVersion(PreviewVersion.FileVersion)]
[assembly: System.Reflection.AssemblyInformationalVersion(KethDemo.Version)]

internal static class KethDemo
{
    internal const string Version = PreviewVersion.Product;
    private static readonly string Root = AppDomain.CurrentDomain.BaseDirectory;
    private static readonly string Core = Path.Combine(Root, "campfire-core.exe");
    private static readonly string Temp = Path.GetFullPath(Path.GetTempPath());
    private static readonly string Folder = Path.Combine(Temp, "Campfire-Keth-" + Guid.NewGuid().ToString("N"));
    private static readonly string Log = Path.Combine(Folder, "preview.log");
    private static readonly Encoding Utf8 = new UTF8Encoding(false);

    [DllImport("kernel32.dll")]
    private static extern ulong GetTickCount64();

    private static Process Start(string args, bool test)
    {
        var info = new ProcessStartInfo(Core, args) {
            WorkingDirectory = Root, UseShellExecute = false,
            CreateNoWindow = true, WindowStyle = ProcessWindowStyle.Hidden
        };
        if (args.Length > 0) {
            info.RedirectStandardOutput = true;
            info.StandardOutputEncoding = Utf8;
        }
        // Scope every CLI call, including --stop, to this invocation's own endpoint.
        info.EnvironmentVariables["CAMPFIRE_DATA_DIR"] = Folder;
        info.EnvironmentVariables["CAMPFIRE_POE2_LOG"] = Log;
        info.EnvironmentVariables["CAMPFIRE_OVERLAY_PREVIEW"] = test ? "hidden" : "1";
        info.EnvironmentVariables["CAMPFIRE_UPDATES"] = "off";
        info.EnvironmentVariables["CAMPFIRE_DEMO_CHILD"] = "1";
        return Process.Start(info);
    }

    private static string Query(string command, bool test)
    {
        using (var cli = Start(command, test)) {
            var response = cli.StandardOutput.ReadToEndAsync();
            if (!cli.WaitForExit(4000) || cli.ExitCode != 0 || !response.Wait(1000)) return "";
            return response.Result;
        }
    }

    private static bool Ready(Process child, bool test, bool inMap)
    {
        var timer = Stopwatch.StartNew();
        while (!child.HasExited && timer.ElapsedMilliseconds < 12000) {
            Thread.Sleep(120);
            if (!File.Exists(Path.Combine(Folder, "endpoint.json"))) continue;
            var state = Query("--status", test);
            if (!state.Contains("\"status\":\"watching\"")) continue;
            if (!state.Contains("\"voice\":false") || !state.Contains("\"update\":\"off\"")) return false;
            if (!inMap || (state.Contains("\"area\":\"克斯\"") && state.Contains("\"historical\":false")
                && state.Contains("\"location\":\"field\"") && !state.Contains("\"reason\":\"unavailable\""))) return true;
        }
        return false;
    }

    private static void EnterKeth()
    {
        // The watcher ignores pre-existing lines and requires a recent uptime.
        var prefix = DateTime.Now.ToString("yyyy/MM/dd HH:mm:ss", CultureInfo.InvariantCulture)
            + " " + GetTickCount64().ToString(CultureInfo.InvariantCulture) + " c0de0000 ";
        File.AppendAllText(Log,
            prefix + "[DEBUG Client 123] Generating level 21 area \"G2_4_1\" with seed 0\r\n" +
            prefix + "[INFO Client 123] [LOADING SCREEN] (克斯) Duration = 1.25 seconds\r\n", Utf8);
    }

    private static bool TwoRowsPainted(Process child)
    {
        var bmp = Path.Combine(Folder, "panel.bmp");
        for (int i = 0; i < 50 && !child.HasExited; i++) {
            if (File.Exists(bmp)) {
                // Only the hidden panel's offscreen surface. No desktop capture.
                var bytes = File.ReadAllBytes(bmp);
                if (bytes.Length < 54 || bytes[0] != 'B' || bytes[1] != 'M') return false;
                int width = BitConverter.ToInt32(bytes, 18), height = BitConverter.ToInt32(bytes, 22);
                return width > 0 && height > 0 && Math.Abs(width * 88 - height * 224) < 224;
            }
            Thread.Sleep(100);
        }
        return false;
    }

    private static int Run(EventWaitHandle stop, EventWaitHandle ready, bool test, Process owner)
    {
        if (!File.Exists(Core) || FileVersionInfo.GetVersionInfo(Core).ProductVersion != Version) return 11;
        if (Directory.Exists(Folder)) return 12;
        Directory.CreateDirectory(Folder);
        using (File.Open(Log, FileMode.CreateNew, FileAccess.Write)) { }
        using (var child = Start("", test)) {
            try {
                if (!Ready(child, test, false)) return 13;
                EnterKeth();
                if (!Ready(child, test, true)) return 14;
                if (test && !TwoRowsPainted(child)) return 15;
                if (stop == null) return 0;
                ready.Set();
                while (!child.WaitForExit(250)) {
                    // A preview opened inside the workbench belongs to its
                    // background session, even after the workbench is closed.
                    if (stop.WaitOne(0) || (owner != null && owner.HasExited)) break;
                }
                return 0;
            } finally {
                if (!child.HasExited) {
                    Query("--stop", test);
                    if (!child.WaitForExit(5000)) throw new TimeoutException();
                }
                // Never recurse or follow a directory link during cleanup.
                if ((File.GetAttributes(Folder) & FileAttributes.ReparsePoint) == 0) {
                    foreach (var file in new[] { "preview.log", "daemon.lock", "endpoint.json",
                        "poe2-progress-v1.json", "poe2-progress-v1.json.tmp",
                        "poe2-progress-v2.json", "poe2-progress-v2.json.tmp",
                        "poe2-progress-v3.json", "poe2-progress-v3.json.tmp",
                        "checklist-priorities-v1.json", "checklist-priorities-v1.json.tmp",
                        "checklist-window-v1.json",
                        "panel.bmp", "panel.tmp", "checklist-off" })
                        File.Delete(Path.Combine(Folder, file));
                    Directory.Delete(Folder, false);
                }
            }
        }
    }

    [STAThread]
    private static int Main(string[] args)
    {
        bool test = args.Length == 1 && args[0] == "--self-test";
        bool hidden = args.Length == 1 && args[0] == "--start-hidden";
        bool workbench = hidden || (args.Length == 1 && args[0] == "--start");
        if (args.Length != 0 && !test && !workbench) return 2;
        int result;
        try {
            if (test) return Run(null, null, true, null);
            string name = @"Local\Campfire.KethDemo." + Version;
            int parent = 0;
            if (workbench && !int.TryParse(Environment.GetEnvironmentVariable("CAMPFIRE_DEMO_PARENT"),
                NumberStyles.None, CultureInfo.InvariantCulture, out parent)) return 2;
            if (hidden) name += ".hidden." + parent.ToString(CultureInfo.InvariantCulture);
            // Double-clicking again signals this demo host only, even if the panel has folded away.
            bool created;
            using (var stop = new EventWaitHandle(false, EventResetMode.ManualReset, name, out created)) {
                // Workbench starts are idempotent. Only a second explicit standalone launch toggles.
                if (!created) { if (!workbench) stop.Set(); return 0; }
                using (var owner = workbench ? Process.GetProcessById(parent) : null)
                using (var ready = new EventWaitHandle(false, EventResetMode.ManualReset, name + ".ready"))
                    result = Run(stop, ready, hidden, owner);
            }
        } catch (Exception) { result = 16; }
        if (!test && !workbench && result != 0)
            MessageBox.Show("请将本版所有文件完整解压到同一个文件夹后再试。错误码 " + result,
                "克斯清单演示", MessageBoxButtons.OK, MessageBoxIcon.Warning);
        return result;
    }
}
