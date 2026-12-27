//! Capability boundary for WarpUI. Optional compositor probes and external
//! launches fail closed. Only ferric-platform may launch processes on a
//! user's behalf. No command or argument is retained, parsed or logged.

pub mod blocking {
    use std::ffi::OsStr;
    use std::io;
    use std::process::{Child, ExitStatus, Output, Stdio};

    pub struct Command;

    impl Command {
        pub fn new(_: &str) -> Self {
            Self
        }

        pub fn arg(&mut self, _: impl AsRef<OsStr>) -> &mut Self {
            self
        }

        pub fn args(&mut self, _: impl IntoIterator<Item = impl AsRef<OsStr>>) -> &mut Self {
            self
        }

        pub fn stdin(&mut self, _: Stdio) -> &mut Self {
            self
        }

        pub fn stdout(&mut self, _: Stdio) -> &mut Self {
            self
        }

        pub fn stderr(&mut self, _: Stdio) -> &mut Self {
            self
        }

        pub fn spawn(&mut self) -> io::Result<Child> {
            Err(io::ErrorKind::PermissionDenied.into())
        }

        pub fn output(&mut self) -> io::Result<Output> {
            Err(io::ErrorKind::PermissionDenied.into())
        }

        pub fn status(&mut self) -> io::Result<ExitStatus> {
            Err(io::ErrorKind::PermissionDenied.into())
        }
    }
}

pub mod wsl {
    /// O(1) process environment hint, never an authorization check.
    pub fn is_wsl() -> bool {
        cfg!(target_os = "linux") && std::env::var_os("WSL_DISTRO_NAME").is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::blocking::Command;
    use std::io::ErrorKind;

    #[test]
    fn ui_cannot_spawn_external_helpers() {
        for helper in ["rundll32.exe", "ps", "xdg-open", "grep", "../fake"] {
            let mut cmd = Command::new(helper);
            cmd.args(["--", "a;$(b) & c"]);
            assert!(
                cmd.spawn()
                    .is_err_and(|e| e.kind() == ErrorKind::PermissionDenied)
            );
            assert!(
                cmd.output()
                    .is_err_and(|e| e.kind() == ErrorKind::PermissionDenied)
            );
            assert!(
                cmd.status()
                    .is_err_and(|e| e.kind() == ErrorKind::PermissionDenied)
            );
        }
    }
}
