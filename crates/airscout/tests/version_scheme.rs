//! Display version 1.4.5.1.001 (upstream base + port counter) and its Cargo form.
#![allow(dead_code)]

#[path = "../../../packaging/release/version.rs"]
mod version;

fn patch(display: &str) -> u64 {
    let cargo = version::cargo_version(display).expect("valid display version");
    cargo.rsplit('.').next().unwrap().parse().unwrap()
}

#[test]
fn cargo_form_of_the_first_release() {
    assert_eq!(
        version::cargo_version("1.4.5.1.001"),
        Ok("1.4.5001001".to_string())
    );
}

#[test]
fn cargo_form_grows_with_every_release() {
    assert!(patch("1.4.5.1.999") < patch("1.4.5.2.001"));
    assert!(patch("1.4.5.2.001") < patch("1.4.6.0.001"));
}

#[test]
fn malformed_display_versions_are_rejected() {
    for bad in [
        "1.4.5.1.000",
        "1.4.5.1.01",
        "1.4.5.01.001",
        "1.4.5.1",
        "1.4.5001001",
        "1.4.5.1000.001",
    ] {
        assert!(version::parse_display(bad).is_err(), "{bad}");
    }
}

#[test]
fn the_manifest_display_version_matches_the_workspace_version() {
    let manifest =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.toml"))
            .expect("workspace manifest");
    let display = version::display_from_manifest(&manifest).expect("metadata table");
    assert_eq!(display, "1.4.5.1.001");
    assert_eq!(
        version::cargo_version(&display).unwrap(),
        env!("CARGO_PKG_VERSION")
    );
    assert_eq!(env!("AIRSCOUT_VERSION"), "1.4.5.1.001");
}

#[test]
fn the_manifest_table_is_found_not_the_package_version() {
    let manifest = "[workspace.package]\nversion = \"9.9.9\"\n\n[workspace.metadata.airscout]\nversion = \"1.4.5.1.002\"\n";
    assert_eq!(
        version::display_from_manifest(manifest),
        Ok("1.4.5.1.002".to_string())
    );
    assert!(version::display_from_manifest("[workspace.package]\nversion = \"9.9.9\"\n").is_err());
}
