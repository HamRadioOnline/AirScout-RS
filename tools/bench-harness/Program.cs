// BenchHarness: the C# side of the compute benchmark (plan Task 2).
// Usage: BenchHarness [--quick] [--keep-going] [--only <case>] --repo <root> --out <csv> [--work <dir>]
//        BenchHarness --self-test
// --keep-going (diagnostics only): a function that fails validation is still timed, its rows get
// status `invalid`, and the exit code is 2 at the end. Without it, the first mismatch aborts.
// Writes the shared CSV format (one `compute` row per sample, value in ns per call, one call =
// one pass over all golden cases of the function). Before timing, each function's results are
// checked against tests/golden; a mismatch beyond 1e-9 or a wrong result count exits with 2.
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Threading;

namespace BenchHarness
{
    public static class Program
    {
        const string Header = "protocol_sha256,metric,side,runtime,case,level,run,sample,value,unit,status,note";
        const string Usage = "usage: BenchHarness [--quick] [--keep-going] [--only <case>] --repo <root> --out <csv> [--work <dir>] | --self-test";

        sealed class Protocol
        {
            public TimeSpan Warmup, MinBatch;
            public int Samples, SingleSamples;
        }

        static readonly Protocol Full = new Protocol { Warmup = TimeSpan.FromSeconds(1), Samples = 30, MinBatch = TimeSpan.FromMilliseconds(100), SingleSamples = 10 };
        static readonly Protocol Quick = new Protocol { Warmup = TimeSpan.FromMilliseconds(100), Samples = 3, MinBatch = TimeSpan.FromMilliseconds(10), SingleSamples = 3 };

        static string Inv(double x) => x.ToString("R", CultureInfo.InvariantCulture);

        /// `runtime` column: net48 on .NET Framework, net8 on .NET 8.
        public static string RuntimeName()
        {
            string d = RuntimeInformation.FrameworkDescription;
            if (d.StartsWith(".NET Framework", StringComparison.Ordinal)) return "net48";
            if (d.StartsWith(".NET 8", StringComparison.Ordinal)) return "net8";
            return "unknown";
        }

        static string Csv(string s) => s.IndexOfAny(new[] { ',', '"', '\n', '\r' }) >= 0 ? "\"" + s.Replace("\"", "\"\"") + "\"" : s;

        static string ProtocolSha256(string repo)
        {
            string path = Path.Combine(repo, "docs", "benchmarks", "protocol.md");
            if (!File.Exists(path)) return "none";
            using (var sha = SHA256.Create())
                return string.Concat(sha.ComputeHash(File.ReadAllBytes(path)).Select(b => b.ToString("x2")));
        }

        static double Median(List<double> v)
        {
            var s = v.OrderBy(x => x).ToList();
            int n = s.Count;
            if (n == 0) return double.NaN;
            return n % 2 == 1 ? s[n / 2] : (s[n / 2 - 1] + s[n / 2]) / 2;
        }

        public static int Main(string[] args)
        {
            CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
            CultureInfo.DefaultThreadCurrentUICulture = CultureInfo.InvariantCulture;
            Thread.CurrentThread.CurrentCulture = CultureInfo.InvariantCulture;
            Thread.CurrentThread.CurrentUICulture = CultureInfo.InvariantCulture;

            bool quick = false, selfTest = false, keepGoing = false;
            string only = null, repo = null, outPath = null, work = null;
            try
            {
                for (int i = 0; i < args.Length; i++)
                {
                    switch (args[i])
                    {
                        case "--quick": quick = true; break;
                        case "--self-test": selfTest = true; break;
                        case "--keep-going": keepGoing = true; break;
                        case "--only": only = args[++i]; break;
                        case "--repo": repo = args[++i]; break;
                        case "--out": outPath = args[++i]; break;
                        case "--work": work = args[++i]; break;
                        default: throw new ArgumentException("unknown argument " + args[i]);
                    }
                }
            }
            catch (Exception ex) when (ex is ArgumentException || ex is IndexOutOfRangeException)
            {
                Console.Error.WriteLine(ex.Message + "\n" + Usage);
                return 2;
            }
            if (selfTest)
            {
                string err = Timing.SelfTest();
                Console.Error.WriteLine(err == null ? "self-test ok" : "self-test FAILED: " + err);
                return err == null ? 0 : 1;
            }
            if (repo == null || outPath == null || (only != null && !Cases.Names.Contains(only)))
            {
                Console.Error.WriteLine((only != null && !Cases.Names.Contains(only) ? "unknown case " + only + "; known: " + string.Join(", ", Cases.Names) + "\n" : "") + Usage);
                return 2;
            }
            Cases.Repo = Path.GetFullPath(repo);
            outPath = Path.GetFullPath(outPath);
            Cases.Work = Path.GetFullPath(work ?? Path.Combine(Path.GetDirectoryName(outPath), "bench-harness-work"));
            try
            {
                return Run(quick ? Quick : Full, quick, keepGoing, only, outPath);
            }
            catch (Exception ex)
            {
                Console.Error.WriteLine("BenchHarness: " + ex);
                return 1;
            }
        }

        static int Run(Protocol p, bool quick, bool keepGoing, string only, string outPath)
        {
            string sha = ProtocolSha256(Cases.Repo);
            string runtime = RuntimeName();
            Console.Error.WriteLine("runtime " + runtime + " (" + RuntimeInformation.FrameworkDescription + ", " + (Environment.Is64BitProcess ? "64" : "32") + "-bit)");
            var rows = new List<string> { Header };
            var names = only != null ? new[] { only } : Cases.Names;
            bool invalidSeen = false;
            foreach (var name in names)
            {
                // one case at a time, so only one set of inputs is in memory
                var c = Cases.Build(name);
                try
                {
                    // validation pass
                    var rec = new Newtonsoft.Json.Linq.JArray();
                    var pass = c.Run(rec);
                    if (pass.Results != c.Inputs)
                    {
                        Console.Error.WriteLine(name + ": validation pass gave " + pass.Results + " results for " + c.Inputs + " golden cases");
                        return 2;
                    }
                    var v = Validate.Compare(c, rec, runtime);
                    Console.Error.WriteLine(name + ": rule: " + v.Rule);
                    Console.Error.WriteLine(name + ": excused values per class: " + v.ExcusedSummary());
                    foreach (var x in v.ExcusedList.Where(x => x.StartsWith(Validate.DegenerateNet48, StringComparison.Ordinal)))
                        Console.Error.WriteLine("  EXCUSED " + x);
                    if (v.ExcusedList.Count > 0)
                    {
                        string elog = outPath + "." + name + ".excused.txt";
                        File.WriteAllLines(elog, v.ExcusedList);
                        Console.Error.WriteLine(name + ": all excused values in " + elog);
                    }
                    Console.Error.WriteLine(name + ": " + v.Compared + " golden cases compared, max deviation of the rest " + Inv(v.MaxDeviation)
                        + (v.Ok ? "" : ", " + v.MismatchCount + " values in " + v.MismatchCases + " cases outside the rule"));
                    if (!v.Ok)
                    {
                        foreach (var m in v.Mismatches) Console.Error.WriteLine("  MISMATCH " + m);
                        string log = outPath + "." + name + ".mismatches.txt";
                        File.WriteAllLines(log, v.All);
                        Console.Error.WriteLine(name + ": mismatching cases by fn: " + v.ByFn() + "; max relative deviation " + Inv(v.MaxRelDeviation) + "; all mismatches in " + log);
                        Console.Error.WriteLine(name + ": validation FAILED");
                        if (!keepGoing) return 2;
                        invalidSeen = true;
                    }
                    rec = null;
                    long checksum = pass.Checksum;

                    Func<long> f = () =>
                    {
                        var ps = c.Run(null);
                        return ps.Checksum ^ ps.Results;
                    };
                    List<double> values;
                    if (c.Single)
                    {
                        values = Timing.MeasureSingle(p.SingleSamples, f, c.BeforeCall);
                        c.BeforeCall();
                    }
                    else
                        values = Timing.Measure(p.Warmup, p.Samples, p.MinBatch, f).NsPerCall;

                    var after = c.Run(null);
                    if (after.Results != c.Inputs)
                    {
                        Console.Error.WriteLine(name + ": final pass gave " + after.Results + " results for " + c.Inputs + " golden cases");
                        return 2;
                    }
                    if (after.Checksum != checksum)
                    {
                        Console.Error.WriteLine(name + ": checksum changed between passes");
                        return 2;
                    }
                    Console.Error.WriteLine(name + ": median " + Median(values).ToString("F0", CultureInfo.InvariantCulture) + " ns per call (" + c.Inputs + " golden cases per call, " + values.Count + " samples)");
                    string note = "checksum=" + checksum.ToString("x16") + (quick ? ";quick" : "");
                    for (int i = 0; i < values.Count; i++)
                    {
                        string n = i == 0 || !v.Ok ? note + ";maxdev=" + Inv(v.MaxDeviation) : note;
                        if (i == 0 && v.Excused.Count > 0) n += ";excused=" + string.Join("+", v.Excused.Values);
                        if (!v.Ok) n += ";validation failed: " + v.MismatchCount + " values in " + v.MismatchCases + " cases outside the rule";
                        var fields = new[] { sha, "compute", "csharp", runtime, name, "", "1", (i + 1).ToString(CultureInfo.InvariantCulture), Inv(values[i]), "ns_per_call", v.Ok ? "ok" : "invalid", n };
                        rows.Add(string.Join(",", fields.Select(Csv)));
                    }
                }
                finally
                {
                    c.Cleanup();
                }
            }
            Console.Error.WriteLine("sink " + Timing.Sink.ToString("x16"));
            File.WriteAllText(outPath, string.Join("\n", rows) + "\n", new UTF8Encoding(false));
            return invalidSeen ? 2 : 0;
        }
    }
}
