using System.Diagnostics;

namespace BenchDriver;

/// Options shared by `startup` and `load`.
public sealed record AppOptions(string Side, string Exe, string Args, string Run, string Out,
    string ProtocolSha, int Port, int Seed)
{
    /// The original runs on .NET Framework 4.8, AirScout-RS is native.
    public string Runtime => Side == "csharp" ? "net48" : "rust";

    public CsvRow Row(string metric, string level, double value, string unit, string status, string note) =>
        new(ProtocolSha, metric, Side, Runtime, "", level, Run, "", value, unit, status, note);
}

/// Launch and tear-down of the measured program.
public static class App
{
    public static ProcessStartInfo StartInfo(AppOptions o) => new(o.Exe, o.Args)
    {
        UseShellExecute = false,
        WorkingDirectory = Path.GetDirectoryName(Path.GetFullPath(o.Exe)) ?? ".",
    };

    /// Kill the program and every process it started (the original also opens a console).
    public static void KillTree(Process p)
    {
        try
        {
            if (!p.HasExited) p.Kill(entireProcessTree: true);
            p.WaitForExit(10_000);
        }
        catch (Exception e)
        {
            Console.Error.WriteLine($"[driver] kill: {e.Message}");
        }
    }

    public static double Ms(long fromTs, long toTs) =>
        (toTs - fromTs) * 1000.0 / Stopwatch.Frequency;

    /// Exit code 3 unless this process runs in the active console session (Review Focus 5:
    /// from SSH, session 0 has no visible desktop and T1 never fires).
    public static int? RequireConsoleSession()
    {
        uint mine = Win32.CurrentSessionId(), console = Win32.ConsoleSessionId();
        if (mine == console) return null;
        Console.Error.WriteLine(
            $"bench-driver: session {mine} is not the active console session {console}; " +
            "run it from the interactive scheduled task of user bench (or use --dry-run)");
        return 3;
    }

    public static string SessionLine()
    {
        uint mine = Win32.CurrentSessionId(), console = Win32.ConsoleSessionId();
        return $"session {mine}, active console session {console}" +
               (mine == console ? " (ok)" : " (a real run would refuse with exit code 3)");
    }
}
