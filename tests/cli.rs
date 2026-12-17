use std::process::Command;

#[test]
fn displays_version() {
    let output = Command::new(env!("CARGO_BIN_EXE_edutor"))
        .arg("--version")
        .output()
        .expect("Edutor should run");

    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        format!("Edutor {}", edutor::VERSION)
    );
}

#[test]
fn displays_help() {
    let output = Command::new(env!("CARGO_BIN_EXE_edutor"))
        .arg("--help")
        .output()
        .expect("Edutor should run");

    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("Usage: edutor"));
}

#[test]
fn rejects_unknown_arguments() {
    let output = Command::new(env!("CARGO_BIN_EXE_edutor"))
        .arg("--unknown")
        .output()
        .expect("Edutor should run");

    assert!(!output.status.success());
}
