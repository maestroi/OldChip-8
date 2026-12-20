use std::process::Command;

#[test]
fn cli_reports_its_package_version() {
    let out = Command::new(env!("CARGO_BIN_EXE_chip8-cli"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        stdout.trim(),
        format!("chip8-cli {}", env!("CARGO_PKG_VERSION"))
    );
}
