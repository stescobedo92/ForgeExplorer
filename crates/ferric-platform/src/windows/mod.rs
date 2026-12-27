//! Local Windows locations. No directory opens or label lookups.

pub mod d3d11;
mod native;

use crate::KnownFolder;
use std::{
    io,
    path::{Path, PathBuf},
};

/// Resolve the current Shell redirection without creating or verifying the directory.
pub fn known_folder(folder: KnownFolder) -> io::Result<PathBuf> {
    let path = native::folder_path(folder)?;
    if !is_local_path(&path) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(path)
}

/// A snapshot of assigned local disk roots. Drive letters can change after return.
pub fn local_drives() -> io::Result<Vec<PathBuf>> {
    Ok(disk_roots(native::drive_mask()?, native::is_disk))
}

fn disk_roots(mask: u32, is_disk: impl Fn(u8) -> bool) -> Vec<PathBuf> {
    (b'A'..=b'Z')
        .filter(|&c| mask & (1 << (c - b'A')) != 0 && is_disk(c))
        .map(|c| PathBuf::from(format!("{}:\\", char::from(c))))
        .collect()
}

/// Checks syntax and the current DOS device mapping, without resolving any
/// component. Readers must still reject junctions and other reparse points.
pub fn is_local_path(path: &Path) -> bool {
    disk_letter(path).is_some_and(native::is_disk)
}

fn disk_letter(path: &Path) -> Option<u8> {
    // Validate raw spelling before Path::components can normalize "." or separators.
    // ASCII delimiters cannot occur inside encoded non-ASCII characters.
    let &[letter, b':', b'\\', ref rest @ ..] = path.as_os_str().as_encoded_bytes() else {
        return None;
    };
    if !letter.is_ascii_alphabetic() {
        return None;
    }
    if !rest.is_empty() {
        let names = rest.strip_suffix(b"\\").unwrap_or(rest);
        if !names.split(|&b| b == b'\\').all(valid_name) {
            return None;
        }
    }
    Some(letter.to_ascii_uppercase())
}

fn valid_name(name: &[u8]) -> bool {
    if name.is_empty()
        || matches!(name.last(), Some(b' ' | b'.'))
        || name.iter().any(|&c| c < 32 || b"<>:\"/|?*".contains(&c))
    {
        return false;
    }
    let stem = name
        .split(|&b| b == b'.')
        .next()
        .unwrap_or_default()
        .trim_ascii_end();
    if ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$", "CLOCK$"]
        .iter()
        .any(|word| stem.eq_ignore_ascii_case(word.as_bytes()))
    {
        return false;
    }
    // The Windows device aliases also accept the three superscript digits.
    !stem.split_at_checked(3).is_some_and(|(prefix, digit)| {
        (prefix.eq_ignore_ascii_case(b"COM") || prefix.eq_ignore_ascii_case(b"LPT"))
            && (matches!(digit, [b'0'..=b'9'])
                || ["¹", "²", "³"].iter().any(|s| digit == s.as_bytes()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assigned_local_disks_only_in_letter_order() {
        let mask = (1 << 2) | (1 << 25) | 1;
        let disks = disk_roots(mask, |letter| letter != b'C');
        assert_eq!(disks, [PathBuf::from(r"A:\"), PathBuf::from(r"Z:\")]);
        assert!(disk_roots(0, |_| true).is_empty());
    }

    #[test]
    fn validate_the_original_windows_spelling_before_any_native_lookup() {
        for name in [r"C:\", r"c:\中文\My Documents\", r"C:\.cache\company"] {
            assert_eq!(disk_letter(Path::new(name)), Some(b'C'));
        }
        for name in [
            "",
            "C:",
            "C:foo",
            r"\foo",
            r"\\host\share",
            "//host/share",
            r"\\?\C:\local",
            r"\\.\PhysicalDrive0",
            r"C:\a\..\b",
            r"C:\.\foo",
            r"C:\\host",
            "C:/mixed",
            r"C:\test/child",
            r"C:\a:b",
            "C:\\bad\0",
            r"C:\tail.",
            r"C:\tail ",
            r"C:\CoN.txt",
            r"C:\aux .log",
            r"C:\lpt²",
            r"C:\COM1",
            r"C:\NUL",
            r"C:\CONOUT$",
            r"C:\*",
            r"C:\?",
        ] {
            assert_eq!(disk_letter(Path::new(name)), None);
        }
    }
}
