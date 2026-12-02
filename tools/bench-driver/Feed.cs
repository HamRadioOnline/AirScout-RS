using System.Text;
using System.Text.Json;

namespace BenchDriver;

/// Synthetic, deterministic Virtual Radar Server feed (`AircraftList.json`), the format both
/// programs read through their VRS web server plane feed (original plugin
/// `AirScout.PlaneFeeds.Plugin.VRSWebServer`, ported in `crates/as-feeds/src/feeds/vrs.rs`).
///
/// Units follow VRS: `Alt`/`GAlt` integer feet, `Spd` knots, `Trak` degrees, `PosTime` Unix
/// milliseconds. Every plane carries all fields the port's DTO reads, with values that pass the
/// per-plane checks of both programs: six-digit hex, position inside the covered area
/// 35..60 N / -15..30 E, altitude inside the default window 5000..12200 m, speed 350..500 kt,
/// track 0..360, `PosTime` = the request time (never stale), not on ground.
///
/// Each plane flies back and forth on a great-circle segment A-B of 300..800 km whose ends and
/// midpoint lie within 1000 km of the station and 0.5 degrees inside the covered area. At
/// 500 kt the first turn comes after 19 min or later, so a benchmark run sees straight flight.
public sealed class Feed
{
    public const double EarthRadiusKm = 6371.0;
    /// Synthetic station JO51AA (centre of the locator's subsquare).
    public const double StationLat = 51.0208333;
    public const double StationLon = 10.0416667;
    public const double MaxRangeKm = 1000.0;
    const double MinLat = 35.5, MaxLat = 59.5, MinLon = -14.5, MaxLon = 29.5;
    const double MinAltM = 5500.0, MaxAltM = 12000.0;
    const double MinSpdKt = 350.0, MaxSpdKt = 500.0;
    const double MinLegKm = 300.0, MaxLegKm = 800.0;

    static readonly (string Type, string Man, string Mdl, int Wtc)[] Types =
    {
        ("A320", "Airbus", "Airbus A320 214", 2),
        ("B738", "Boeing", "Boeing 737 800", 2),
        ("A333", "Airbus", "Airbus A330 300", 3),
        ("B77W", "Boeing", "Boeing 777 300ER", 3),
        ("E190", "Embraer", "Embraer ERJ 190 100", 2),
    };

    readonly record struct Plane(int Id, string Hex, string Call, int Type, int AltFt, double SpdKt,
        double ALat, double ALon, double BLat, double BLon, double LegKm);

    readonly Plane[] planes;

    public int Count => planes.Length;

    Feed(Plane[] planes) => this.planes = planes;

    /// The plane set for `count` planes and `seed`; the same arguments give the same planes.
    public static Feed Create(int count, int seed)
    {
        if (count < 0 || count > 1_000_000) throw new ArgumentOutOfRangeException(nameof(count));
        var rng = new Random(seed);
        var used = new HashSet<int>();
        var list = new Plane[count];
        double capRad = MaxRangeKm / EarthRadiusKm;
        for (int i = 0; i < count; i++)
        {
            int id;
            do id = rng.Next(0x000001, 0x1000000); while (!used.Add(id));
            double aLat, aLon, bLat, bLon, leg;
            while (true)
            {
                // uniform over the 1000 km spherical cap around the station
                double d = Math.Acos(1 - rng.NextDouble() * (1 - Math.Cos(capRad))) * EarthRadiusKm;
                (aLat, aLon) = Destination(StationLat, StationLon, rng.NextDouble() * 360, d);
                leg = MinLegKm + rng.NextDouble() * (MaxLegKm - MinLegKm);
                (bLat, bLon) = Destination(aLat, aLon, rng.NextDouble() * 360, leg);
                var (mLat, mLon) = Interpolate(aLat, aLon, bLat, bLon, 0.5);
                if (Inside(aLat, aLon) && Inside(bLat, bLon) && Inside(mLat, mLon)) break;
            }
            int altFt = (int)Math.Round((MinAltM + rng.NextDouble() * (MaxAltM - MinAltM)) / 0.3048);
            double spd = Math.Round(MinSpdKt + rng.NextDouble() * (MaxSpdKt - MinSpdKt), 1);
            list[i] = new Plane(id, id.ToString("X6", System.Globalization.CultureInfo.InvariantCulture),
                "BNCH" + (i + 1).ToString(System.Globalization.CultureInfo.InvariantCulture),
                rng.Next(Types.Length), altFt, spd, aLat, aLon, bLat, bLon, leg);
        }
        return new Feed(list);
    }

    /// `AircraftList.json` at `t`, planes at their start positions.
    public static string Generate(int planes, int seed, DateTime t) => Generate(planes, seed, t, t);

    /// `AircraftList.json` at `t` for planes that left their start positions at `start`.
    public static string Generate(int planes, int seed, DateTime start, DateTime t) =>
        Create(planes, seed).ToJson(start, t);

    public string ToJson(DateTime start, DateTime t) => Encoding.UTF8.GetString(ToUtf8(start, t));

    /// Utf8JsonWriter formats numbers culture-invariant, independent of the current culture.
    public byte[] ToUtf8(DateTime start, DateTime t)
    {
        t = Utc(t);
        double hours = (t - Utc(start)).TotalHours;
        long nowMs = new DateTimeOffset(t).ToUnixTimeMilliseconds();
        using var ms = new MemoryStream(planes.Length * 400 + 256);
        using (var w = new Utf8JsonWriter(ms))
        {
            w.WriteStartObject();
            w.WriteNumber("src", 1);
            w.WriteStartArray("feeds");
            w.WriteStartObject();
            w.WriteNumber("id", 1);
            w.WriteString("name", "Bench");
            w.WriteBoolean("polarPlot", false);
            w.WriteEndObject();
            w.WriteEndArray();
            w.WriteNumber("srcFeed", 1);
            w.WriteStartArray("acList");
            foreach (var p in planes)
            {
                var (lat, lon, trak) = Position(p, hours);
                var ty = Types[p.Type];
                w.WriteStartObject();
                w.WriteNumber("Id", p.Id);
                w.WriteString("Icao", p.Hex);
                w.WriteString("Reg", "");
                w.WriteNumber("Alt", p.AltFt);
                w.WriteNumber("GAlt", p.AltFt);
                w.WriteString("Call", p.Call);
                w.WriteNumber("Lat", Math.Round(lat, 6));
                w.WriteNumber("Long", Math.Round(lon, 6));
                w.WriteNumber("PosTime", nowMs);
                w.WriteNumber("Spd", p.SpdKt);
                w.WriteNumber("Trak", trak);
                w.WriteString("Type", ty.Type);
                w.WriteString("Mdl", ty.Mdl);
                w.WriteString("Man", ty.Man);
                w.WriteString("From", "");
                w.WriteString("To", "");
                w.WriteNumber("Vsi", 0);
                w.WriteNumber("WTC", ty.Wtc);
                w.WriteString("Cou", "");
                w.WriteBoolean("Gnd", false);
                w.WriteBoolean("Mlat", false);
                w.WriteEndObject();
            }
            w.WriteEndArray();
            w.WriteNumber("totalAc", planes.Length);
            w.WriteString("lastDv", t.Ticks.ToString(System.Globalization.CultureInfo.InvariantCulture));
            w.WriteNumber("stm", nowMs);
            w.WriteEndObject();
        }
        return ms.ToArray();
    }

    static DateTime Utc(DateTime t) => t.Kind switch
    {
        DateTimeKind.Local => t.ToUniversalTime(),
        DateTimeKind.Unspecified => DateTime.SpecifyKind(t, DateTimeKind.Utc),
        _ => t,
    };

    /// Position and track after `hours` of back-and-forth flight on A-B.
    static (double Lat, double Lon, double Trak) Position(in Plane p, double hours)
    {
        double s = Math.Max(0, hours) * p.SpdKt * 1.852;
        double u = s % (2 * p.LegKm);
        bool outbound = u <= p.LegKm;
        double f = outbound ? u / p.LegKm : (u - p.LegKm) / p.LegKm;
        var (fromLat, fromLon, toLat, toLon) = outbound
            ? (p.ALat, p.ALon, p.BLat, p.BLon)
            : (p.BLat, p.BLon, p.ALat, p.ALon);
        var (lat, lon) = Interpolate(fromLat, fromLon, toLat, toLon, f);
        double brg = DistanceKm(lat, lon, toLat, toLon) > 0.01
            ? Bearing(lat, lon, toLat, toLon)
            : (Bearing(toLat, toLon, fromLat, fromLon) + 180) % 360;
        double trak = Math.Round(brg, 1);
        if (trak >= 360) trak -= 360;
        return (lat, lon, trak);
    }

    static bool Inside(double lat, double lon) =>
        lat >= MinLat && lat <= MaxLat && lon >= MinLon && lon <= MaxLon
        && DistanceKm(StationLat, StationLon, lat, lon) <= MaxRangeKm;

    const double Rad = Math.PI / 180;

    public static double DistanceKm(double lat1, double lon1, double lat2, double lon2)
    {
        double dlat = (lat2 - lat1) * Rad, dlon = (lon2 - lon1) * Rad;
        double a = Math.Pow(Math.Sin(dlat / 2), 2)
            + Math.Cos(lat1 * Rad) * Math.Cos(lat2 * Rad) * Math.Pow(Math.Sin(dlon / 2), 2);
        return 2 * EarthRadiusKm * Math.Asin(Math.Min(1, Math.Sqrt(a)));
    }

    /// Initial great-circle bearing [deg, 0..360).
    public static double Bearing(double lat1, double lon1, double lat2, double lon2)
    {
        double p1 = lat1 * Rad, p2 = lat2 * Rad, dl = (lon2 - lon1) * Rad;
        double y = Math.Sin(dl) * Math.Cos(p2);
        double x = Math.Cos(p1) * Math.Sin(p2) - Math.Sin(p1) * Math.Cos(p2) * Math.Cos(dl);
        return (Math.Atan2(y, x) / Rad + 360) % 360;
    }

    static (double, double) Destination(double lat, double lon, double bearing, double km)
    {
        double d = km / EarthRadiusKm, p1 = lat * Rad, l1 = lon * Rad, b = bearing * Rad;
        double p2 = Math.Asin(Math.Sin(p1) * Math.Cos(d) + Math.Cos(p1) * Math.Sin(d) * Math.Cos(b));
        double l2 = l1 + Math.Atan2(Math.Sin(b) * Math.Sin(d) * Math.Cos(p1), Math.Cos(d) - Math.Sin(p1) * Math.Sin(p2));
        return (p2 / Rad, (l2 / Rad + 540) % 360 - 180);
    }

    /// Point at fraction `f` of the great circle from 1 to 2 (spherical linear interpolation).
    static (double, double) Interpolate(double lat1, double lon1, double lat2, double lon2, double f)
    {
        double p1 = lat1 * Rad, l1 = lon1 * Rad, p2 = lat2 * Rad, l2 = lon2 * Rad;
        double x1 = Math.Cos(p1) * Math.Cos(l1), y1 = Math.Cos(p1) * Math.Sin(l1), z1 = Math.Sin(p1);
        double x2 = Math.Cos(p2) * Math.Cos(l2), y2 = Math.Cos(p2) * Math.Sin(l2), z2 = Math.Sin(p2);
        double omega = Math.Acos(Math.Clamp(x1 * x2 + y1 * y2 + z1 * z2, -1, 1));
        if (omega < 1e-12) return (lat1, lon1);
        double a = Math.Sin((1 - f) * omega) / Math.Sin(omega), b = Math.Sin(f * omega) / Math.Sin(omega);
        double x = a * x1 + b * x2, y = a * y1 + b * y2, z = a * z1 + b * z2;
        return (Math.Atan2(z, Math.Sqrt(x * x + y * y)) / Rad, Math.Atan2(y, x) / Rad);
    }
}
