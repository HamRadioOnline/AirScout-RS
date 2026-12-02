// Validation before timing (plan Task 2 Step 3): one pass per function, serialized like
// tools/golden-harness (Newtonsoft, FloatFormatHandling.String), compared with
// tests/golden/<file>.json. Numbers: absolute tolerance 1e-9; everything else exact.
// propagation_path: the per-field rules of crates/as-propagation/tests/path_golden.rs (the bar
// the Rust port is held to), see ComparePropagationPath.
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using Newtonsoft.Json;
using Newtonsoft.Json.Linq;

namespace BenchHarness
{
    public sealed class ValidationResult
    {
        public double MaxDeviation;
        public int Compared;
        /// Mismatching values; the first 20 are listed in Mismatches.
        public int MismatchCount;
        /// Golden cases with at least one mismatching value.
        public int MismatchCases;
        public List<string> Mismatches = new List<string>();
        /// Every mismatch (for the mismatch log).
        public List<string> All = new List<string>();
        /// Largest relative deviation |d| / max(|golden|, 1) (diagnostics only; the check is absolute).
        public double MaxRelDeviation;
        /// Golden cases with a mismatch, per golden `fn`.
        public SortedDictionary<string, int> CasesByFn = new SortedDictionary<string, int>();
        public bool Ok => MismatchCount == 0;

        public void Add(string m)
        {
            MismatchCount++;
            All.Add(m);
            if (Mismatches.Count < 20) Mismatches.Add(m);
        }

        public string ByFn() => string.Join(", ", CasesByFn.Select(kv => kv.Key + " " + kv.Value));

        /// The comparison rule applied (printed per function).
        public string Rule = "all numbers absolute 1e-9, everything else exact";
        /// Values excused per documented class, and every excused value.
        public SortedDictionary<string, int> Excused = new SortedDictionary<string, int>();
        public List<string> ExcusedList = new List<string>();

        public void Excuse(string cls, IEnumerable<string> values)
        {
            foreach (var x in values)
            {
                Excused[cls] = Excused.TryGetValue(cls, out int k) ? k + 1 : 1;
                ExcusedList.Add(cls + ": " + x);
            }
        }

        public string ExcusedSummary() => Excused.Count == 0 ? "none" : string.Join("; ", Excused.Select(kv => kv.Key + ": " + kv.Value));
    }

    public static class Validate
    {
        public const double Tolerance = 1e-9;

        /// Serializes `rec` as the golden harness writes its files and reads it back, so NaN,
        /// infinities and number formatting go through the same path as the golden JSON.
        static JArray RoundTrip(JArray rec)
        {
            var settings = new JsonSerializerSettings { FloatFormatHandling = FloatFormatHandling.String, Formatting = Formatting.None, Culture = CultureInfo.InvariantCulture };
            string text = JsonConvert.SerializeObject(rec, settings);
            using (var jr = new JsonTextReader(new StringReader(text)) { DateParseHandling = DateParseHandling.None, FloatParseHandling = FloatParseHandling.Double })
                return JArray.Load(jr);
        }

        public static ValidationResult Compare(BenchCase c, JArray rec, string runtime)
        {
            var v = new ValidationResult();
            var golden = Cases.GoldenCases(Cases.LoadGolden(c.GoldenFile), c.Fns).ToList();
            var mine = RoundTrip(rec);
            if (c.Name == "propagation_path")
            {
                ComparePropagationPath(golden, mine, runtime, v);
                return v;
            }
            if (golden.Count != mine.Count)
                v.Add("case count " + mine.Count + ", golden " + golden.Count);
            int n = Math.Min(golden.Count, mine.Count);
            for (int i = 0; i < n; i++)
            {
                var g = golden[i];
                var m = (JObject)mine[i];
                string at = c.Name + "[" + i + "]";
                if ((string)g["fn"] != (string)m["fn"])
                {
                    v.Add(at + ": fn " + (string)m["fn"] + ", golden " + (string)g["fn"]);
                    continue;
                }
                int before = v.MismatchCount;
                if (m["args"] != null)
                    Deep(g["args"], m["args"], at + ".args", v);
                Deep(g["result"], m["result"], at + ".result", v);
                if (v.MismatchCount > before)
                {
                    v.MismatchCases++;
                    string fn = (string)g["fn"];
                    v.CasesByFn[fn] = v.CasesByFn.TryGetValue(fn, out int k) ? k + 1 : 1;
                }
                v.Compared++;
            }
            return v;
        }

        static bool IsNumber(JToken t) => t != null && (t.Type == JTokenType.Integer || t.Type == JTokenType.Float);

        static void Deep(JToken g, JToken m, string path, ValidationResult v)
        {
            if (IsNumber(g) && IsNumber(m))
            {
                double a = (double)g, b = (double)m;
                if (a == b) return;
                double d = Math.Abs(a - b);
                if (double.IsNaN(d) || double.IsInfinity(d)) d = double.PositiveInfinity;
                if (d > v.MaxDeviation) v.MaxDeviation = d;
                double rel = d / Math.Max(Math.Abs(a), 1.0);
                if (rel > v.MaxRelDeviation) v.MaxRelDeviation = rel;
                if (!(d <= Tolerance))
                    v.Add(path + ": " + b.ToString("R", CultureInfo.InvariantCulture) + ", golden " + a.ToString("R", CultureInfo.InvariantCulture) + " (|d| = " + d.ToString("R", CultureInfo.InvariantCulture) + ")");
                return;
            }
            if (g == null || m == null || g.Type != m.Type)
            {
                v.Add(path + ": " + Show(m) + ", golden " + Show(g));
                return;
            }
            switch (g)
            {
                case JObject go:
                    {
                        var mo = (JObject)m;
                        var gk = go.Properties().Select(p => p.Name).ToList();
                        var mk = mo.Properties().Select(p => p.Name).ToList();
                        if (!gk.SequenceEqual(mk))
                        {
                            v.Add(path + ": keys [" + string.Join(",", mk) + "], golden [" + string.Join(",", gk) + "]");
                            return;
                        }
                        foreach (var k in gk) Deep(go[k], mo[k], path + "." + k, v);
                        return;
                    }
                case JArray ga:
                    {
                        var ma = (JArray)m;
                        if (ga.Count != ma.Count)
                        {
                            v.Add(path + ": length " + ma.Count + ", golden " + ga.Count);
                            return;
                        }
                        for (int i = 0; i < ga.Count; i++) Deep(ga[i], ma[i], path + "[" + i + "]", v);
                        return;
                    }
                default:
                    if (!JToken.DeepEquals(g, m))
                        v.Add(path + ": " + Show(m) + ", golden " + Show(g));
                    return;
            }
        }

        static string Show(JToken t) => t == null ? "<missing>" : t.ToString(Formatting.None);

        static string R(double x) => x.ToString("R", CultureInfo.InvariantCulture);

        // ---- propagation_path ----------------------------------------------------------------

        public const string IllConditioned = "ill-conditioned intersection probe (path_golden.rs #344: plane at the path midpoint or on the station-1 meridian, path length > 0)";
        public const string DegenerateNet48 = "net48 degenerate path (length < step)";

        /// A golden or C# number: JSON number, or the strings NaN / Infinity / -Infinity.
        static double? Num(JToken t)
        {
            if (t == null) return null;
            if (t.Type == JTokenType.Integer || t.Type == JTokenType.Float) return (double)t;
            if (t.Type == JTokenType.String)
                switch ((string)t)
                {
                    case "NaN": return double.NaN;
                    case "Infinity": return double.PositiveInfinity;
                    case "-Infinity": return double.NegativeInfinity;
                }
            return null;
        }

        sealed class CaseCtx
        {
            public List<string> Msgs = new List<string>();
            public List<string> Degenerate = new List<string>();
            public double Max, MaxRel;
            /// net48 and path length below one step width (including zero distance).
            public bool DegenerateNet48;
        }

        /// assert_close of as-golden: equal, both NaN, or |a - b| <= tol.
        static void Close(CaseCtx cx, JToken g, JToken m, double tol, string path, bool degenerateField = false)
        {
            double? a = Num(g), b = Num(m);
            if (a == null || b == null)
            {
                cx.Msgs.Add(path + ": " + Show(m) + ", golden " + Show(g));
                return;
            }
            double ga = a.Value, mb = b.Value;
            if (ga == mb || (double.IsNaN(ga) && double.IsNaN(mb))) return;
            double d = Math.Abs(ga - mb);
            if (double.IsNaN(d)) d = double.PositiveInfinity;
            if (cx.DegenerateNet48 && degenerateField && !(d <= tol))
            {
                cx.Degenerate.Add(path + ": " + R(mb) + ", golden " + R(ga));
                return;
            }
            if (d > cx.Max) cx.Max = d;
            double rel = d / Math.Max(Math.Abs(ga), 1.0);
            if (rel > cx.MaxRel) cx.MaxRel = rel;
            if (!(d <= tol))
                cx.Msgs.Add(path + ": " + R(mb) + ", golden " + R(ga) + " (|d| = " + R(d) + ", tol " + R(tol) + ")");
        }

        static double Rel(JToken g) => 1e-9 * Math.Max(Math.Abs(Num(g) ?? 0), 1.0);

        static bool Keys(CaseCtx cx, JToken g, JToken m, string path)
        {
            if (g is JObject go && m is JObject mo && go.Properties().Select(p => p.Name).SequenceEqual(mo.Properties().Select(p => p.Name)))
                return true;
            cx.Msgs.Add(path + ": " + Show(m) + ", golden " + Show(g));
            return false;
        }

        static void Exact(CaseCtx cx, JToken g, JToken m, string path)
        {
            if (!JToken.DeepEquals(g, m)) cx.Msgs.Add(path + ": " + Show(m) + ", golden " + Show(g));
        }

        /// Per-field tolerances of path_golden.rs, applied between C# and the golden value:
        /// create_path eps1_min / eps2_min absolute 1e-12, valid / local_obstructed exact;
        /// info_points lat / lon relative 1e-9 (terminal point absolute 1e-9), h1 / h2 relative
        /// 1e-9, f1 absolute 1e-9; mid_point relative 1e-9; intersection_point lat, lon, qrb,
        /// min_h, dist1, dist2 relative 1e-9 and null exactly where golden is null.
        /// "Relative 1e-9" is 1e-9 * max(|golden|, 1). The intersection probes that path_golden.rs
        /// does not compare with the C# value (affected_by_344: plane at the path midpoint or on
        /// the station-1 meridian, path length > 0) are excused and counted. On net48 only, a
        /// deviating info_points h1 / h2 or intersection_point min_h of a path shorter than one
        /// step width (including zero distance) is excused and counted.
        static void ComparePropagationPath(List<JObject> golden, JArray mine, string runtime, ValidationResult v)
        {
            v.Rule = "path_golden.rs per-field tolerances (eps 1e-12 abs; lat/lon/heights/intersection relative 1e-9; f1 and terminal lat/lon 1e-9 abs); #344 probes excused; net48: h1/h2/min_h of paths shorter than one step excused";
            if (golden.Count != mine.Count)
                v.Add("case count " + mine.Count + ", golden " + golden.Count);
            int n = Math.Min(golden.Count, mine.Count);
            for (int i = 0; i < n; i++)
            {
                var g = golden[i];
                var m = (JObject)mine[i];
                string fn = (string)g["fn"];
                string at = "propagation_path[" + i + "]";
                if (fn != (string)m["fn"])
                {
                    v.Add(at + ": fn " + (string)m["fn"] + ", golden " + fn);
                    continue;
                }
                var a = (JObject)g["args"];
                double lat1 = (double)a["lat1"], lon1 = (double)a["lon1"], lat2 = (double)a["lat2"], lon2 = (double)a["lon2"];
                double length = ScoutBase.Core.LatLon.Distance(lat1, lon1, lat2, lon2);
                var cx = new CaseCtx { DegenerateNet48 = runtime == "net48" && length * 1000.0 < (double)a["step"] };
                JToken gr = g["result"], mr = m["result"];
                string rp = at + ".result";
                bool affected = false;
                switch (fn)
                {
                    case "create_path":
                        if (!Keys(cx, gr, mr, rp)) break;
                        Close(cx, gr["eps1_min"], mr["eps1_min"], 1e-12, rp + ".eps1_min");
                        Close(cx, gr["eps2_min"], mr["eps2_min"], 1e-12, rp + ".eps2_min");
                        Exact(cx, gr["valid"], mr["valid"], rp + ".valid");
                        Exact(cx, gr["local_obstructed"], mr["local_obstructed"], rp + ".local_obstructed");
                        break;
                    case "info_points":
                        {
                            if (!(gr is JArray ga) || !(mr is JArray ma) || ga.Count != ma.Count)
                            {
                                cx.Msgs.Add(rp + ": array shape differs from golden (" + mr.Type + " vs " + gr.Type + ")");
                                break;
                            }
                            for (int j = 0; j < ga.Count; j++)
                            {
                                string pp = rp + "[" + j + "]";
                                if (!Keys(cx, ga[j], ma[j], pp)) continue;
                                bool terminal = j + 1 == ga.Count;
                                foreach (var f in new[] { "lat", "lon" })
                                    Close(cx, ga[j][f], ma[j][f], terminal ? 1e-9 : Rel(ga[j][f]), pp + "." + f);
                                foreach (var f in new[] { "h1", "h2" })
                                    Close(cx, ga[j][f], ma[j][f], Rel(ga[j][f]), pp + "." + f, true);
                                Close(cx, ga[j]["f1"], ma[j]["f1"], 1e-9, pp + ".f1");
                            }
                            break;
                        }
                    case "mid_point":
                        if (!Keys(cx, gr, mr, rp)) break;
                        Close(cx, gr["lat"], mr["lat"], Rel(gr["lat"]), rp + ".lat");
                        Close(cx, gr["lon"], mr["lon"], Rel(gr["lon"]), rp + ".lon");
                        break;
                    case "intersection_point":
                        {
                            double plat = (double)a["plane_lat"], plon = (double)a["plane_lon"];
                            var mid = ScoutBase.Core.LatLon.MidPoint(lat1, lon1, lat2, lon2);
                            bool onPath = ScoutBase.Core.LatLon.Distance(mid.Lat, mid.Lon, plat, plon) < 1e-9;
                            bool onMeridian = plon == lon1;
                            affected = (onPath || onMeridian) && length > 0;
                            if (gr.Type == JTokenType.Null || mr.Type == JTokenType.Null)
                            {
                                if (gr.Type != mr.Type) cx.Msgs.Add(rp + ": " + Show(mr) + ", golden " + Show(gr));
                                break;
                            }
                            if (!Keys(cx, gr, mr, rp)) break;
                            foreach (var f in new[] { "lat", "lon", "qrb", "min_h", "dist1", "dist2" })
                                Close(cx, gr[f], mr[f], Rel(gr[f]), rp + "." + f, f == "min_h");
                            break;
                        }
                    default:
                        cx.Msgs.Add(at + ": unhandled fn " + fn);
                        break;
                }
                v.Excuse(DegenerateNet48, cx.Degenerate);
                if (affected && cx.Msgs.Count > 0)
                    v.Excuse(IllConditioned, cx.Msgs);
                else
                {
                    if (cx.Max > v.MaxDeviation) v.MaxDeviation = cx.Max;
                    if (cx.MaxRel > v.MaxRelDeviation) v.MaxRelDeviation = cx.MaxRel;
                    foreach (var msg in cx.Msgs) v.Add(msg);
                    if (cx.Msgs.Count > 0)
                    {
                        v.MismatchCases++;
                        v.CasesByFn[fn] = v.CasesByFn.TryGetValue(fn, out int k) ? k + 1 : 1;
                    }
                }
                v.Compared++;
            }
        }
    }
}
