//! Shared build-script support: the display version lives in the root
//! `Cargo.toml` under `[workspace.metadata.airscout]` and is exported to the
//! crates as `AIRSCOUT_VERSION`. Plain string parsing, no external crates.
use std::fs;
use std::path::Path;

/// Parse `A.B.C.D.NNN` (no leading zeros except the three-digit counter, which is 001..=999).
pub fn parse_display(s: &str) -> Result<[u32; 5], String> {
    let err = || format!("display version {s:?} is not A.B.C.D.NNN");
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() != 5 {
        return Err(err());
    }
    let mut out = [0u32; 5];
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return Err(err());
        }
        if i == 4 {
            if part.len() != 3 {
                return Err(err());
            }
        } else if part.len() > 1 && part.starts_with('0') {
            return Err(err());
        }
        out[i] = part.parse().map_err(|_| err())?;
    }
    if out[3] > 999 || out[4] == 0 {
        return Err(err());
    }
    Ok(out)
}

/// Cargo form `A.B.(C*1_000_000 + D*1_000 + NNN)`.
pub fn cargo_version(display: &str) -> Result<String, String> {
    let [a, b, c, d, n] = parse_display(display)?;
    let patch = u64::from(c) * 1_000_000 + u64::from(d) * 1_000 + u64::from(n);
    Ok(format!("{a}.{b}.{patch}"))
}

/// Read `version` inside the `[workspace.metadata.airscout]` table.
pub fn display_from_manifest(manifest: &str) -> Result<String, String> {
    let mut in_table = false;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_table = line == "[workspace.metadata.airscout]";
            continue;
        }
        if !in_table {
            continue;
        }
        if let Some(rest) = line.strip_prefix("version") {
            let value = rest.trim_start().strip_prefix('=').map(str::trim);
            if let Some(v) = value {
                let v = v.split('#').next().unwrap_or("").trim();
                if let Some(v) = v.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
                    return Ok(v.to_string());
                }
            }
        }
    }
    Err("[workspace.metadata.airscout] version not found in manifest".to_string())
}

/// Export `AIRSCOUT_VERSION` and fail the build when the workspace version drifts.
pub fn emit(manifest_path: &Path) {
    let manifest = fs::read_to_string(manifest_path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", manifest_path.display()));
    println!("cargo:rerun-if-changed={}", manifest_path.display());
    let display = display_from_manifest(&manifest).unwrap_or_else(|e| panic!("{e}"));
    let expected = cargo_version(&display).unwrap_or_else(|e| panic!("{e}"));
    let cargo = std::env::var("CARGO_PKG_VERSION").expect("Cargo sets CARGO_PKG_VERSION");
    if cargo != expected {
        panic!(
            "workspace version {cargo} is not the Cargo form {expected} of display version {display}"
        );
    }
    println!("cargo:rustc-env=AIRSCOUT_VERSION={display}");
}
