using System.Diagnostics;
using System.Globalization;

namespace BenchDriver;

/// `load`: feed with N planes, launch, settle, then measure process CPU time and RAM.
/// After the main window shows (T1) the driver presses Play (planes are only processed in
/// Play mode). A run is valid when at least floor(measureS / 60) - 1 feed requests arrived in
/// the measured window (default poll interval 60 s); the CPU rows note `feed_requests=<k>`.
public static class Load
{
    public static void DryRun(AppOptions o, int planes, double settleS, double measureS)
    {
        Console.WriteLine("load (dry run, nothing is launched, no rows are written)");
        Console.WriteLine($"  {App.SessionLine()}");
        Console.WriteLine($"  feed: {planes} planes, seed {o.Seed}, http://localhost:{o.Port}{FeedServer.FeedPath}");
        Console.WriteLine($"  launch: \"{Path.GetFullPath(o.Exe)}\" {o.Args} (exists: {File.Exists(o.Exe)})");
        Startup.PlayDry(o);
        Console.WriteLine($"  valid when >= {Rules.MinFeedRequests(measureS)} feed requests arrive in the measured window");
        Console.WriteLine($"  settle {settleS} s, then measure {measureS} s: TotalProcessorTime at both ends, " +
                          "PrivateMemorySize64 every 1 s, PeakWorkingSet64 at the end; then kill the process tree");
        Console.WriteLine($"  logical CPUs: {Environment.ProcessorCount}");
        Console.WriteLine($"  rows to {o.Out}: cpu_core_pct, cpu_all_pct (pct), ram_private_load (median), " +
                          $"ram_peak_load (bytes); side {o.Side}, runtime {o.Runtime}, level {planes}, run {o.Run}, " +
                          $"protocol {o.ProtocolSha}");
    }

    public static int Run(AppOptions o, int planes, double settleS, double measureS)
    {
        var feed = Feed.Create(planes, o.Seed);
        using var server = new FeedServer(feed, o.Port, Console.Error);
        server.Start();
        string level = planes.ToString(CultureInfo.InvariantCulture);
        var rows = new List<CsvRow>();
        Process? p = null;
        try
        {
            p = Process.Start(App.StartInfo(o)) ?? throw new InvalidOperationException("Process.Start returned null");
            long t0 = Stopwatch.GetTimestamp();
            string? crash = null;
            Win32.WindowInfo? win = null;
            while (win == null)
            {
                if (p.HasExited) { crash = $"exited with code {p.ExitCode}"; break; }
                if (App.Ms(t0, Stopwatch.GetTimestamp()) > MainWindowTimeoutS * 1000) break;
                win = Win32.FindAppWindow(p.Id, Rules.TitlePrefix(o.Side));
                if (win == null) Thread.Sleep(10);
            }
            if (crash != null)
                return Write(o, Crashed(o, level, crash));
            if (win == null)
                return Write(o, Invalid(o, level, $"no main window within {MainWindowTimeoutS} s"));
            var res = Play.Press(o.Side, win.Handle, t0, out _, out _);
            if (res == Play.Outcome.BadScreen) return 2;
            if (res == Play.Outcome.NoEffect)
                return Write(o, Invalid(o, level, Rules.PlayNoEffectNote));

            crash = WaitUntil(p, t0, settleS * 1000);
            if (crash != null)
                return Write(o, Crashed(o, level, crash));

            long w0 = Stopwatch.GetTimestamp();
            TimeSpan cpu0 = p.TotalProcessorTime;
            int req0 = server.Requests;
            var priv = new List<double>();
            for (int i = 1; i <= (int)measureS; i++)
            {
                crash = WaitUntil(p, w0, i * 1000.0);
                if (crash != null) break;
                p.Refresh();
                priv.Add(p.PrivateMemorySize64);
            }
            if (crash == null)
                crash = WaitUntil(p, w0, measureS * 1000);
            if (crash != null)
                return Write(o, Crashed(o, level, crash));

            TimeSpan cpu1 = p.TotalProcessorTime;
            double wallMs = App.Ms(w0, Stopwatch.GetTimestamp());
            p.Refresh();
            long peak = p.PeakWorkingSet64;
            int req = server.Requests - req0;

            double core = (cpu1 - cpu0).TotalMilliseconds / wallMs * 100;
            bool valid = Rules.LoadValid(req, measureS);
            string status = valid ? "ok" : "invalid";
            string note = string.Create(CultureInfo.InvariantCulture,
                $"planes_served={server.LastPlanesServed}");
            string cpuNote = string.Create(CultureInfo.InvariantCulture, $"feed_requests={req};") + note;
            if (!valid)
                note = cpuNote = string.Create(CultureInfo.InvariantCulture,
                    $"feed requests {req} in measured window;feed_requests={req};") + note;
            rows.Add(o.Row("cpu_core_pct", level, Math.Round(core, 4), "pct", status, cpuNote));
            rows.Add(o.Row("cpu_all_pct", level, Math.Round(core / Environment.ProcessorCount, 4), "pct", status,
                cpuNote + $";logical_cpus={Environment.ProcessorCount}"));
            rows.Add(o.Row("ram_private_load", level, Median(priv), "bytes", status,
                note + $";samples={priv.Count}"));
            rows.Add(o.Row("ram_peak_load", level, peak, "bytes", status, note));
        }
        finally
        {
            if (p != null) App.KillTree(p);
        }
        return Write(o, rows);
    }

    /// Sleep until `ms` after `fromTs`, checking every second whether the program died.
    static string? WaitUntil(Process p, long fromTs, double ms)
    {
        while (true)
        {
            if (p.HasExited)
                return $"exited with code {p.ExitCode}";
            double left = ms - App.Ms(fromTs, Stopwatch.GetTimestamp());
            if (left <= 0) return null;
            Thread.Sleep((int)Math.Ceiling(Math.Min(left, 1000)));
        }
    }

    const double MainWindowTimeoutS = 120;

    static List<CsvRow> Invalid(AppOptions o, string level, string why) => new()
    {
        o.Row("cpu_core_pct", level, double.NaN, "pct", "invalid", why),
        o.Row("cpu_all_pct", level, double.NaN, "pct", "invalid", why),
        o.Row("ram_private_load", level, double.NaN, "bytes", "invalid", why),
        o.Row("ram_peak_load", level, double.NaN, "bytes", "invalid", why),
    };

    static List<CsvRow> Crashed(AppOptions o, string level, string why) => new()
    {
        o.Row("cpu_core_pct", level, double.NaN, "pct", "crashed", why),
        o.Row("cpu_all_pct", level, double.NaN, "pct", "crashed", why),
        o.Row("ram_private_load", level, double.NaN, "bytes", "crashed", why),
        o.Row("ram_peak_load", level, double.NaN, "bytes", "crashed", why),
    };

    static int Write(AppOptions o, List<CsvRow> rows)
    {
        Csv.Append(o.Out, rows);
        foreach (var r in rows) Console.WriteLine(r.ToLine());
        return 0;
    }

    public static double Median(List<double> v)
    {
        if (v.Count == 0) return double.NaN;
        var s = v.OrderBy(x => x).ToList();
        int n = s.Count;
        return n % 2 == 1 ? s[n / 2] : (s[n / 2 - 1] + s[n / 2]) / 2;
    }
}
