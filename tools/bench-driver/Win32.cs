using System.Runtime.InteropServices;
using System.Text;

namespace BenchDriver;

/// Window and session queries for startup T1 and the console-session guard.
public static class Win32
{
    delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

    [DllImport("user32.dll")]
    static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);

    [DllImport("user32.dll")]
    static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint processId);

    [DllImport("user32.dll")]
    static extern bool IsWindowVisible(IntPtr hWnd);

    [DllImport("user32.dll")]
    static extern bool IsHungAppWindow(IntPtr hWnd);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern int GetClassNameW(IntPtr hWnd, StringBuilder name, int max);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern int GetWindowTextW(IntPtr hWnd, StringBuilder text, int max);

    [StructLayout(LayoutKind.Sequential)]
    struct Rect { public int Left, Top, Right, Bottom; }

    [DllImport("user32.dll")]
    static extern bool GetWindowRect(IntPtr hWnd, out Rect rect);

    [DllImport("kernel32.dll")]
    static extern uint WTSGetActiveConsoleSessionId();

    [DllImport("kernel32.dll")]
    static extern bool ProcessIdToSessionId(uint processId, out uint sessionId);

    [DllImport("winmm.dll")]
    public static extern uint timeBeginPeriod(uint period);

    [DllImport("winmm.dll")]
    public static extern uint timeEndPeriod(uint period);

    /// Window classes of console hosts; the original AirScout opens a console next to its form.
    static readonly string[] ConsoleClasses =
        { "ConsoleWindowClass", "CASCADIA_HOSTING_WINDOW_CLASS", "PseudoConsoleWindow" };

    public sealed record WindowInfo(string Class, string Title, IntPtr Handle);

    /// The first visible, non-hung top-level window of `pid` that is not a console, has a
    /// non-empty rect and a title starting with `titlePrefix` (see Rules.IsMainWindow).
    public static WindowInfo? FindAppWindow(int pid, string titlePrefix)
    {
        WindowInfo? found = null;
        EnumWindows((h, _) =>
        {
            GetWindowThreadProcessId(h, out uint owner);
            if (owner != (uint)pid || !IsWindowVisible(h)) return true;
            var cls = new StringBuilder(256);
            GetClassNameW(h, cls, cls.Capacity);
            if (ConsoleClasses.Contains(cls.ToString())) return true;
            if (!GetWindowRect(h, out var r)) return true;
            var title = new StringBuilder(256);
            GetWindowTextW(h, title, title.Capacity);
            if (!Rules.IsMainWindow(title.ToString(), r.Right - r.Left, r.Bottom - r.Top, titlePrefix)) return true;
            if (IsHungAppWindow(h)) return true;
            found = new WindowInfo(cls.ToString(), title.ToString(), h);
            return false;
        }, IntPtr.Zero);
        return found;
    }

    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr hWnd, int cmd);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int index);
    [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr hWnd);
    [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr hWnd, IntPtr dc);
    [DllImport("gdi32.dll")] static extern uint GetPixel(IntPtr dc, int x, int y);

    public static void MaximizeAndFocus(IntPtr h)
    {
        ShowWindow(h, 3); // SW_MAXIMIZE
        SetForegroundWindow(h);
    }

    public static (int W, int H) PrimaryScreen() => (GetSystemMetrics(0), GetSystemMetrics(1));

    public static void MoveCursor(int x, int y) => SetCursorPos(x, y);

    /// Left button down, 50 ms, up, at the current cursor position.
    public static void LeftClick()
    {
        mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero); // LEFTDOWN
        Thread.Sleep(50);
        mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero); // LEFTUP
    }

    /// Screen pixels (COLORREF) of the w x h region centred on (cx, cy); the cursor is not captured.
    public static int[] CaptureRegion(int cx, int cy, int w, int h)
    {
        var px = new int[w * h];
        IntPtr dc = GetDC(IntPtr.Zero);
        try
        {
            for (int j = 0; j < h; j++)
                for (int i = 0; i < w; i++)
                    px[j * w + i] = unchecked((int)GetPixel(dc, cx - w / 2 + i, cy - h / 2 + j));
        }
        finally { ReleaseDC(IntPtr.Zero, dc); }
        return px;
    }

    public static uint ConsoleSessionId() => WTSGetActiveConsoleSessionId();

    public static uint CurrentSessionId() =>
        ProcessIdToSessionId((uint)Environment.ProcessId, out uint s) ? s : uint.MaxValue;
}
