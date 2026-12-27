//! Native OS services exposed through safe Rust interfaces.

/// Standard per-user locations. Resolve on a worker, only on request.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum KnownFolder {
    Desktop,
    Downloads,
    Documents,
    Pictures,
    Music,
    Videos,
}

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{is_local_path, known_folder, local_drives, local_screen_pixels, open_local_dir};
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::{LocalDirectory, is_local_path, known_folder, local_drives, open_local_dir};
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
pub use windows::{d3d11, is_local_path, known_folder, local_drives};

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod unsupported {
    use super::KnownFolder;
    use std::{
        io,
        path::{Path, PathBuf},
    };

    pub fn known_folder(_: KnownFolder) -> io::Result<PathBuf> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn local_drives() -> io::Result<Vec<PathBuf>> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn is_local_path(_: &Path) -> bool {
        false
    }
}
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub use unsupported::{is_local_path, known_folder, local_drives};
