// Timing loop, the same algorithm as crates/as-bench/src/timing.rs: warm-up, then batches whose
// size doubles from 1 until one batch lasts at least min_batch; that size stays fixed for all
// samples. Every call returns a checksum, which is folded into the static Sink so the JIT cannot
// drop a call whose result is otherwise unused.
using System;
using System.Collections.Generic;
using System.Diagnostics;

namespace BenchHarness
{
    public sealed class Measurement
    {
        /// Nanoseconds per call, one value per sample.
        public List<double> NsPerCall = new List<double>();
        /// Calls per sample batch.
        public long Batch;
        /// Calls made during the warm-up.
        public long WarmupCalls;
        /// Every call made: warm-up, batch calibration and samples.
        public long Calls;
    }

    public static class Timing
    {
        /// Sum of every timed call's checksum (a sum, not XOR: XOR of equal checksums cancels to 0). Read after timing (Program prints it), so the
        /// stores cannot be removed.
        public static long Sink;

        static double Ns(long ticks) => ticks * (1e9 / Stopwatch.Frequency);

        static long Batch(long n, Func<long> f)
        {
            long acc = 0;
            var sw = Stopwatch.StartNew();
            for (long i = 0; i < n; i++)
                acc += f();
            sw.Stop();
            Sink += acc;
            return sw.ElapsedTicks;
        }

        public static Measurement Measure(TimeSpan warmup, int samples, TimeSpan minBatch, Func<long> f)
        {
            var m = new Measurement();
            long calls = 0, acc = 0;
            var start = Stopwatch.StartNew();
            while (true)
            {
                acc += f();
                calls++;
                if (start.Elapsed >= warmup)
                    break;
            }
            Sink += acc;
            m.WarmupCalls = calls;
            long minTicks = (long)(minBatch.TotalSeconds * Stopwatch.Frequency);
            long n = 1;
            while (true)
            {
                long t = Batch(n, f);
                calls += n;
                if (t >= minTicks)
                    break;
                n = n > long.MaxValue / 2 ? long.MaxValue : n * 2;
            }
            for (int s = 0; s < samples; s++)
            {
                long t = Batch(n, f);
                calls += n;
                m.NsPerCall.Add(Ns(t) / n);
            }
            m.Batch = n;
            m.Calls = calls;
            return m;
        }

        /// One call per sample (the tile generator). No warm-up: the caller runs its validation
        /// call first. `before` runs before each sample, outside the timed region.
        public static List<double> MeasureSingle(int samples, Func<long> f, Action before = null)
        {
            var v = new List<double>();
            for (int s = 0; s < samples; s++)
            {
                before?.Invoke();
                v.Add(Ns(Batch(1, f)));
            }
            return v;
        }

        /// Self test (plan, Review Focus 1): the loop runs the closure exactly as often as it
        /// reports. Returns null on success, else the failure.
        public static string SelfTest()
        {
            long counter = 0;
            var m = Measure(TimeSpan.FromMilliseconds(10), 3, TimeSpan.FromMilliseconds(5), () => ++counter);
            if (m.NsPerCall.Count != 3) return "Measure: " + m.NsPerCall.Count + " samples, expected 3";
            foreach (var x in m.NsPerCall) if (!(x > 0)) return "Measure: sample " + x + " not > 0";
            if (m.Batch < 1) return "Measure: batch " + m.Batch;
            if (counter != m.Calls) return "Measure: closure ran " + counter + " times, loop counted " + m.Calls;
            if (m.Calls < m.WarmupCalls + 3 * m.Batch) return "Measure: calls " + m.Calls + " < warm-up + 3 batches";
            long single = 0, before = 0;
            var v = MeasureSingle(10, () => { single++; System.Threading.Thread.Sleep(1); return single; }, () => before++);
            if (v.Count != 10 || single != 10 || before != 10) return "MeasureSingle: " + v.Count + " samples, " + single + " calls, " + before + " setups";
            foreach (var x in v) if (!(x > 0)) return "MeasureSingle: sample " + x + " not > 0";
            return null;
        }
    }
}
