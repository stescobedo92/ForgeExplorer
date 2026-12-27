//! Linux service boundary.

mod locations;
pub use locations::{is_local_path, known_folder, local_drives, open_local_dir};

use x11rb::{connection::Connection, rust_connection::RustConnection};

/// O(1) bounded input. An explicit Unix protocol prevents TCP fallback.
fn unix_display(value: &str) -> Option<String> {
    if value.len() > 12 {
        return None;
    }
    let local = value.strip_prefix(':')?;
    let mut numbers = local.split('.');
    let valid = |s: &str| s.bytes().all(|c| c.is_ascii_digit()) && s.parse::<u16>().is_ok();
    if !valid(numbers.next()?)
        || numbers.next().is_some_and(|s| !valid(s))
        || numbers.next().is_some()
    {
        return None;
    }
    Some(format!("unix/{value}"))
}

/// O(1) screen lookup after the X11 handshake. Call on a worker, only when
/// there is no active monitor geometry from the window manager.
pub fn local_screen_pixels() -> Option<(u16, u16)> {
    let display = unix_display(&std::env::var("DISPLAY").ok()?)?;
    let (connection, index) = RustConnection::connect(Some(&display)).ok()?;
    let screen = connection.setup().roots.get(index)?;
    Some((screen.width_in_pixels, screen.height_in_pixels))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn permit_only_local_numeric_displays_and_disable_tcp_fallback() {
        for display in [":0", ":127.1", ":11.0"] {
            assert_eq!(unix_display(display), Some(format!("unix/{display}")));
        }
        for display in [
            ":",
            "host:1",
            "localhost:10",
            ":2.",
            "unix:/tmp/file",
            ":1.2.3",
            ":0/../../tmp",
            ":+1",
            ":-1",
            ":65536",
            ":0\n",
            ":０",
        ] {
            assert_eq!(unix_display(display), None);
        }
    }
}
