use std::process::Command;

#[test]
fn version_flag_prints_the_display_version() {
    let output = Command::new(env!("CARGO_BIN_EXE_airscout-planeserver"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.contains(env!("AIRSCOUT_VERSION")),
        "--version must print the display version: {stdout}"
    );
}
