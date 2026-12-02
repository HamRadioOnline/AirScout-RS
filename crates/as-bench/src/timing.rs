//! Std-only timing: warm-up, then samples of fixed-size batches.
//!
//! Every result passes through [`black_box`], so the optimiser cannot drop a call whose
//! result is otherwise unused.

use std::hint::black_box;
use std::time::{Duration, Instant};

/// The full record of one [`measure_counted`] run.
#[derive(Debug, Clone, PartialEq)]
pub struct Measurement {
    /// Nanoseconds per call, one value per sample.
    pub ns_per_call: Vec<f64>,
    /// Calls per sample batch.
    pub batch: u64,
    /// Calls made during the warm-up.
    pub warmup_calls: u64,
    /// Every call made: warm-up, batch calibration and samples.
    pub calls: u64,
}

/// Run `n` calls of `f`; every result goes through `black_box`.
fn batch(n: u64, f: &mut dyn FnMut() -> u64) -> Duration {
    let start = Instant::now();
    for _ in 0..n {
        black_box(f());
    }
    start.elapsed()
}

/// [`measure`] with the call counts. The warm-up runs `f` until `warmup` has passed (at
/// least once). The batch size then doubles from 1 until one batch lasts at least
/// `min_batch` and stays fixed for all `samples`.
pub fn measure_counted(
    warmup: Duration,
    samples: usize,
    min_batch: Duration,
    f: &mut dyn FnMut() -> u64,
) -> Measurement {
    let mut calls = 0u64;
    let start = Instant::now();
    loop {
        black_box(f());
        calls += 1;
        if start.elapsed() >= warmup {
            break;
        }
    }
    let warmup_calls = calls;
    let mut n = 1u64;
    loop {
        let t = batch(n, f);
        calls += n;
        if t >= min_batch {
            break;
        }
        n = n.saturating_mul(2);
    }
    let mut ns_per_call = Vec::with_capacity(samples);
    for _ in 0..samples {
        let t = batch(n, f);
        calls += n;
        ns_per_call.push(t.as_nanos() as f64 / n as f64);
    }
    Measurement {
        ns_per_call,
        batch: n,
        warmup_calls,
        calls,
    }
}

/// Nanoseconds per call of `f`, one value per sample (see [`measure_counted`]). `f` returns a
/// checksum, which is passed through `black_box`.
pub fn measure(
    warmup: Duration,
    samples: usize,
    min_batch: Duration,
    f: &mut dyn FnMut() -> u64,
) -> Vec<f64> {
    measure_counted(warmup, samples, min_batch, f).ns_per_call
}

/// Nanoseconds of single calls, one call per sample (the tile generator). No warm-up here:
/// the caller runs its validation pass first.
pub fn measure_single(samples: usize, f: &mut dyn FnMut() -> u64) -> Vec<f64> {
    (0..samples)
        .map(|_| batch(1, f).as_nanos() as f64)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn measure_counts_every_call() {
        let mut counter = 0u64;
        let mut f = || {
            counter += 1;
            counter
        };
        let m = measure_counted(
            Duration::from_millis(10),
            3,
            Duration::from_millis(5),
            &mut f,
        );
        assert_eq!(m.ns_per_call.len(), 3);
        assert!(m.ns_per_call.iter().all(|&v| v > 0.0), "{m:?}");
        assert!(m.batch >= 1);
        // every call the closure saw is accounted for: warm-up + calibration + samples
        assert_eq!(counter, m.calls, "{m:?}");
        assert!(m.calls >= m.warmup_calls + 3 * m.batch, "{m:?}");
    }

    #[test]
    fn measure_returns_samples() {
        let mut n = 0u64;
        let v = measure(
            Duration::from_millis(5),
            3,
            Duration::from_millis(2),
            &mut || {
                n += 1;
                n
            },
        );
        assert_eq!(v.len(), 3);
        assert!(v.iter().all(|&x| x > 0.0));
        assert!(n >= 3);
    }

    #[test]
    fn measure_single_returns_n_samples() {
        let mut calls = 0u64;
        let v = measure_single(10, &mut || {
            calls += 1;
            std::thread::sleep(Duration::from_micros(50));
            calls
        });
        assert_eq!(v.len(), 10);
        assert!(v.iter().all(|&x| x > 0.0), "{v:?}");
        assert_eq!(calls, 10);
    }
}
