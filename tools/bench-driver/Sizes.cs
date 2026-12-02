using System.Globalization;

namespace BenchDriver;

/// `sizes`: download size, installed size (program folder, logical bytes of all files) and,
/// optionally, the data the program downloaded at first run.
public static class Sizes
{
    public static void DryRun(AppOptions o, string download, string installed, string? data)
    {
        Console.WriteLine("sizes (dry run, no rows are written)");
        Console.WriteLine($"  size_download: {download} (exists: {File.Exists(download)})");
        Console.WriteLine($"  size_installed: {installed} (exists: {Directory.Exists(installed)})");
        if (data != null) Console.WriteLine($"  size_firstrun_data: {data} (exists: {Directory.Exists(data)})");
        Console.WriteLine($"  rows to {o.Out}; side {o.Side}, runtime {o.Runtime}, protocol {o.ProtocolSha}");
    }

    public static int Run(AppOptions o, string download, string installed, string? data)
    {
        var rows = new List<CsvRow>
        {
            o.Row("size_download", "", new FileInfo(download).Length, "bytes", "ok", Path.GetFileName(download)),
            Dir("size_installed", installed),
        };
        if (data != null) rows.Add(Dir("size_firstrun_data", data));
        Csv.Append(o.Out, rows);
        foreach (var r in rows) Console.WriteLine(r.ToLine());
        return 0;

        CsvRow Dir(string metric, string dir)
        {
            var files = new DirectoryInfo(dir).EnumerateFiles("*", SearchOption.AllDirectories).ToList();
            return o.Row(metric, "", files.Sum(f => f.Length), "bytes", "ok",
                "files=" + files.Count.ToString(CultureInfo.InvariantCulture));
        }
    }
}
