using System.Diagnostics;
using System.Globalization;

namespace BenchDriver;

/// `startup`: T1 (main window visible and not hung), T2 (first feed request), then RAM 60 s
/// after start. Both times count from one `Stopwatch` timestamp taken right before
/// `Process.Start`.
public static class Startup
{
    /// Idle RAM is measured with no feed (spec): the server answers T2 with an empty acList.
    public const int FeedPlanes = 0;
    public const double IdleSeconds = 60;

    public static void DryRun(AppOptions o, double timeoutS)
    {
        Console.WriteLine("startup (dry run, nothing is launched, no rows are written)");
        Console.WriteLine($"  {App.SessionLine()}");
        Console.WriteLine($"  feed: {FeedPlanes} planes, seed {o.Seed}, http://localhost:{o.Port}{FeedServer.FeedPath}");
        Console.WriteLine($"  launch: \"{Path.GetFullPath(o.Exe)}\" {o.Args} (exists: {File.Exists(o.Exe)})");
        Console.WriteLine($"  T1: poll every 10 ms for a visible, non-hung top-level window titled \"{Rules.TitlePrefix(o.Side)}*\" with a non-empty rect, timeout {timeoutS} s");
        PlayDry(o);
        Console.WriteLine($"  T2: first GET {FeedServer.FeedPath}, timeout {timeoutS} s");
        Console.WriteLine($"  at {IdleSeconds} s: PrivateMemorySize64, PeakWorkingSet64; then kill the process tree");
        Console.WriteLine($"  rows to {o.Out}: startup_t1, startup_ready, startup_t2 (ms), ram_private_idle, ram_peak_idle (bytes);" +
                          $" side {o.Side}, runtime {o.Runtime}, run {o.Run}, protocol {o.ProtocolSha}");
    }

    public static void PlayDry(AppOptions o)
    {
        var (x, y) = Rules.PlayClick(o.Side);
        Console.WriteLine($"  after T1: maximize, focus, wait 3 s, require a {Rules.ScreenWidth}x{Rules.ScreenHeight} primary screen (else exit 2);");
        Console.WriteLine($"    then press Play at ({x}, {y}): move, 150 ms, left down 50 ms up, compare {Rules.RegionWidth}x{Rules.RegionHeight} px before/1.5 s after, retry once;");
        Console.WriteLine($"    still unchanged: run invalid, \"{Rules.PlayNoEffectNote}\"; T1 note gets play_at_ms (nothing is clicked in a dry run)");
    }

    public static int Run(AppOptions o, double timeoutS)
    {
        var feed = Feed.Create(FeedPlanes, o.Seed);
        using var server = new FeedServer(feed, o.Port, Console.Error);
        server.Start();
        Win32.timeBeginPeriod(1);
        var rows = new List<CsvRow>();
        Process? p = null;
        try
        {
            var psi = App.StartInfo(o);
            long t0 = Stopwatch.GetTimestamp();
            p = Process.Start(psi) ?? throw new InvalidOperationException("Process.Start returned null");
            double? t1 = null, t2 = null, ready = null;
            string t1Note = "";
            bool playFailed = false;
            long? ramPrivate = null, ramPeak = null;
            string? crash = null;
            while (true)
            {
                double el = App.Ms(t0, Stopwatch.GetTimestamp());
                if (t1 == null && el <= timeoutS * 1000)
                {
                    var w = Win32.FindAppWindow(p.Id, Rules.TitlePrefix(o.Side));
                    if (w != null)
                    {
                        t1 = App.Ms(t0, Stopwatch.GetTimestamp());
                        t1Note = $"window={w.Class}|{Trim(w.Title, 60)}";
                        var res = Play.Press(o.Side, w.Handle, t0, out double playAt, out double readyAt);
                        ready = readyAt;
                        if (res == Play.Outcome.BadScreen) return 2;
                        if (res == Play.Outcome.NoEffect) { playFailed = true; break; }
                        t1Note += string.Create(CultureInfo.InvariantCulture, $";play_at_ms={playAt:0}");
                    }
                }
                if (t2 == null && server.FirstRequestTimestamp != 0)
                    t2 = App.Ms(t0, server.FirstRequestTimestamp);
                if (p.HasExited)
                {
                    crash = string.Create(CultureInfo.InvariantCulture,
                        $"exited with code {p.ExitCode} after {el / 1000:0.0} s");
                    break;
                }
                if (ramPrivate == null && el >= IdleSeconds * 1000)
                {
                    p.Refresh();
                    ramPrivate = p.PrivateMemorySize64;
                    ramPeak = p.PeakWorkingSet64;
                }
                bool timedOut = el > timeoutS * 1000;
                if ((t1 != null || timedOut) && (t2 != null || timedOut) && ramPrivate != null) break;
                // fine polling only while T1/T2 are open
                Thread.Sleep(t1 == null || t2 == null ? 10 : 100);
            }

            if (playFailed)
            {
                foreach (var m in new[] { "startup_t1", "startup_ready", "startup_t2" })
                    rows.Add(o.Row(m, "", double.NaN, "ms", "invalid", Rules.PlayNoEffectNote));
                foreach (var m in new[] { "ram_private_idle", "ram_peak_idle" })
                    rows.Add(o.Row(m, "", double.NaN, "bytes", "invalid", Rules.PlayNoEffectNote));
                goto write;
            }
            string timeoutNote = $"none within {timeoutS.ToString(CultureInfo.InvariantCulture)} s";
            rows.Add(Time("startup_t1", t1, crash, t1Note, "no window " + timeoutNote));
            rows.Add(Time("startup_ready", ready, crash, "window answered the maximize call",
                "no window " + timeoutNote));
            rows.Add(Time("startup_t2", t2, crash, $"planes_served={server.LastPlanesServed}",
                "no feed request " + timeoutNote));
            if (crash != null || ramPrivate == null)
            {
                rows.Add(o.Row("ram_private_idle", "", double.NaN, "bytes", "crashed", crash ?? ""));
                rows.Add(o.Row("ram_peak_idle", "", double.NaN, "bytes", "crashed", crash ?? ""));
            }
            else
            {
                rows.Add(o.Row("ram_private_idle", "", ramPrivate.Value, "bytes", "ok", ""));
                rows.Add(o.Row("ram_peak_idle", "", ramPeak!.Value, "bytes", "ok", ""));
            }
        }
        finally
        {
            if (p != null) App.KillTree(p);
            Win32.timeEndPeriod(1);
        }
        write:
        Csv.Append(o.Out, rows);
        foreach (var r in rows) Console.WriteLine(r.ToLine());
        return 0;

        CsvRow Time(string metric, double? ms, string? crash, string okNote, string missing) =>
            ms != null
                ? o.Row(metric, "", Math.Round(ms.Value, 3), "ms", "ok", okNote)
                : crash != null
                    ? o.Row(metric, "", double.NaN, "ms", "crashed", crash)
                    : o.Row(metric, "", double.NaN, "ms", "invalid", missing);
    }

    static string Trim(string s, int max) => s.Length <= max ? s : s[..max];
}
