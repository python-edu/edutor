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

#[test]
fn help_and_version_do_not_initialize_the_forced_frontend() {
    for (flag, expected) in [("--help", "Usage: edutor"), ("--version", "Edutor ")] {
        let output = Command::new(env!("CARGO_BIN_EXE_edutor"))
            .args(["--gui", flag])
            .output()
            .expect("Edutor should run");
        assert!(output.status.success());
        assert!(String::from_utf8_lossy(&output.stdout).contains(expected));
        assert!(output.stderr.is_empty());
    }
}

#[test]
fn conflicting_frontend_overrides_are_rejected() {
    let output = Command::new(env!("CARGO_BIN_EXE_edutor"))
        .args(["--tui", "--gui"])
        .output()
        .expect("Edutor should run");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Conflicting frontend options"));
}

#[test]
fn unavailable_tui_fails_without_silently_switching() {
    let output = Command::new(env!("CARGO_BIN_EXE_edutor"))
        .arg("--tui")
        .output()
        .expect("Edutor should run");
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("Edutor needs an interactive terminal")
    );
    assert!(output.stdout.is_empty());
}

#[cfg(not(feature = "gui"))]
#[test]
fn unavailable_gui_fails_without_silently_switching() {
    let output = Command::new(env!("CARGO_BIN_EXE_edutor"))
        .arg("--gui")
        .output()
        .expect("Edutor should run");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Graphical frontend is not enabled"));
    assert!(output.stdout.is_empty());
}

#[cfg(not(feature = "gui"))]
#[test]
fn detached_launch_selects_gui() {
    let output = Command::new(env!("CARGO_BIN_EXE_edutor"))
        .env_remove("SSH_CONNECTION")
        .env_remove("SSH_TTY")
        .output()
        .expect("Edutor should run");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Graphical frontend is not enabled"));
}

#[test]
fn detached_ssh_launch_selects_tui() {
    let output = Command::new(env!("CARGO_BIN_EXE_edutor"))
        .env("SSH_CONNECTION", "test")
        .output()
        .expect("Edutor should run");
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("Edutor needs an interactive terminal")
    );
}

// Both installed Windows entry points must have the intended PE subsystem.
#[cfg(all(windows, feature = "windows-desktop"))]
#[test]
fn windows_entry_points_use_console_and_desktop_subsystems() {
    fn subsystem(path: &str) -> u16 {
        let bytes = std::fs::read(path).expect("read compiled executable");
        assert_eq!(&bytes[..2], b"MZ");
        let pe = u32::from_le_bytes(bytes[0x3c..0x40].try_into().unwrap()) as usize;
        assert_eq!(&bytes[pe..pe + 4], b"PE\0\0");
        // Signature (4), COFF header (20), subsystem in optional header (68).
        let offset = pe + 4 + 20 + 68;
        u16::from_le_bytes(bytes[offset..offset + 2].try_into().unwrap())
    }

    assert_eq!(subsystem(env!("CARGO_BIN_EXE_edutor")), 3); // Windows CUI
    assert_eq!(subsystem(env!("CARGO_BIN_EXE_edutor-gui")), 2); // Windows GUI
}
