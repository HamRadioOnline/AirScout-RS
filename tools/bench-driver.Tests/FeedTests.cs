using System.Globalization;
using System.Text.Json;
using System.Text.RegularExpressions;
using BenchDriver;
using Xunit;

namespace BenchDriver.Tests;

public class FeedTests
{
    static readonly DateTime T = new(2026, 12, 2, 12, 0, 0, DateTimeKind.Utc);

    static List<JsonElement> Planes(string json)
    {
        using var doc = JsonDocument.Parse(json);
        return doc.RootElement.GetProperty("acList").EnumerateArray().Select(e => e.Clone()).ToList();
    }

    /// Great-circle distance [km] on the sphere Feed uses.
    static double Km(double lat1, double lon1, double lat2, double lon2)
    {
        double r = Math.PI / 180;
        double dlat = (lat2 - lat1) * r, dlon = (lon2 - lon1) * r;
        double a = Math.Pow(Math.Sin(dlat / 2), 2)
            + Math.Cos(lat1 * r) * Math.Cos(lat2 * r) * Math.Pow(Math.Sin(dlon / 2), 2);
        return 2 * Feed.EarthRadiusKm * Math.Asin(Math.Min(1, Math.Sqrt(a)));
    }

    [Fact]
    public void SameSeedSameJson()
    {
        Assert.Equal(Feed.Generate(100, 42, T), Feed.Generate(100, 42, T));
        Assert.NotEqual(Feed.Generate(100, 42, T), Feed.Generate(100, 43, T));
    }

    [Fact]
    public void PlaneCountMatches()
    {
        foreach (int n in new[] { 1, 100, 1000, 5000 })
        {
            var planes = Planes(Feed.Generate(n, 42, T));
            Assert.Equal(n, planes.Count);
            var hex = planes.Select(p => p.GetProperty("Icao").GetString()!).ToList();
            Assert.All(hex, h => Assert.Matches("^[0-9A-F]{6}$", h));
            Assert.Equal(n, hex.Distinct().Count());
        }
    }

    [Fact]
    public void ZeroPlanesValidEmptyList()
    {
        using var doc = JsonDocument.Parse(Feed.Generate(0, 42, T));
        Assert.Equal(JsonValueKind.Array, doc.RootElement.GetProperty("acList").ValueKind);
        Assert.Equal(0, doc.RootElement.GetProperty("acList").GetArrayLength());
        Assert.Equal(0, doc.RootElement.GetProperty("totalAc").GetInt32());
        Assert.False(string.IsNullOrEmpty(doc.RootElement.GetProperty("lastDv").GetString()));
    }

    [Fact]
    public void PlanesMoveOnGreatCircles()
    {
        var a = Planes(Feed.Generate(100, 42, T, T.AddMinutes(3)));
        var b = Planes(Feed.Generate(100, 42, T, T.AddMinutes(3).AddSeconds(10)));
        for (int i = 0; i < a.Count; i++)
        {
            double spdKt = a[i].GetProperty("Spd").GetDouble();
            double expected = spdKt * 1.852 * 10 / 3600;
            double moved = Km(a[i].GetProperty("Lat").GetDouble(), a[i].GetProperty("Long").GetDouble(),
                b[i].GetProperty("Lat").GetDouble(), b[i].GetProperty("Long").GetDouble());
            Assert.InRange(moved, expected * 0.99, expected * 1.01);
            // the reported track points along the movement
            double trak = a[i].GetProperty("Trak").GetDouble();
            double bearing = Feed.Bearing(a[i].GetProperty("Lat").GetDouble(), a[i].GetProperty("Long").GetDouble(),
                b[i].GetProperty("Lat").GetDouble(), b[i].GetProperty("Long").GetDouble());
            double sep = Math.Abs(((bearing - trak + 540) % 360) - 180);
            Assert.True(sep < 1.0, $"track {trak} vs movement {bearing}");
        }
    }

    [Fact]
    public void InvariantNumbers()
    {
        var saved = CultureInfo.CurrentCulture;
        string invariant;
        string german;
        try
        {
            CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
            invariant = Feed.Generate(100, 42, T);
            CultureInfo.CurrentCulture = new CultureInfo("de-DE");
            Assert.Equal("1,5", 1.5.ToString());
            german = Feed.Generate(100, 42, T);
        }
        finally
        {
            CultureInfo.CurrentCulture = saved;
        }
        Assert.Equal(invariant, german);
        Assert.DoesNotMatch(new Regex(@"\d,\d"), german);
        foreach (var p in Planes(german))
        {
            double lat = double.Parse(p.GetProperty("Lat").GetRawText(), CultureInfo.InvariantCulture);
            Assert.Equal(p.GetProperty("Lat").GetDouble(), lat);
            Assert.True(lat != Math.Floor(lat), "latitudes carry decimals");
        }
    }

    /// Every plane passes the checks both programs apply (area, altitude window, ranges).
    [Fact]
    public void PlanesValidAndInsideCoveredArea()
    {
        long nowMs = new DateTimeOffset(T.AddHours(2)).ToUnixTimeMilliseconds();
        foreach (var p in Planes(Feed.Generate(5000, 7, T, T.AddHours(2))))
        {
            double lat = p.GetProperty("Lat").GetDouble(), lon = p.GetProperty("Long").GetDouble();
            Assert.InRange(lat, 35.0, 60.0);
            Assert.InRange(lon, -15.0, 30.0);
            Assert.True(Km(Feed.StationLat, Feed.StationLon, lat, lon) <= 1000.0);
            Assert.Equal(JsonValueKind.Number, p.GetProperty("Alt").ValueKind);
            long altFt = p.GetProperty("Alt").GetInt64();
            Assert.InRange(altFt * 0.3048, 5000.0, 12200.0);
            Assert.InRange(p.GetProperty("Spd").GetDouble(), 350.0, 500.0);
            double trak = p.GetProperty("Trak").GetDouble();
            Assert.True(trak >= 0 && trak < 360);
            Assert.Equal(nowMs, p.GetProperty("PosTime").GetInt64());
            Assert.False(p.GetProperty("Gnd").GetBoolean());
        }
    }
}
