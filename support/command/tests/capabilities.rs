//! Exercise the same builder shapes used by the optional native probes.

use command::{blocking::Command, wsl};
use std::io::ErrorKind;
use std::process::Stdio;

#[test]
fn io_redirection_and_quoted_arguments_cannot_authorize_a_launch() {
    let mut helper = Command::new("xdg-open");
    helper
        .arg("--")
        .arg("report & $(other) 'draft' 🌿.txt")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    assert!(
        helper
            .spawn()
            .is_err_and(|e| e.kind() == ErrorKind::PermissionDenied)
    );
    assert!(
        helper
            .output()
            .is_err_and(|e| e.kind() == ErrorKind::PermissionDenied)
    );
    assert!(
        helper
            .status()
            .is_err_and(|e| e.kind() == ErrorKind::PermissionDenied)
    );
}

#[test]
fn wsl_hint_is_linux_only_and_does_not_grant_process_access() {
    if !cfg!(target_os = "linux") {
        assert!(!wsl::is_wsl());
    } else {
        assert_eq!(wsl::is_wsl(), std::env::var_os("WSL_DISTRO_NAME").is_some());
    }
    assert!(
        Command::new("rundll32.exe")
            .arg("url.dll,FileProtocolHandler")
            .status()
            .is_err_and(|e| e.kind() == ErrorKind::PermissionDenied)
    );
}
