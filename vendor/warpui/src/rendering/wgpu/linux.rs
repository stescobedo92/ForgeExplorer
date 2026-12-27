//! Keep transient software-driver discovery out of the long-lived UI process.
//! A GPU, a missing backend, an override or any failure keeps normal wgpu selection.
use std::{
    os::unix::fs::MetadataExt,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use wgpu::{Backend, DeviceType};
use winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};

const REQUEST: &str = "FERRIC_X11_ADAPTER_PARENT";
const SOFTWARE: i32 = 73;
static REGISTERED: AtomicBool = AtomicBool::new(false);

fn cpu_only(devices: impl IntoIterator<Item = (Backend, DeviceType)>) -> bool {
    let (mut gl, mut vk) = (false, false);
    for device in devices {
        match device {
            (Backend::Gl, DeviceType::Cpu) => gl = true,
            (Backend::Vulkan, DeviceType::Cpu) => vk = true,
            _ => return false,
        }
    }
    gl && vk
}

fn same_program(parent: u32) -> Option<bool> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let actual = status.lines().find_map(|s| s.strip_prefix("PPid:"))?;
    if actual.trim().parse::<u32>().ok()? != parent {
        return Some(false);
    }
    let me = std::fs::metadata("/proc/self/exe").ok()?;
    let other = std::fs::metadata(format!("/proc/{parent}/exe")).ok()?;
    Some((me.dev(), me.ino()) == (other.dev(), other.ino()))
}

fn inspect() -> Option<bool> {
    // No window is created. Use the same owned X11 display type and descriptor
    // as the parent. Release all adapters before the event loop is dropped.
    let display = std::env::var("DISPLAY").ok()?;
    if !automatic() || !local_display(display.strip_prefix("unix/")?) {
        return None;
    }
    let events = winit::event_loop::EventLoop::new().ok()?;
    let display = events.owned_display_handle();
    if !matches!(
        display.display_handle().ok()?.as_raw(),
        RawDisplayHandle::Xlib(_) | RawDisplayHandle::Xcb(_)
    ) {
        return None;
    }
    let instance = super::new_instance(Box::new(display), false);
    let adapters = crate::r#async::block_on(instance.enumerate_adapters(wgpu::Backends::all()));
    Some(cpu_only(adapters.iter().map(|adapter| {
        let info = adapter.get_info();
        (info.backend, info.device_type)
    })))
}

/// Call after validating the normal command line, before starting application
/// services. Only a dedicated child of this exact image can run the probe.
pub fn register_x11_probe() -> Option<i32> {
    if let Some(request) = std::env::var_os(REQUEST) {
        let parent = request.to_str().and_then(|s| s.parse().ok());
        return Some(
            if parent.and_then(same_program) == Some(true) && inspect() == Some(true) {
                SOFTWARE
            } else {
                1
            },
        );
    }
    REGISTERED.store(true, Ordering::Release);
    None
}

fn local_display(value: &str) -> bool {
    let Some(value) = value.strip_prefix(':') else {
        return false;
    };
    let (server, screen) = value.split_once('.').unwrap_or((value, "0"));
    let number = |s: &str| !s.is_empty() && s.len() <= 5 && s.bytes().all(|b| b.is_ascii_digit());
    number(server)
        && number(screen)
        && server.parse::<u16>().is_ok_and(|n| n <= u16::MAX - 6000)
        && screen.parse::<u16>().is_ok()
}

// x11rb falls back to localhost TCP on bare display numbers. Always
// specify the Unix protocol explicitly for new connections.
pub(crate) fn unix_display() -> Option<String> {
    let display = std::env::var("DISPLAY").ok()?;
    local_display(&display).then(|| format!("unix/{display}"))
}

fn automatic() -> bool {
    [
        "WGPU_BACKEND",
        "WGPU_ADAPTER_NAME",
        "WGPU_POWER_PREF",
        "WAYLAND_DISPLAY",
        "WAYLAND_SOCKET",
    ]
    .iter()
    .all(|key| std::env::var_os(key).is_none())
}

pub(super) fn eligible(display: &dyn wgpu::wgt::WgpuHasDisplayHandle) -> bool {
    REGISTERED.load(Ordering::Acquire)
        && !cfg!(feature = "integration_tests")
        && automatic()
        && std::env::var("DISPLAY").is_ok_and(|v| local_display(&v))
        && matches!(
            display.display_handle().map(|h| h.as_raw()),
            Ok(RawDisplayHandle::Xlib(_) | RawDisplayHandle::Xcb(_))
        )
}

pub(super) fn probe() -> bool {
    // Pinned kernel image link, no PATH search, shell, CLI arguments, user
    // content or log stream. Always reap the child, even after timeout.
    let Some(display) = unix_display() else {
        return false;
    };
    let Ok(mut child) = Command::new("/proc/self/exe")
        .env("DISPLAY", display)
        .env(REQUEST, std::process::id().to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.code() == Some(SOFTWARE),
            Ok(None) if start.elapsed() < Duration::from_secs(2) => {
                std::thread::sleep(Duration::from_millis(2))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hardware_and_ambiguous_devices_always_keep_wgpu() {
        let cpu = [
            (Backend::Vulkan, DeviceType::Cpu),
            (Backend::Gl, DeviceType::Cpu),
        ];
        assert!(cpu_only(cpu));
        assert!(!cpu_only([]));
        assert!(!cpu_only(cpu[..1].iter().copied()));
        assert!(!cpu_only([cpu[1]; 2]));
        for kind in [
            DeviceType::IntegratedGpu,
            DeviceType::DiscreteGpu,
            DeviceType::VirtualGpu,
            DeviceType::Other,
        ] {
            for backend in [Backend::Gl, Backend::Vulkan] {
                assert!(!cpu_only(cpu.into_iter().chain([(backend, kind)])));
            }
        }
    }

    #[test]
    fn only_local_x11_display_numbers_are_eligible() {
        for valid in [":0", ":90.1"] {
            assert!(local_display(valid));
            use x11rb::reexports::x11rb_protocol::parse_display::{ConnectAddress, parse_display};
            let parsed = parse_display(Some(&format!("unix/{valid}"))).unwrap();
            let options = parsed.connect_instruction().collect::<Vec<_>>();
            assert!(matches!(options.as_slice(), [ConnectAddress::Socket(_)]));
        }
        for other in [
            "",
            ":",
            ":1.",
            ":0.1.2",
            "localhost:10",
            "tcp/host:0",
            ":-1",
            ":3/4",
            ":65536",
            ":59536",
            ":0.65536",
            "unix/:0",
            "unix:/tmp/socket",
            ":+1",
            ":0/../../tmp",
            ":０",
        ] {
            assert!(!local_display(other));
        }
    }
}
