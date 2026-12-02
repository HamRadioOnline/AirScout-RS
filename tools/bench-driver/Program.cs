using System.Globalization;

namespace BenchDriver;

/// Benchmark app driver. Subcommands append rows in the shared CSV format to `--out`.
public static class Program
{
    const string Usage = """
        usage: bench-driver <command> [options] [--dry-run]
          feed    --planes N --seed S [--port 7780]
          startup --side csharp|rust --exe <path> --run K --out <csv> [--timeout 120]
          load    --side csharp|rust --exe <path> --planes N --run K --out <csv> [--settle 60] [--measure 300]
          sizes   --side csharp|rust --download <file> --installed <dir> [--data <dir>] --out <csv>
        common: [--args "<program arguments>"] [--seed 42] [--port 7780]
                [--protocol docs/benchmarks/protocol.md]  (SHA-256 for every row, "none" if missing)
        --dry-run prints what would be launched and measured; it launches nothing and writes no rows.
        startup and load exit with code 3 unless run in the active console session.
        """;

    public static int Main(string[] argv)
    {
        CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        try
        {
            return Dispatch(argv);
        }
        catch (UsageException e)
        {
            Console.Error.WriteLine($"bench-driver: {e.Message}");
            Console.Error.WriteLine(Usage);
            return 2;
        }
    }

    sealed class UsageException(string message) : Exception(message);

    static int Dispatch(string[] argv)
    {
        if (argv.Length == 0 || argv[0] is "-h" or "--help") throw new UsageException("missing command");
        string cmd = argv[0];
        var opt = new Dictionary<string, string>();
        bool dry = false;
        for (int i = 1; i < argv.Length; i++)
        {
            string a = argv[i];
            if (a == "--dry-run") { dry = true; continue; }
            if (!a.StartsWith("--", StringComparison.Ordinal) || i + 1 >= argv.Length)
                throw new UsageException($"bad argument '{a}'");
            opt[a[2..]] = argv[++i];
        }

        string Req(string k) => opt.TryGetValue(k, out var v) ? v : throw new UsageException($"--{k} is required");
        string Opt(string k, string d) => opt.TryGetValue(k, out var v) ? v : d;
        int Int(string k, int? d = null)
        {
            string s = d == null ? Req(k) : Opt(k, d.Value.ToString(CultureInfo.InvariantCulture));
            return int.TryParse(s, NumberStyles.Integer, CultureInfo.InvariantCulture, out int v)
                ? v : throw new UsageException($"--{k}: not an integer: {s}");
        }
        double Num(string k, double d)
        {
            string s = Opt(k, d.ToString(CultureInfo.InvariantCulture));
            return double.TryParse(s, NumberStyles.Float, CultureInfo.InvariantCulture, out double v) && v > 0
                ? v : throw new UsageException($"--{k}: not a positive number: {s}");
        }
        string Side()
        {
            string s = Req("side");
            return s is "csharp" or "rust" ? s : throw new UsageException("--side must be csharp or rust");
        }
        AppOptions App(bool needsExe) => new(
            Side(),
            needsExe ? Req("exe") : "",
            Opt("args", ""),
            needsExe ? Int("run").ToString(CultureInfo.InvariantCulture) : "",
            Req("out"),
            Csv.ProtocolSha256(Opt("protocol", Path.Combine("docs", "benchmarks", "protocol.md"))),
            Int("port", FeedServer.DefaultPort),
            Int("seed", 42));

        switch (cmd)
        {
            case "feed":
                return Feed(Int("planes"), Int("seed"), Int("port", FeedServer.DefaultPort), dry);
            case "startup":
            {
                var o = App(true);
                double timeout = Num("timeout", 120);
                if (dry) { Startup.DryRun(o, timeout); return 0; }
                if (BenchDriver.App.RequireConsoleSession() is int code) return code;
                return Startup.Run(o, timeout);
            }
            case "load":
            {
                var o = App(true);
                int planes = Int("planes");
                double settle = Num("settle", 60), measure = Num("measure", 300);
                if (dry) { Load.DryRun(o, planes, settle, measure); return 0; }
                if (BenchDriver.App.RequireConsoleSession() is int code) return code;
                return Load.Run(o, planes, settle, measure);
            }
            case "sizes":
            {
                var o = App(false);
                string download = Req("download"), installed = Req("installed");
                string? data = opt.GetValueOrDefault("data");
                if (dry) { Sizes.DryRun(o, download, installed, data); return 0; }
                return Sizes.Run(o, download, installed, data);
            }
            default:
                throw new UsageException($"unknown command '{cmd}'");
        }
    }

    static int Feed(int planes, int seed, int port, bool dry)
    {
        if (dry)
        {
            Console.WriteLine($"feed (dry run): would serve {planes} planes, seed {seed}, " +
                              $"at http://localhost:{port}{FeedServer.FeedPath} until killed");
            return 0;
        }
        using var server = new FeedServer(BenchDriver.Feed.Create(planes, seed), port, Console.Error);
        server.Start();
        Console.WriteLine($"serving {planes} planes (seed {seed}) at {server.Url}; Ctrl+C stops");
        var stop = new ManualResetEventSlim();
        Console.CancelKeyPress += (_, e) => { e.Cancel = true; stop.Set(); };
        stop.Wait();
        return 0;
    }
}
