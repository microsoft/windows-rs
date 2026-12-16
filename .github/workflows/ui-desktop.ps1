# Temporary: reports the interactive desktop for ui.yml. Remove before merging.
param([string]$label)

Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Text;

public static class Desktop {
    delegate bool EnumProc(IntPtr hwnd, IntPtr lparam);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] static extern int GetWindowLongW(IntPtr h, int i);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);

    public static string Describe(IntPtr h) {
        var title = new StringBuilder(256); GetWindowTextW(h, title, 256);
        var cls = new StringBuilder(256); GetClassNameW(h, cls, 256);
        uint pid; GetWindowThreadProcessId(h, out pid);
        RECT r; GetWindowRect(h, out r);
        string name = "?";
        try { name = System.Diagnostics.Process.GetProcessById((int)pid).ProcessName; } catch {}
        return String.Format("0x{0:x} '{1}' class={2} pid={3} ({4}) rect=({5},{6})-({7},{8}) exstyle=0x{9:x}",
            h.ToInt64(), title, cls, pid, name, r.L, r.T, r.R, r.B, GetWindowLongW(h, -20));
    }

    public static List<string> Visible() {
        var list = new List<string>();
        EnumWindows((h, l) => { if (IsWindowVisible(h)) list.Add(Describe(h)); return true; }, IntPtr.Zero);
        return list;
    }

    public static void Capture(string path) {
        int x = GetSystemMetrics(76), y = GetSystemMetrics(77), w = GetSystemMetrics(78), h = GetSystemMetrics(79);
        using (var bmp = new Bitmap(w, h))
        using (var g = Graphics.FromImage(bmp)) {
            g.CopyFromScreen(x, y, 0, 0, new Size(w, h));
            bmp.Save(path, System.Drawing.Imaging.ImageFormat.Png);
        }
    }
}
'@

"session: $((Get-Process -Id $PID).SessionId) user: $env:USERNAME"
"foreground: $([Desktop]::Describe([Desktop]::GetForegroundWindow()))"
"visible top-level windows, top of z-order first:"
[Desktop]::Visible() | ForEach-Object { "  $_" }
try { [Desktop]::Capture((Join-Path $PWD "desktop-$label.png")); "captured desktop-$label.png" }
catch { "capture failed: $_" }
