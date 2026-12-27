//! Narrow Windows ABI boundary. No folder creation, media or volume probes.
#![allow(unsafe_code)]
#![deny(unsafe_op_in_unsafe_fn)]

use crate::KnownFolder;
use std::{
    ffi::{OsString, c_void},
    io,
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    ptr, slice,
};

#[repr(C)]
struct Guid {
    a: u32,
    b: u16,
    c: u16,
    tail: [u8; 8],
}

impl From<KnownFolder> for Guid {
    fn from(folder: KnownFolder) -> Self {
        // https://learn.microsoft.com/windows/win32/shell/knownfolderid
        let id: u128 = match folder {
            KnownFolder::Desktop => 0xb4bfcc3a_db2c_424c_b029_7fe99a87c641,
            KnownFolder::Downloads => 0x374de290_123f_4565_9164_39c4925e467b,
            KnownFolder::Documents => 0xfdd39ad0_238f_46af_adb4_6c85480369c7,
            KnownFolder::Pictures => 0x33e28130_4e1e_4676_835a_98395c3bc3bb,
            KnownFolder::Music => 0x4bd8d571_6d19_48d3_be97_422220080e43,
            KnownFolder::Videos => 0x18989b1d_99b5_455b_841c_ab7c74e4ddfc,
        };
        Self {
            a: (id >> 96) as u32,
            b: (id >> 80) as u16,
            c: (id >> 64) as u16,
            tail: (id as u64).to_be_bytes(),
        }
    }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLogicalDrives() -> u32;
    fn QueryDosDeviceW(name: *const u16, target: *mut u16, capacity: u32) -> u32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHGetKnownFolderPath(
        id: *const Guid,
        flags: u32,
        token: *mut c_void,
        out: *mut *mut u16,
    ) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoTaskMemFree(memory: *mut c_void);
}

pub(super) fn drive_mask() -> io::Result<u32> {
    // SAFETY: argument-free synchronous call, returns a value rather than a handle.
    let mask = unsafe { GetLogicalDrives() };
    if mask == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(mask)
    }
}

pub(super) fn is_disk(letter: u8) -> bool {
    if !letter.is_ascii_uppercase() {
        return false;
    }
    let name = [u16::from(letter), u16::from(b':'), 0];
    let mut output = [0u16; 1024];
    // SAFETY: name is a terminated drive designator. The writable array spans
    // exactly the advertised number of UTF-16 units. Neither pointer escapes.
    let count = unsafe { QueryDosDeviceW(name.as_ptr(), output.as_mut_ptr(), output.len() as u32) };
    output.get(..count as usize).is_some_and(current_disk)
}

fn current_disk(output: &[u16]) -> bool {
    // Only the first mapping is active. Previous mappings may remain in the buffer.
    let Some(end) = output.iter().position(|&c| c == 0) else {
        return false;
    };
    let Ok(target) = String::from_utf16(&output[..end]) else {
        return false;
    };
    target
        .strip_prefix(r"\Device\HarddiskVolume")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Owned shell output. A failure HRESULT can still return allocated memory.
struct ShellPath(*mut u16);

impl Drop for ShellPath {
    fn drop(&mut self) {
        // SAFETY: only SHGetKnownFolderPath writes this non-cloneable owner.
        // Its output requires CoTaskMemFree on every return path, including NULL.
        unsafe { CoTaskMemFree(self.0.cast()) }
    }
}

impl ShellPath {
    fn finish(self, status: i32) -> io::Result<PathBuf> {
        if status != 0 {
            return Err(io::ErrorKind::NotFound.into());
        }
        if !self.0.is_null() {
            for length in 0..32_768 {
                // SAFETY: a successful shell call guarantees an allocated,
                // NUL-terminated UTF-16 string. Each preceding unit was nonzero.
                if unsafe { self.0.add(length).read() } == 0 {
                    // SAFETY: we visited every unit in this prefix while holding
                    // its sole owner, and from_wide copies before the owner drops.
                    let units = unsafe { slice::from_raw_parts(self.0, length) };
                    return Ok(OsString::from_wide(units).into());
                }
            }
        }
        Err(io::ErrorKind::InvalidData.into())
    }
}

pub(super) fn folder_path(folder: KnownFolder) -> io::Result<PathBuf> {
    const KF_FLAG_DONT_VERIFY: u32 = 0x4000;
    let id = Guid::from(folder);
    let mut path = ShellPath(ptr::null_mut());
    // SAFETY: GUID has the Win32 layout and the writable out pointer starts
    // null. Passing a null token selects the current user. The shell does not
    // retain either pointer. Request current redirection without verifying it.
    let status =
        unsafe { SHGetKnownFolderPath(&id, KF_FLAG_DONT_VERIFY, ptr::null_mut(), &mut path.0) };
    path.finish(status)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guid_abi_and_missing_shell_output() {
        assert_eq!(size_of::<Guid>(), 16);
        assert_eq!(align_of::<Guid>(), 4);
        let id = Guid::from(KnownFolder::Desktop);
        assert_eq!((id.a, id.b, id.c), (0xb4bfcc3a, 0xdb2c, 0x424c));
        assert_eq!(id.tail, [0xb0, 0x29, 0x7f, 0xe9, 0x9a, 0x87, 0xc6, 0x41]);
        assert!(ShellPath(ptr::null_mut()).finish(-1).is_err());
        assert!(ShellPath(ptr::null_mut()).finish(0).is_err());
    }

    #[test]
    fn only_an_exact_current_volume_is_local() {
        let disk = |name: &str| current_disk(&name.encode_utf16().collect::<Vec<_>>());
        assert!(disk("\\Device\\HarddiskVolume12\0\\Device\\Mup\0\0"));
        for name in [
            "",
            "\\Device\\HarddiskVolume1",
            "\\Device\\HarddiskVolume\0",
            "\\Device\\HarddiskVolume1\\other\0",
            "\\Device\\HarddiskVolumeShadowCopy1\0",
            "\\Device\\Mup\0\\Device\\HarddiskVolume1\0",
            "\\??\\C:\\alias\0",
            "\\Device\\LanmanRedirector\\server\0",
            "\\Device\\CdRom1\0",
        ] {
            assert!(!disk(name));
        }
    }
}
