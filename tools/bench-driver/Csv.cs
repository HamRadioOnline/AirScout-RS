using System.Globalization;
using System.Security.Cryptography;
using System.Text;

namespace BenchDriver;

/// One row of the shared CSV format. `Value` is written with invariant culture.
public sealed record CsvRow(string ProtocolSha256, string Metric, string Side, string Runtime,
    string Case, string Level, string Run, string Sample, double Value, string Unit, string Status,
    string Note)
{
    public string ToLine() => string.Join(",", new[]
    {
        ProtocolSha256, Metric, Side, Runtime, Case, Level, Run, Sample,
        Csv.Number(Value), Unit, Status, Note,
    }.Select(Csv.Field));
}

public static class Csv
{
    public const string Header =
        "protocol_sha256,metric,side,runtime,case,level,run,sample,value,unit,status,note";

    /// RFC 4180 field.
    public static string Field(string s) =>
        s.IndexOfAny(new[] { ',', '"', '\n', '\r' }) >= 0 ? "\"" + s.Replace("\"", "\"\"") + "\"" : s;

    /// Shortest round-trip form, `.` decimal point; NaN for a missing value.
    public static string Number(double v) => v.ToString("R", CultureInfo.InvariantCulture);

    /// Append rows; writes the header first when the file is new or empty.
    public static void Append(string path, IEnumerable<CsvRow> rows)
    {
        var dir = Path.GetDirectoryName(Path.GetFullPath(path));
        if (!string.IsNullOrEmpty(dir)) Directory.CreateDirectory(dir);
        bool header = !File.Exists(path) || new FileInfo(path).Length == 0;
        var sb = new StringBuilder();
        if (header) sb.Append(Header).Append('\n');
        foreach (var r in rows) sb.Append(r.ToLine()).Append('\n');
        File.AppendAllText(path, sb.ToString(), new UTF8Encoding(false));
    }

    /// SHA-256 of the protocol file, or `none` when it is missing (as `as-bench` does).
    public static string ProtocolSha256(string path)
    {
        if (!File.Exists(path)) return "none";
        return Convert.ToHexString(SHA256.HashData(File.ReadAllBytes(path))).ToLowerInvariant();
    }
}
