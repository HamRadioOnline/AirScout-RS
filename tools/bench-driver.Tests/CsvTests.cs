using System.Globalization;
using BenchDriver;
using Xunit;

namespace BenchDriver.Tests;

public class CsvTests
{
    [Fact]
    public void HeaderExact()
    {
        Assert.Equal(
            "protocol_sha256,metric,side,runtime,case,level,run,sample,value,unit,status,note",
            Csv.Header);
    }

    [Fact]
    public void QuotesNote()
    {
        var row = new CsvRow("abc", "startup_t1", "rust", "rust", "", "", "3", "", 1.5, "ms", "ok",
            "window, \"main\"");
        Assert.Equal("abc,startup_t1,rust,rust,,,3,,1.5,ms,ok,\"window, \"\"main\"\"\"", row.ToLine());
    }

    [Fact]
    public void ValuesInvariantUnderGermanCulture()
    {
        var saved = CultureInfo.CurrentCulture;
        try
        {
            CultureInfo.CurrentCulture = new CultureInfo("de-DE");
            var row = new CsvRow("x", "cpu_core_pct", "csharp", "net48", "", "1000", "2", "", 12.25, "pct", "ok", "");
            Assert.Equal("x,cpu_core_pct,csharp,net48,,1000,2,,12.25,pct,ok,", row.ToLine());
        }
        finally
        {
            CultureInfo.CurrentCulture = saved;
        }
    }

    [Fact]
    public void AppendWritesHeaderOnce()
    {
        string path = Path.Combine(Path.GetTempPath(), $"bench-driver-{Guid.NewGuid():N}.csv");
        try
        {
            var r = new CsvRow("x", "size_download", "rust", "rust", "", "", "", "", 42, "bytes", "ok", "");
            Csv.Append(path, new[] { r });
            Csv.Append(path, new[] { r });
            var lines = File.ReadAllLines(path);
            Assert.Equal(new[] { Csv.Header, r.ToLine(), r.ToLine() }, lines);
        }
        finally
        {
            File.Delete(path);
        }
    }
}
