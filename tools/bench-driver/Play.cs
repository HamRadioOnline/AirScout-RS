using System.Diagnostics;

namespace BenchDriver;

/// After T1: maximize, focus, press the Play button (both programs only process planes in
/// Play mode) and check that the click changed the pixels around the button.
public static class Play
{
    public enum Outcome { Ok, NoEffect, BadScreen }

    /// `playAtMs` = Process.Start (t0) to the click of the successful attempt.
    /// `readyMs` = t0 to the return of the maximize call: ShowWindow on another process's window
    /// is synchronous, so it returns only once the window's UI thread processed the message
    /// (the first moment after T1 at which the window reacts to input).
    public static Outcome Press(string side, IntPtr hwnd, long t0, out double playAtMs, out double readyMs)
    {
        playAtMs = double.NaN;
        Win32.MaximizeAndFocus(hwnd);
        readyMs = Math.Round(App.Ms(t0, Stopwatch.GetTimestamp()), 3);
        Thread.Sleep(3000);
        var (sw, sh) = Win32.PrimaryScreen();
        if (sw != Rules.ScreenWidth || sh != Rules.ScreenHeight)
        {
            Console.Error.WriteLine(
                $"bench-driver: primary screen is {sw}x{sh}, the Play coordinates need {Rules.ScreenWidth}x{Rules.ScreenHeight}");
            return Outcome.BadScreen;
        }
        var (x, y) = Rules.PlayClick(side);
        for (int attempt = 1; attempt <= 2; attempt++)
        {
            Win32.MoveCursor(x, y);
            Thread.Sleep(150); // egui needs a hover before the click; the hover highlight is in `before`
            var before = Win32.CaptureRegion(x, y, Rules.RegionWidth, Rules.RegionHeight);
            long click = Stopwatch.GetTimestamp();
            Win32.LeftClick();
            Thread.Sleep(1500);
            var after = Win32.CaptureRegion(x, y, Rules.RegionWidth, Rules.RegionHeight);
            if (Rules.PixelsDiffer(before, after))
            {
                playAtMs = Math.Round(App.Ms(t0, click), 0);
                return Outcome.Ok;
            }
            Console.Error.WriteLine($"[driver] play click attempt {attempt}: region unchanged");
        }
        return Outcome.NoEffect;
    }
}
