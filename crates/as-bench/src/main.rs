//! `as-bench`: the Rust side of the compute benchmark.
//!
//! Usage: `as-bench [--quick] [--only <case>] --out <csv>`. Writes the shared CSV format
//! (`docs/superpowers/plans/2026-12-02-benchmark.md`, "Shared CSV format"): one `compute`
//! row per sample, `value` in ns per call, one call = one pass over all golden cases of the
//! function. Exit code 2 on a usage error or when a pass does not produce one result per
//! golden case.
#![forbid(unsafe_code)]

mod cases;
mod sha256;
mod timing;

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

const HEADER: &str =
    "protocol_sha256,metric,side,runtime,case,level,run,sample,value,unit,status,note";
const USAGE: &str = "usage: as-bench [--quick] [--only <case>] --out <csv>";

struct Args {
    quick: bool,
    only: Option<String>,
    out: PathBuf,
}

/// The protocol constants (plan "Global Constraints"); `--quick` for tests and dry runs.
struct Protocol {
    warmup: Duration,
    samples: usize,
    min_batch: Duration,
    single_samples: usize,
}

const FULL: Protocol = Protocol {
    warmup: Duration::from_secs(1),
    samples: 30,
    min_batch: Duration::from_millis(100),
    single_samples: 10,
};

const QUICK: Protocol = Protocol {
    warmup: Duration::from_millis(100),
    samples: 3,
    min_batch: Duration::from_millis(10),
    single_samples: 3,
};

fn parse_args(mut it: impl Iterator<Item = String>) -> Result<Args, String> {
    let (mut quick, mut only, mut out) = (false, None, None);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--quick" => quick = true,
            "--only" => {
                let name = it.next().ok_or("--only needs a case name")?;
                if !cases::NAMES.contains(&name.as_str()) {
                    return Err(format!(
                        "unknown case {name:?}; known: {}",
                        cases::NAMES.join(", ")
                    ));
                }
                only = Some(name);
            }
            "--out" => out = Some(PathBuf::from(it.next().ok_or("--out needs a path")?)),
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    Ok(Args {
        quick,
        only,
        out: out.ok_or("--out is required")?,
    })
}

/// The `runtime` column: `rust-1t` when rayon is limited to one thread
/// (`RAYON_NUM_THREADS=1`), else `rust`.
fn runtime_name(rayon_num_threads: Option<&str>) -> &'static str {
    if rayon_num_threads.map(str::trim) == Some("1") {
        "rust-1t"
    } else {
        "rust"
    }
}

/// RFC 4180 field.
fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// SHA-256 of `docs/benchmarks/protocol.md`, or `none` when it is missing.
fn protocol_sha256() -> String {
    let path = as_golden::repo_root().join("docs/benchmarks/protocol.md");
    std::fs::read(path).map_or_else(|_| "none".to_string(), |b| sha256::hex(&b))
}

fn median(v: &[f64]) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    let n = s.len();
    if n == 0 {
        f64::NAN
    } else if n % 2 == 1 {
        s[n / 2]
    } else {
        (s[n / 2 - 1] + s[n / 2]) / 2.0
    }
}

fn run(args: &Args) -> Result<(), (u8, String)> {
    let p = if args.quick { &QUICK } else { &FULL };
    let sha = protocol_sha256();
    let runtime = runtime_name(std::env::var("RAYON_NUM_THREADS").ok().as_deref());
    let mut rows = vec![HEADER.to_string()];
    let names: Vec<&str> = match &args.only {
        Some(n) => vec![n.as_str()],
        None => cases::NAMES.to_vec(),
    };
    for name in names {
        // one case at a time, so only one set of inputs is in memory
        let mut case = cases::build(name).map_err(|e| (2, e))?;
        let check = |pass: cases::Pass, when: &str| -> Result<u64, (u8, String)> {
            if pass.results != case.inputs {
                return Err((
                    2,
                    format!(
                        "{name}: {when} pass gave {} results for {} golden cases",
                        pass.results, case.inputs
                    ),
                ));
            }
            Ok(pass.checksum)
        };
        let checksum = check((case.run)(), "validation")?;
        let run = &mut case.run;
        let mut f = || {
            let pass = run();
            pass.checksum ^ pass.results as u64
        };
        let values = if case.single {
            timing::measure_single(p.single_samples, &mut f)
        } else {
            timing::measure(p.warmup, p.samples, p.min_batch, &mut f)
        };
        let after = check((case.run)(), "final")?;
        if after != checksum {
            return Err((2, format!("{name}: checksum changed between passes")));
        }
        eprintln!(
            "{name}: median {:.0} ns per call ({} golden cases per call, {} samples)",
            median(&values),
            case.inputs,
            values.len()
        );
        let note = format!(
            "checksum={checksum:016x}{}",
            if args.quick { ";quick" } else { "" }
        );
        for (i, v) in values.iter().enumerate() {
            let fields = [
                sha.as_str(),
                "compute",
                "rust",
                runtime,
                case.name,
                "",
                "1",
                &(i + 1).to_string(),
                &v.to_string(),
                "ns_per_call",
                "ok",
                &note,
            ];
            rows.push(
                fields
                    .iter()
                    .map(|f| csv_field(f))
                    .collect::<Vec<_>>()
                    .join(","),
            );
        }
    }
    let mut text = rows.join("\n");
    text.push('\n');
    std::fs::write(&args.out, text).map_err(|e| (1, format!("{}: {e}", args.out.display())))
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err((code, e)) => {
            eprintln!("as-bench: {e}");
            ExitCode::from(code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Result<Args, String> {
        parse_args(a.iter().map(|s| s.to_string()))
    }

    #[test]
    fn parses_arguments() {
        let a = args(&["--quick", "--only", "adsb_decoder", "--out", "x.csv"]).unwrap();
        assert!(a.quick);
        assert_eq!(a.only.as_deref(), Some("adsb_decoder"));
        assert_eq!(a.out, PathBuf::from("x.csv"));
        assert!(args(&["--quick"]).is_err());
        assert!(args(&["--only", "nope", "--out", "x"]).is_err());
        assert!(args(&["--out"]).is_err());
    }

    #[test]
    fn runtime_follows_rayon_threads() {
        assert_eq!(runtime_name(None), "rust");
        assert_eq!(runtime_name(Some("1")), "rust-1t");
        assert_eq!(runtime_name(Some(" 1 ")), "rust-1t");
        assert_eq!(runtime_name(Some("4")), "rust");
        assert_eq!(runtime_name(Some("")), "rust");
        assert_eq!(runtime_name(Some("0")), "rust");
    }

    #[test]
    fn csv_quoting() {
        assert_eq!(csv_field("plain"), "plain");
        assert_eq!(csv_field("a,b"), "\"a,b\"");
        assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
    }

    #[test]
    fn median_of_even_and_odd() {
        assert_eq!(median(&[3.0, 1.0, 2.0]), 2.0);
        assert_eq!(median(&[4.0, 1.0, 2.0, 3.0]), 2.5);
    }
}
