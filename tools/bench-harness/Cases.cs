// The six compute cases (docs/benchmarks/compute-cases.md). One call = one pass over all golden
// cases of the function, in golden-file order, calling the verbatim upstream copies of
// tools/golden-harness. Inputs come from the golden arguments and tests/fixtures and are loaded
// before timing. Run(rec) is the timed call when rec is null; with a JArray it also records
// every result in the serialization of tools/golden-harness for Validate.
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using LibADSB;
using Newtonsoft.Json;
using Newtonsoft.Json.Linq;
using ScoutBase.Core;
using AirScout.Core;
using GoldenHarness;

namespace GoldenHarness
{
    // UpstreamADSBDecoder.shim.cs reads GoldenHarness.FakeClock.UtcNow (tools/golden-harness/
    // AdsbDecoderCases.cs defines it there; that file is not linked here).
    public static class FakeClock
    {
        public static DateTime UtcNow = new DateTime(2026, 11, 23, 12, 0, 0, DateTimeKind.Utc);
    }
}

namespace BenchHarness
{
    public struct Pass
    {
        public int Results;
        public long Checksum;
    }

    public abstract class BenchCase
    {
        public string Name;
        /// Golden file and the golden `fn` values one pass covers.
        public string GoldenFile;
        public string[] Fns;
        /// Golden cases per pass.
        public int Inputs;
        /// Timed per call (tile generator) instead of in batches.
        public bool Single;
        public abstract Pass Run(JArray rec);
        /// Untimed setup before each single-call sample (tile generator: a fresh output tree).
        public virtual void BeforeCall() { }
        public virtual void Cleanup() { }
    }

    /// Order-dependent checksum (FNV-1a style over 64-bit words).
    public struct Sum
    {
        public ulong H;
        public void U(ulong x) { H = (H ^ x) * 0x100000001b3UL + 0x9E3779B97F4A7C15UL; }
        public void F(double x) => U((ulong)BitConverter.DoubleToInt64Bits(x));
        public void B(bool x) => U(x ? 1UL : 0UL);
        public long Value => (long)H;
    }

    public static class Cases
    {
        public static readonly string[] Names = { "propagation_path", "propagation_horizon", "elevation_path", "nearest_planes", "adsb_decoder", "elevation_tilegen" };

        public static string Repo;
        public static string Work;

        /// Deletes a work tree, untimed. Windows can hold a just-written file open for a moment
        /// (Defender, indexer), so retry; if it still fails and the caller does not need the
        /// tree gone (a stale tree under another name does not change results), warn and go on.
        public static void DeleteTree(string path, bool mustSucceed = false)
        {
            for (int attempt = 1; ; attempt++)
            {
                try
                {
                    if (Directory.Exists(path)) Directory.Delete(path, true);
                    return;
                }
                catch (Exception e) when (e is IOException || e is UnauthorizedAccessException)
                {
                    if (attempt < 10) { System.Threading.Thread.Sleep(500); continue; }
                    if (mustSucceed) throw;
                    Console.Error.WriteLine("warning: could not delete " + path + ": " + e.Message);
                    return;
                }
            }
        }

        public static BenchCase Build(string name)
        {
            switch (name)
            {
                case "propagation_path": return new PropagationPathCase();
                case "propagation_horizon": return new PropagationHorizonCase();
                case "elevation_path": return new ElevationPathCase();
                case "nearest_planes": return new NearestPlanesCase();
                case "adsb_decoder": return new AdsbDecoderCase();
                case "elevation_tilegen": return new TileGenCase();
            }
            throw new ArgumentException("unknown case " + name);
        }

        // ---- golden input helpers -------------------------------------------------------

        public static JObject LoadGolden(string file)
        {
            string path = Path.Combine(Repo, "tests", "golden", file);
            using (var jr = new JsonTextReader(new StringReader(File.ReadAllText(path))) { DateParseHandling = DateParseHandling.None, FloatParseHandling = FloatParseHandling.Double })
                return JObject.Load(jr);
        }

        public static IEnumerable<JObject> GoldenCases(JObject g, string[] fns) =>
            ((JArray)g["cases"]).Cast<JObject>().Where(c => fns.Contains((string)c["fn"]));

        public static double D(JToken t) => (double)t;

        static string ElevationDir => Path.Combine(Repo, "tests", "fixtures", "elevation");

        /// GLOBE fixture tiles (zip + loose .loc), sorted like Program.FixtureTiles of the golden harness.
        static List<(string name, string json)> GlobeTiles()
        {
            var list = new List<(string, string)>();
            string mdir = Path.Combine(ElevationDir, "GLOBE");
            foreach (var f in Directory.GetFiles(mdir, "*.*", SearchOption.AllDirectories))
            {
                if (f.EndsWith(".zip"))
                    using (var z = System.IO.Compression.ZipFile.OpenRead(f))
                        foreach (var e in z.Entries)
                            using (var r = new StreamReader(e.Open()))
                                list.Add((e.Name, r.ReadToEnd()));
                else if (f.EndsWith(".loc"))
                    list.Add((Path.GetFileName(f), File.ReadAllText(f)));
            }
            list.Sort((a, b) => string.CompareOrdinal("GLOBE" + a.Item1, "GLOBE" + b.Item1));
            return list;
        }

        static List<UpstreamTile> globeTiles;

        /// Program.FixtureDb of the golden harness: GLOBE tiles under GLOBE and ASTER3,
        /// bounds 50..52 N / 10..14 E. The parsed tiles are shared between databases (read only).
        public static UpstreamElevationDb FixtureDb(bool complete)
        {
            if (globeTiles == null)
                globeTiles = GlobeTiles().Select(t => JsonConvert.DeserializeObject<UpstreamTile>(t.json)).ToList();
            var db = new UpstreamElevationDb { Complete = complete, MinLat = 50, MinLon = 10, MaxLat = 52, MaxLon = 14 };
            foreach (var t in globeTiles)
                foreach (var m in new[] { "GLOBE", "ASTER3" })
                {
                    if (!db.Tiles.ContainsKey(m)) db.Tiles[m] = new Dictionary<string, UpstreamTile>();
                    db.Tiles[m][t.TileIndex] = t;
                }
            return db;
        }

        // ---- serialization of tools/golden-harness ---------------------------------------

        public static JToken P(LatLon.GPoint p) => p == null ? (JToken)JValue.CreateNull() : new JObject { ["lat"] = p.Lat, ["lon"] = p.Lon };
        public static JObject Err(Exception ex) => new JObject { ["error"] = ex.GetType().Name };
        public static JObject Rec(string fn, JToken result) => new JObject { ["fn"] = fn, ["result"] = result ?? JValue.CreateNull() };
        public static JArray Shorts(short[] a)
        {
            var arr = new JArray();
            foreach (var s in a) arr.Add(new JValue((long)s));
            return arr;
        }
    }

    // ==== propagation_path ==================================================================

    sealed class PropagationPathCase : BenchCase
    {
        enum Op { Create, Info, Mid, Intersection }
        readonly List<(Op op, double[] a)> ops = new List<(Op, double[])>();
        readonly UpstreamPropagationDb db;

        public PropagationPathCase()
        {
            Name = "propagation_path"; GoldenFile = "propagation_path.json";
            Fns = new[] { "create_path", "info_points", "mid_point", "intersection_point" };
            var g = Cases.LoadGolden(GoldenFile);
            foreach (var c in Cases.GoldenCases(g, Fns))
            {
                var a = (JObject)c["args"];
                switch ((string)c["fn"])
                {
                    case "create_path":
                        ops.Add((Op.Create, new[] { Cases.D(a["lat1"]), Cases.D(a["lon1"]), Cases.D(a["h1"]), Cases.D(a["lat2"]), Cases.D(a["lon2"]), Cases.D(a["h2"]),
                            Cases.D(a["qrg"]), Cases.D(a["radius"]), Cases.D(a["f1"]), Cases.D(a["step"]), Cases.D(a["nf"]), Cases.D(a["lo"]) }));
                        break;
                    case "info_points": ops.Add((Op.Info, null)); break;
                    case "mid_point": ops.Add((Op.Mid, null)); break;
                    default:
                        ops.Add((Op.Intersection, new[] { Cases.D(a["plane_lat"]), Cases.D(a["plane_lon"]), Cases.D(a["plane_brg"]), Cases.D(a["maxdistance"]) }));
                        break;
                }
            }
            Inputs = ops.Count;
            db = new UpstreamPropagationDb { Elevation = Cases.FixtureDb(true) };
        }

        static JObject PP(UpstreamPropagationPoint p) => new JObject { ["lat"] = p.Lat, ["lon"] = p.Lon, ["h1"] = p.H1, ["h2"] = p.H2, ["f1"] = p.F1 };

        public override Pass Run(JArray rec)
        {
            var sum = new Sum();
            int n = 0;
            UpstreamPropagationPath pp = null;
            foreach (var (op, a) in ops)
            {
                JToken res = null;
                string fn;
                try
                {
                    switch (op)
                    {
                        case Op.Create:
                            fn = "create_path";
                            db.NearFieldSuppression = a[10];
                            pp = db.PropagationPathCreateFromLatLon(null, a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], "GLOBE", a[11]);
                            sum.F(pp.Eps1_Min); sum.F(pp.Eps2_Min); sum.B(pp.Valid); sum.B(pp.LocalObstructed);
                            if (rec != null) res = new JObject { ["eps1_min"] = pp.Eps1_Min, ["eps2_min"] = pp.Eps2_Min, ["valid"] = pp.Valid, ["local_obstructed"] = pp.LocalObstructed };
                            break;
                        case Op.Info:
                            fn = "info_points";
                            var ip = pp.GetInfoPoints();
                            sum.U((ulong)ip.Length);
                            foreach (var x in ip) { sum.F(x.H1); sum.F(x.H2); sum.F(x.F1); }
                            if (rec != null) { var arr = new JArray(); foreach (var x in ip) arr.Add(PP(x)); res = arr; }
                            break;
                        case Op.Mid:
                            fn = "mid_point";
                            var mid = pp.GetMidPoint();
                            sum.F(mid.Lat); sum.F(mid.Lon);
                            if (rec != null) res = Cases.P(mid);
                            break;
                        default:
                            fn = "intersection_point";
                            var isp = pp.GetIntersectionPoint(a[0], a[1], a[2], a[3]);
                            if (isp == null) sum.U(7);
                            else { sum.F(isp.QRB); sum.F(isp.Min_H); }
                            if (rec != null)
                                res = isp == null ? (JToken)JValue.CreateNull() : new JObject { ["lat"] = isp.Lat, ["lon"] = isp.Lon, ["qrb"] = isp.QRB, ["min_h"] = isp.Min_H, ["dist1"] = isp.Dist1, ["dist2"] = isp.Dist2 };
                            break;
                    }
                }
                catch (Exception ex)
                {
                    fn = op == Op.Create ? "create_path" : op == Op.Info ? "info_points" : op == Op.Mid ? "mid_point" : "intersection_point";
                    sum.U(99);
                    if (rec != null) res = Cases.Err(ex);
                }
                n++;
                if (rec != null) rec.Add(Cases.Rec(fn, res));
            }
            return new Pass { Results = n, Checksum = sum.Value };
        }
    }

    // ==== propagation_horizon ===============================================================

    sealed class PropagationHorizonCase : BenchCase
    {
        readonly List<double[]> horizons = new List<double[]>();
        readonly List<(double[] a, short[] elv)> eps = new List<(double[], short[])>();
        readonly List<bool> order = new List<bool>(); // true = horizon
        readonly UpstreamPropagationDb db;

        public PropagationHorizonCase()
        {
            Name = "propagation_horizon"; GoldenFile = "propagation_horizon.json";
            Fns = new[] { "horizon", "epsilon_max_from_path" };
            var g = Cases.LoadGolden(GoldenFile);
            foreach (var c in Cases.GoldenCases(g, Fns))
            {
                var a = (JObject)c["args"];
                if ((string)c["fn"] == "horizon")
                {
                    horizons.Add(new[] { Cases.D(a["lat"]), Cases.D(a["lon"]), Cases.D(a["h"]), Cases.D(a["dist"]), Cases.D(a["qrg"]), Cases.D(a["radius"]), Cases.D(a["f1"]), Cases.D(a["step"]), Cases.D(a["nf"]) });
                    order.Add(true);
                }
                else
                {
                    var elv = ((JArray)a["elv"]).Select(x => (short)x).ToArray();
                    eps.Add((new[] { Cases.D(a["h1"]), Cases.D(a["dist"]), Cases.D(a["step"]), Cases.D(a["qrg"]), Cases.D(a["f1"]), Cases.D(a["maxelv"]), Cases.D(a["radius"]) }, elv));
                    order.Add(false);
                }
            }
            Inputs = order.Count;
            db = new UpstreamPropagationDb { Elevation = Cases.FixtureDb(true) };
        }

        static JToken HP(UpstreamHorizonPoint p) => p == null ? (JToken)JValue.CreateNull() : new JObject { ["dist"] = p.Dist, ["eps_min"] = p.Epsmin, ["elv"] = p.Elv };

        public override Pass Run(JArray rec)
        {
            var sum = new Sum();
            int n = 0, hi = 0, ei = 0;
            foreach (bool isHorizon in order)
            {
                JToken res = null;
                string fn = isHorizon ? "horizon" : "epsilon_max_from_path";
                try
                {
                    if (isHorizon)
                    {
                        var a = horizons[hi++];
                        db.NearFieldSuppression = a[8];
                        bool valid;
                        var hor = UpstreamHorizon.PropagationHorizonCreate(db, a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], "GLOBE", out valid);
                        sum.B(valid);
                        foreach (var x in hor) if (x == null) sum.U(5); else { sum.F(x.Dist); sum.F(x.Epsmin); sum.U((ulong)x.Elv); }
                        if (rec != null)
                        {
                            var arr = new JArray();
                            foreach (var x in hor) arr.Add(HP(x));
                            res = new JObject { ["valid"] = valid, ["points"] = arr };
                        }
                    }
                    else
                    {
                        var (a, src) = eps[ei++];
                        short[] elv = (short[])src.Clone();
                        var hp = UpstreamHorizon.EpsilonMaxFromPath(a[0], ref elv, a[1], a[2], a[3], a[4], a[5], a[6]);
                        sum.F(hp.Dist); sum.F(hp.Epsmin); sum.U((ulong)hp.Elv); sum.U((ulong)elv.Length);
                        if (rec != null)
                        {
                            var o = (JObject)HP(hp);
                            o["len"] = elv.Length;
                            res = o;
                        }
                    }
                }
                catch (Exception ex)
                {
                    sum.U(99);
                    if (rec != null) res = Cases.Err(ex);
                }
                n++;
                if (rec != null) rec.Add(Cases.Rec(fn, res));
            }
            return new Pass { Results = n, Checksum = sum.Value };
        }
    }

    // ==== elevation_path ====================================================================

    sealed class ElevationPathCase : BenchCase
    {
        readonly List<(UpstreamElevationDb db, string model, double[] a)> ops = new List<(UpstreamElevationDb, string, double[])>();

        public ElevationPathCase()
        {
            Name = "elevation_path"; GoldenFile = "elevation_path.json";
            Fns = new[] { "create_path" };
            var g = Cases.LoadGolden(GoldenFile);
            // one database per (complete, model, step) group, built once before timing (the golden
            // harness builds a fresh one per group)
            var groups = new Dictionary<string, UpstreamElevationDb>();
            foreach (var c in Cases.GoldenCases(g, Fns))
            {
                var a = (JObject)c["args"];
                bool complete = (bool)a["complete"];
                string model = (string)a["model"];
                double step = Cases.D(a["step"]);
                string key = complete + "|" + model + "|" + step.ToString("R", System.Globalization.CultureInfo.InvariantCulture);
                if (!groups.TryGetValue(key, out var db)) groups[key] = db = Cases.FixtureDb(complete);
                ops.Add((db, model, new[] { Cases.D(a["lat1"]), Cases.D(a["lon1"]), Cases.D(a["lat2"]), Cases.D(a["lon2"]), step }));
            }
            Inputs = ops.Count;
        }

        public override Pass Run(JArray rec)
        {
            var sum = new Sum();
            int n = 0;
            foreach (var (db, model, a) in ops)
            {
                JToken res = null;
                try
                {
                    var ep = db.ElevationPathCreateFromLatLon(null, a[0], a[1], a[2], a[3], a[4], model);
                    sum.U((ulong)ep.Count); sum.B(ep.Valid);
                    if (ep.Path != null) foreach (var e in ep.Path) sum.U((ulong)e);
                    if (rec != null)
                        res = new JObject { ["count"] = ep.Count, ["valid"] = ep.Valid, ["path"] = ep.Path == null ? null : Cases.Shorts(ep.Path) };
                }
                catch (Exception ex)
                {
                    sum.U(99);
                    if (rec != null) res = Cases.Err(ex);
                }
                n++;
                if (rec != null) rec.Add(Cases.Rec("create_path", res));
            }
            return new Pass { Results = n, Checksum = sum.Value };
        }
    }

    // ==== nearest_planes ====================================================================

    sealed class NearestPlanesCase : BenchCase
    {
        static readonly DateTime CrossingAt = new DateTime(2023, 11, 14, 22, 0, 0, DateTimeKind.Utc);
        const double MaxDist = 10, MaxAlt = 12200, MaxDelta = 1000;

        sealed class Op
        {
            public bool Multi;
            public UpstreamPropagationPath Path1, Path2;
            public double MaxRadius;
            public List<PlaneInfo> Planes;
            // GetNearestPlanes writes Lat, Lon and Time of in-range planes back into the
            // caller's objects; these restore the golden input at the start of every pass.
            public double[] Lat, Lon;
            public DateTime[] Time;
        }

        readonly List<Op> ops = new List<Op>();

        public NearestPlanesCase()
        {
            Name = "nearest_planes"; GoldenFile = "nearest_planes.json";
            Fns = new[] { "nearest", "nearest_multi" };
            var g = Cases.LoadGolden(GoldenFile);
            foreach (var c in Cases.GoldenCases(g, Fns))
            {
                var a = (JObject)c["args"];
                var op = new Op { Multi = (string)c["fn"] == "nearest_multi", MaxRadius = Cases.D(a["max_radius"]) };
                if (op.Multi) { op.Path1 = PathOf((JArray)a["paths"][0]); op.Path2 = PathOf((JArray)a["paths"][1]); }
                else op.Path1 = PathOf((JArray)a["path"]);
                op.Planes = new List<PlaneInfo>();
                int idx = 0;
                // CrossingCases.MakeCrossingPlane: reg "D-AI<idx>", A320 / Airbus / A320, MEDIUM
                foreach (JObject p in (JArray)a["planes"])
                {
                    op.Planes.Add(new PlaneInfo(CrossingAt.AddSeconds(Cases.D(p["time"])), (string)p["call"], "D-AI" + idx, (string)p["hex"],
                        Cases.D(p["lat"]), Cases.D(p["lon"]), Cases.D(p["track"]), Cases.D(p["alt"]), Cases.D(p["speed"]), "A320", "Airbus", "A320", PLANECATEGORY.MEDIUM));
                    idx++;
                }
                op.Lat = op.Planes.Select(p => p.Lat).ToArray();
                op.Lon = op.Planes.Select(p => p.Lon).ToArray();
                op.Time = op.Planes.Select(p => p.Time).ToArray();
                ops.Add(op);
            }
            Inputs = ops.Count;
        }

        static UpstreamPropagationPath PathOf(JArray v)
        {
            var p = v.Select(x => (double)x).ToArray();
            return new UpstreamPropagationPath(p[0], p[1], p[2], p[3], p[4], p[5], 0.144, 6371 * 1.33, 0.6, 1000, p[6], p[7], p[8]);
        }

        static JObject PlaneInJ(PlaneInfo p) => new JObject {
            ["hex"] = p.Hex, ["call"] = p.Call, ["time"] = (p.Time - CrossingAt).TotalSeconds, ["lat"] = p.Lat, ["lon"] = p.Lon,
            ["alt"] = p.Alt, ["track"] = p.Track, ["speed"] = p.Speed };

        static JObject PlaneOutJ(PlaneInfo p) => new JObject {
            ["hex"] = p.Hex, ["time"] = (p.Time - CrossingAt).TotalSeconds, ["lat"] = p.Lat, ["lon"] = p.Lon,
            ["int_point"] = Cases.P(p.IntPoint), ["int_qrb"] = p.IntQRB, ["alt_diff"] = p.AltDiff, ["potential"] = p.Potential,
            ["eps1"] = p.Eps1, ["eps2"] = p.Eps2, ["theta1"] = p.Theta1, ["theta2"] = p.Theta2, ["angle"] = p.Angle, ["squint"] = p.Squint };

        static void Fold(ref Sum sum, List<PlaneInfo> r)
        {
            sum.U((ulong)r.Count);
            foreach (var p in r) { sum.F(p.IntQRB); sum.F(p.AltDiff); sum.F(p.Eps1); sum.F(p.Squint); sum.U((ulong)p.Potential); }
        }

        static JArray Out(List<PlaneInfo> r) { var o = new JArray(); foreach (var p in r) o.Add(PlaneOutJ(p)); return o; }
        static JArray In(List<PlaneInfo> r) { var o = new JArray(); foreach (var p in r) o.Add(PlaneInJ(p)); return o; }

        public override Pass Run(JArray rec)
        {
            var sum = new Sum();
            int n = 0;
            foreach (var op in ops)
            {
                for (int i = 0; i < op.Planes.Count; i++)
                {
                    var p = op.Planes[i];
                    p.Lat = op.Lat[i]; p.Lon = op.Lon[i]; p.Time = op.Time[i];
                }
                JToken res = null;
                try
                {
                    if (!op.Multi)
                    {
                        var r = UpstreamNearestPlanes.GetNearestPlanes(CrossingAt, op.Path1, op.Planes, op.MaxRadius, MaxDist, MaxAlt, MaxDelta);
                        Fold(ref sum, r);
                        if (rec != null) res = new JObject { ["result"] = Out(r), ["caller_after"] = In(op.Planes) };
                    }
                    else
                    {
                        var r1 = UpstreamNearestPlanes.GetNearestPlanes(CrossingAt, op.Path1, op.Planes, 0, MaxDist, MaxAlt, MaxDelta);
                        var r2 = UpstreamNearestPlanes.GetNearestPlanes(CrossingAt.AddSeconds(30), op.Path2, op.Planes, 0, MaxDist, MaxAlt, MaxDelta);
                        Fold(ref sum, r1); Fold(ref sum, r2);
                        if (rec != null) res = new JObject { ["result1"] = Out(r1), ["result2"] = Out(r2), ["caller_after"] = In(op.Planes) };
                    }
                }
                catch (Exception ex)
                {
                    sum.U(99);
                    if (rec != null) res = Cases.Err(ex);
                }
                n++;
                if (rec != null) rec.Add(Cases.Rec(op.Multi ? "nearest_multi" : "nearest", res));
            }
            return new Pass { Results = n, Checksum = sum.Value };
        }
    }

    // ==== adsb_decoder ======================================================================

    sealed class AdsbDecoderCase : BenchCase
    {
        static readonly DateTime T0 = new DateTime(2026, 11, 23, 12, 0, 0, DateTimeKind.Utc);
        static readonly FieldInfo InfosField = typeof(ADSBDecoder).GetField("adsbinfos", BindingFlags.NonPublic | BindingFlags.Instance);
        readonly List<(DateTime now, string raw)[]> scenarios = new List<(DateTime, string)[]>();

        public AdsbDecoderCase()
        {
            Name = "adsb_decoder"; GoldenFile = "adsb_decoder.json";
            Fns = new[] { "scenario" };
            var g = Cases.LoadGolden(GoldenFile);
            foreach (var c in Cases.GoldenCases(g, Fns))
                scenarios.Add(((JArray)c["args"]["steps"]).Select(st =>
                    (T0.AddSeconds(Cases.D(st["t"])), (string)st["op"] == "d" ? (string)st["raw"] : null)).ToArray());
            Inputs = scenarios.Count;
        }

        static JToken Ts(DateTime t) => t == DateTime.MinValue ? (JToken)JValue.CreateNull() : (t - T0).TotalSeconds;
        static JToken Int(int v) => v == int.MinValue ? (JToken)JValue.CreateNull() : v;

        static JObject InfoJ(ADSBInfo i) => new JObject
        {
            ["timestamp"] = Ts(i.Timestamp), ["icao24"] = i.ICAO24, ["call"] = i.Call,
            ["lat"] = i.Lat, ["lon"] = i.Lon, ["baro_alt"] = Int(i.BaroAlt), ["geo_minus_baro"] = Int(i.GeoMinusBaro),
            ["heading"] = Int(i.Heading), ["speed"] = Int(i.Speed),
            ["last_even"] = Ts(i.LastEvenTimestamp), ["last_odd"] = Ts(i.LastOddTimestamp), ["last_pos"] = Ts(i.LastPosTimestamp),
            ["num_pos"] = i.NumPos,
        };

        public override Pass Run(JArray rec)
        {
            var sum = new Sum();
            int n = 0;
            foreach (var steps in scenarios)
            {
                FakeClock.UtcNow = T0;
                var dec = new ADSBDecoder();
                var results = rec != null ? new JArray() : null;
                foreach (var (now, raw) in steps)
                {
                    FakeClock.UtcNow = now;
                    var r = rec != null ? new JObject() : null;
                    if (raw != null)
                    {
                        try
                        {
                            string ret = dec.DecodeMessage(raw, FakeClock.UtcNow, false);
                            sum.U(ret == null ? 0UL : (ulong)ret.Length + 1);
                            if (r != null) r["ret"] = ret;
                        }
                        catch (Exception ex)
                        {
                            sum.U(99);
                            if (r != null) r["error"] = ex.GetType().Name;
                        }
                    }
                    else
                    {
                        var planes = dec.GetPlanes();
                        sum.U((ulong)planes.Count);
                        foreach (ADSBInfo i in planes) { sum.F(i.Lat); sum.F(i.Lon); }
                        if (r != null)
                        {
                            var pl = new JArray();
                            foreach (ADSBInfo i in planes) pl.Add(InfoJ(i));
                            r["planes"] = pl;
                        }
                    }
                    if (r != null)
                    {
                        var state = new JArray();
                        foreach (var kv in (Dictionary<string, ADSBInfo>)InfosField.GetValue(dec)) state.Add(InfoJ(kv.Value));
                        r["state"] = state;
                        results.Add(r);
                    }
                }
                n++;
                if (rec != null) rec.Add(Cases.Rec("scenario", results));
            }
            return new Pass { Results = n, Checksum = sum.Value };
        }
    }

    // ==== elevation_tilegen =================================================================

    sealed class TileGenCase : BenchCase
    {
        // GLOBE loop values (i0, j0, i1, j1) per source, as in tools/golden-harness/TileGenCases.cs
        static readonly Dictionary<string, int[]> Loops = new Dictionary<string, int[]>
        {
            ["N50E011.hgt"] = new[] { 0, 0, 0, 0 },
            ["S01W002.hgt"] = new[] { 0, 0, 0, 0 },
            ["N50E010.hgt"] = new[] { 0, 0, 0, 0 },
            ["C10G"] = new[] { 0, 0, 5, 0 },
            ["G10G"] = new[] { 4, 4, 4, 9 },
        };

        sealed class Source
        {
            public string Name, Kind, Path;
            public int[] Loop;
        }

        readonly List<Source> sources = new List<Source>();
        readonly string root;
        string outRoot;
        int callNo;

        public TileGenCase()
        {
            Name = "elevation_tilegen"; GoldenFile = "elevation_tilegen.json";
            Fns = new[] { "srtm_tile", "globe_tile" };
            Single = true;
            var g = Cases.LoadGolden(GoldenFile);
            root = Path.Combine(Cases.Work, "tilegen");
            Cases.DeleteTree(root, mustSucceed: true);
            string srcDir = Path.Combine(root, "src");
            Directory.CreateDirectory(srcDir);
            var all = ((JArray)g["cases"]).Cast<JObject>().ToList();
            foreach (var c in Cases.GoldenCases(g, Fns))
            {
                string name = (string)c["args"]["source"];
                if (sources.Any(s => s.Name == name)) continue;
                var sc = all.First(x => (string)x["fn"] == "source" && (string)x["args"]["name"] == name);
                var synth = Synth.From((JObject)sc["args"]);
                string path = Path.Combine(srcDir, name);
                synth.WriteTo(path);
                if (!Loops.TryGetValue(name, out var loop)) throw new InvalidOperationException("no loop values for source " + name);
                sources.Add(new Source { Name = name, Kind = synth.Kind, Path = path, Loop = loop });
            }
            Inputs = Cases.GoldenCases(g, Fns).Count();
            BeforeCall();
        }

        /// A fresh, empty output tree for the next call: ProcessTile skips tiles whose .loc
        /// file exists (MainDlg.cs:239, :448). The previous tree is deleted here, untimed.
        public override void BeforeCall()
        {
            if (outRoot != null) Cases.DeleteTree(outRoot);
            outRoot = Path.Combine(root, "out" + (callNo++));
            foreach (var s in sources) Directory.CreateDirectory(Path.Combine(outRoot, s.Name));
        }

        public override void Cleanup()
        {
            Cases.DeleteTree(root);
        }

        public override Pass Run(JArray rec)
        {
            var sum = new Sum();
            int n = 0;
            foreach (var s in sources)
            {
                string dest = Path.Combine(outRoot, s.Name);
                var gen = new UpstreamTileGen();
                gen.ProcessTile(s.Path, dest, s.Loop[0], s.Loop[1], s.Loop[2], s.Loop[3]);
                n += gen.Visited.Count;
                sum.U((ulong)gen.Visited.Count);
                if (rec != null)
                {
                    string fn = s.Kind == "GLOBE" ? "globe_tile" : "srtm_tile";
                    foreach (string t in gen.Visited)
                    {
                        var o = Cases.Rec(fn, TileResult(Path.Combine(dest, t.Substring(0, 2), t.Substring(2, 2), t + ".loc")));
                        o["args"] = new JObject { ["source"] = s.Name, ["tile"] = t };
                        rec.Add(o);
                    }
                }
            }
            return new Pass { Results = n, Checksum = sum.Value };
        }

        // ---- copies of TileGenCases.cs helpers (TileGenSource, Fnv64, Bits, TileResult) ----

        sealed class Synth
        {
            public string Name, Kind, Formula;
            public int Rows, Cols;
            public int[][] Fill, Voids;

            public static Synth From(JObject a) => new Synth
            {
                Name = (string)a["name"], Kind = (string)a["kind"], Formula = (string)a["formula"],
                Rows = (int)a["rows"], Cols = (int)a["cols"],
                Fill = ((JArray)a["fill"]).Select(r => r.Select(x => (int)x).ToArray()).ToArray(),
                Voids = ((JArray)a["voids"]).Select(r => r.Select(x => (int)x).ToArray()).ToArray(),
            };

            short Value(int r, int c)
            {
                foreach (var v in Voids)
                    if (r >= v[0] && r < v[1] && c >= v[2] && c < v[3]) return (short)v[4];
                foreach (var f in Fill)
                    if (r >= f[0] && r < f[1] && c >= f[2] && c < f[3])
                        return Formula == "downsample" ? (short)(((r * 7 + c * 3) % 3000) - 100) : (short)(((r * 31 + c * 17) % 5200) - 700);
                return 0;
            }

            public void WriteTo(string path)
            {
                bool bigEndian = Kind != "GLOBE";
                if (Kind != "GLOBE")
                {
                    var bytes = new byte[Rows * Cols * 2];
                    for (int r = 0; r < Rows; r++)
                        for (int c = 0; c < Cols; c++)
                            Put(bytes, (r * Cols + c) * 2, Value(r, c), bigEndian);
                    File.WriteAllBytes(path, bytes);
                    return;
                }
                using (var fs = new FileStream(path, FileMode.Create, FileAccess.Write))
                {
                    fs.SetLength((long)Rows * Cols * 2);
                    var rows = new SortedSet<int>();
                    foreach (var q in Fill.Concat(Voids))
                        for (int r = q[0]; r < q[1]; r++) rows.Add(r);
                    var line = new byte[Cols * 2];
                    foreach (int r in rows)
                    {
                        for (int c = 0; c < Cols; c++) Put(line, c * 2, Value(r, c), bigEndian);
                        fs.Position = (long)r * Cols * 2;
                        fs.Write(line, 0, line.Length);
                    }
                }
            }

            static void Put(byte[] b, int at, short v, bool bigEndian)
            {
                byte hi = (byte)((v >> 8) & 0xFF), lo = (byte)(v & 0xFF);
                b[at] = bigEndian ? hi : lo;
                b[at + 1] = bigEndian ? lo : hi;
            }
        }

        static string Fnv64(IEnumerable<byte> bytes)
        {
            ulong h = 0xcbf29ce484222325UL;
            foreach (byte b in bytes) { h ^= b; h *= 0x100000001b3UL; }
            return h.ToString("x16");
        }

        static string Bits(double x) => BitConverter.DoubleToInt64Bits(x).ToString("x16");

        static JToken TileResult(string loc)
        {
            if (!File.Exists(loc)) return new JObject { ["written"] = false };
            JObject o;
            using (var jr = new JsonTextReader(new StringReader(File.ReadAllText(loc))) { DateParseHandling = DateParseHandling.None })
                o = JObject.Load(jr);
            var elv = new List<byte>();
            int n = 0;
            foreach (JArray col in (JArray)o["Elv"])
                foreach (var v in col)
                {
                    short e = (short)v;
                    elv.Add((byte)(e & 0xFF));
                    elv.Add((byte)((e >> 8) & 0xFF));
                    n++;
                }
            var r = new JObject { ["written"] = true, ["members"] = new JArray(o.Properties().Select(p => p.Name)) };
            r["min_elv"] = (int)o["MinElv"];
            r["max_elv"] = (int)o["MaxElv"];
            r["rows"] = (int)o["Rows"];
            r["columns"] = (int)o["Columns"];
            foreach (var (key, member) in new[] { ("min_lat", "MinLat"), ("min_lon", "MinLon"), ("max_lat", "MaxLat"), ("max_lon", "MaxLon") })
            {
                double x = (double)o[member];
                r[key] = x;
                r[key + "_bits"] = Bits(x);
            }
            r["elv_len"] = n;
            r["elv_fnv"] = Fnv64(elv);
            r["last_updated"] = (string)o["LastUpdated"];
            return r;
        }
    }
}
