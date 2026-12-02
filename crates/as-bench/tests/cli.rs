//! The `as-bench` binary end to end, in quick mode.
use std::collections::BTreeMap;
use std::process::Command;

const HEADER: &str =
    "protocol_sha256,metric,side,runtime,case,level,run,sample,value,unit,status,note";
const CASES: [&str; 6] = [
    "propagation_path",
    "propagation_horizon",
    "elevation_path",
    "nearest_planes",
    "adsb_decoder",
    "elevation_tilegen",
];

#[test]
fn quick_run_writes_all_cases() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("rust.csv");
    let status = Command::new(env!("CARGO_BIN_EXE_as-bench"))
        .arg("--quick")
        .arg("--out")
        .arg(&out)
        .status()
        .unwrap();
    assert!(status.success(), "{status:?}");
    let text = std::fs::read_to_string(&out).unwrap();
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some(HEADER));
    let mut rows: BTreeMap<String, Vec<Vec<String>>> = BTreeMap::new();
    for line in lines {
        let f: Vec<String> = line.split(',').map(str::to_string).collect();
        assert_eq!(f.len(), 12, "{line}");
        assert_eq!(&f[1..4], ["compute", "rust", "rust"], "{line}");
        assert_eq!(f[5], "", "{line}");
        assert_eq!(f[9], "ns_per_call", "{line}");
        assert_eq!(f[10], "ok", "{line}");
        assert!(
            f[11].starts_with("checksum=") && f[11].ends_with(";quick"),
            "{line}"
        );
        let v: f64 = f[8].parse().unwrap();
        assert!(v > 0.0 && v.is_finite(), "{line}");
        rows.entry(f[4].clone()).or_default().push(f);
    }
    for case in CASES {
        let r = rows
            .get(case)
            .unwrap_or_else(|| panic!("no rows for {case}"));
        assert_eq!(r.len(), 3, "{case}");
        let samples: Vec<&str> = r.iter().map(|f| f[7].as_str()).collect();
        assert_eq!(samples, ["1", "2", "3"], "{case}");
    }
    assert_eq!(rows.len(), CASES.len(), "{:?}", rows.keys());
}

#[test]
fn only_selects_one_case() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("rust.csv");
    let status = Command::new(env!("CARGO_BIN_EXE_as-bench"))
        .args(["--quick", "--only", "adsb_decoder", "--out"])
        .arg(&out)
        .status()
        .unwrap();
    assert!(status.success(), "{status:?}");
    let text = std::fs::read_to_string(&out).unwrap();
    assert_eq!(text.lines().count(), 4, "{text}");
    assert!(text.lines().skip(1).all(|l| l.contains(",adsb_decoder,")));
}

#[test]
fn bad_arguments_exit_with_usage_error() {
    for args in [
        &["--quick"][..],
        &["--only", "nope", "--out", "x.csv"][..],
        &["--bogus"][..],
    ] {
        let status = Command::new(env!("CARGO_BIN_EXE_as-bench"))
            .args(args)
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(2), "{args:?}");
    }
}
