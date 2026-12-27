#[cfg(target_os = "linux")]
pub(crate) mod linux;
#[cfg(target_os = "linux")]
pub use linux::register_x11_probe;
pub mod renderer;
mod resources;
mod shader_types;
mod texture_with_bind_group;

use std::sync::{Arc, LazyLock, Mutex};

pub use renderer::Renderer;
pub use resources::{Resources, adapter_has_rendering_offset_bug};
use wgpu::wgt::WgpuHasDisplayHandle;

use crate::platform::GraphicsBackend;
#[cfg(not(target_family = "wasm"))]
use crate::{rendering::GPUPowerPreference, windowing};

// The event loop owns initialization. Publish the worker before returning so no
// startup channel or thread handshake is needed. A reset must drain its predecessor.
#[cfg(windows)]
type Probe = std::thread::JoinHandle<Option<ferric_platform::d3d11::Hardware>>;

#[cfg(target_os = "linux")]
type Probe = std::thread::JoinHandle<bool>;

enum Instance {
    #[cfg(any(windows, target_os = "linux"))]
    Deferred {
        probe: Option<Probe>,
        fallback: Box<dyn FnOnce() -> Arc<wgpu::Instance> + Send>,
    },
    #[cfg(not(target_family = "wasm"))]
    Starting(std::thread::JoinHandle<Arc<wgpu::Instance>>),
    Ready(Arc<wgpu::Instance>),
}

impl Instance {
    fn drain(self) {
        #[cfg(any(windows, target_os = "linux"))]
        if let Self::Deferred { probe, .. } = self {
            if let Some(worker) = probe {
                drop(worker.join());
            }
            return;
        }
        drop(self.finish());
    }

    fn finish(self) -> Arc<wgpu::Instance> {
        match self {
            #[cfg(not(target_family = "wasm"))]
            Self::Starting(worker) => match worker.join() {
                Ok(instance) => instance,
                Err(panic) => std::panic::resume_unwind(panic),
            },
            #[cfg(any(windows, target_os = "linux"))]
            Self::Deferred { probe, fallback } => {
                if let Some(worker) = probe {
                    drop(worker.join());
                }
                fallback()
            }
            Self::Ready(instance) => instance,
        }
    }
}

static WGPU_INSTANCE: LazyLock<Mutex<Option<Instance>>> = LazyLock::new(Mutex::default);

/// Drops and recreates the global shared instance for genuine recovery.
pub fn reset_wgpu_instance(display_handle: Box<dyn WgpuHasDisplayHandle>) {
    {
        let mut slot = WGPU_INSTANCE
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(previous) = slot.take() {
            previous.drain();
        }
    }
    start(display_handle, false);
}

/// Initializes the global wgpu instance.  This MUST be called before [`get_wgpu_instance()`].
pub fn init_wgpu_instance(display_handle: Box<dyn WgpuHasDisplayHandle>) {
    start(display_handle, true);
}

#[cfg(windows)]
pub(crate) fn take_hardware() -> Option<ferric_platform::d3d11::Hardware> {
    let mut slot = WGPU_INSTANCE
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let Instance::Deferred { probe, .. } = slot.as_mut()? else {
        return None;
    };
    probe.take()?.join().ok().flatten()
}

#[cfg(target_os = "linux")]
pub(crate) fn take_software() -> bool {
    let probe = {
        let mut slot = WGPU_INSTANCE.lock().unwrap_or_else(|err| err.into_inner());
        let Some(Instance::Deferred { probe, .. }) = slot.as_mut() else {
            return false;
        };
        probe.take()
    };
    probe.is_some_and(|handle| handle.join().unwrap_or(false))
}

fn new_instance(
    display_handle: Box<dyn WgpuHasDisplayHandle>,
    disable_dcomp: bool,
) -> Arc<wgpu::Instance> {
    let dx12_shader_compiler = get_dx12_shader_compiler();
    Arc::new(wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu_backend_options(),
        backend_options: wgpu::BackendOptions {
            dx12: wgpu::Dx12BackendOptions {
                presentation_system: if disable_dcomp {
                    wgpu::wgt::Dx12SwapchainKind::DxgiFromHwnd
                } else {
                    wgpu::wgt::Dx12SwapchainKind::DxgiFromVisual
                },
                shader_compiler: dx12_shader_compiler.unwrap_or(wgpu::Dx12Compiler::Fxc),
                ..Default::default()
            },
            ..Default::default()
        },
        flags: wgpu::InstanceFlags::empty(),
        memory_budget_thresholds: Default::default(),
        display: Some(display_handle),
    }))
}

fn start(display_handle: Box<dyn WgpuHasDisplayHandle>, _initial: bool) {
    // Check whether DirectComposition should be explicitly disabled on Windows.
    let disable_dcomp = std::env::var("WARP_USE_DIRECT_COMPOSITION")
        .ok()
        .is_some_and(|val| {
            let val = val.to_lowercase();
            val == "0" || val == "false"
        });

    #[cfg(target_os = "linux")]
    let check_cpu = _initial && linux::eligible(display_handle.as_ref());
    let create_instance = move || new_instance(display_handle, disable_dcomp);

    // wgpu 30 receives the event loop's explicit X11 or Wayland handle above.
    // Never mutate the process environment from this thread.
    let mut slot = WGPU_INSTANCE
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    slot.get_or_insert_with(|| {
        // A user mask, composition override, integration captures and device
        // recovery always use the full original wgpu initialization path.
        #[cfg(windows)]
        if _initial
            && !cfg!(feature = "integration_tests")
            && std::env::var_os("WGPU_BACKEND").is_none()
            && std::env::var_os("WARP_USE_DIRECT_COMPOSITION").is_none()
            && let Ok(probe) =
                std::thread::Builder::new().spawn(|| ferric_platform::d3d11::Hardware::probe().ok())
        {
            return Instance::Deferred {
                probe: Some(probe),
                fallback: Box::new(create_instance),
            };
        }
        #[cfg(target_os = "linux")]
        if check_cpu && let Ok(probe) = std::thread::Builder::new().spawn(linux::probe) {
            return Instance::Deferred {
                probe: Some(probe),
                fallback: Box::new(create_instance),
            };
        }
        #[cfg(target_family = "wasm")]
        return Instance::Ready(create_instance());
        #[cfg(not(target_family = "wasm"))]
        Instance::Starting(std::thread::spawn(create_instance))
    });
}

fn try_get_wgpu_instance() -> Option<Arc<wgpu::Instance>> {
    let mut slot = WGPU_INSTANCE
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if let Some(Instance::Ready(instance)) = slot.as_ref() {
        return Some(Arc::clone(instance));
    }
    let instance = slot.take()?.finish();
    *slot = Some(Instance::Ready(Arc::clone(&instance)));
    Some(instance)
}

/// Wait for any in-flight initialization before process teardown, without
/// enumerating adapters or creating a new device or display.
pub fn finish_initialization() {
    #[cfg(target_os = "linux")]
    {
        let mut slot = WGPU_INSTANCE.lock().unwrap_or_else(|err| err.into_inner());
        if let Some(Instance::Deferred { probe, .. }) = slot.as_mut() {
            if let Some(worker) = probe.take() {
                drop(worker.join());
            }
            return;
        }
    }
    #[cfg(not(windows))]
    drop(try_get_wgpu_instance());
    #[cfg(windows)]
    let mut slot = WGPU_INSTANCE
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    #[cfg(windows)]
    if let Some(instance) = slot.take() {
        instance.drain();
    }
}

/// Helper function to get a [`wgpu::Instance`].
///
/// This should always be used over [`wgpu::Instance::new`] or
/// [`wgpu::Instance::default`] to ensure that configuration is consistent
/// across the app.
fn get_wgpu_instance() -> Arc<wgpu::Instance> {
    try_get_wgpu_instance().expect("wgpu instance should have been initialized")
}

/// Returns the set of wgpu backends that we can select from.
fn wgpu_backend_options() -> wgpu::Backends {
    wgpu::Backends::from_env().unwrap_or(wgpu::Backends::all())
}

#[cfg(not(target_family = "wasm"))]
pub async fn print_wgpu_adapters(
    gpu_power_preference: GPUPowerPreference,
    backend_preference: Option<GraphicsBackend>,
    windowing_system: Option<windowing::System>,
) {
    let instance = get_wgpu_instance();
    let backends = wgpu_backend_options();
    let adapters = instance.enumerate_adapters(backends).await;

    let sorted = resources::sort_adapters(
        adapters,
        backend_preference.and_then(to_wgpu_backend),
        &gpu_power_preference,
        windowing_system,
        // This value is only ever true after failing to render frames, which we never attempt when
        // running in this mode.
        false, /* downrank_non_nvidia_vulkan_adapters */
    );

    for adapter in sorted {
        let info = adapter.get_info();
        let device_type = info.device_type;
        let device_name = info.name;
        let backend = info.backend;
        let driver = if info.driver.is_empty() {
            "?"
        } else {
            &info.driver
        };
        let driver_info = if info.driver_info.is_empty() {
            String::new()
        } else {
            format!(" ({})", info.driver_info)
        };
        println!(
            "{device_type:?}: {device_name}\n\tBackend: {backend:?}\n\tDriver: {driver}{driver_info}"
        );
    }
}

/// Returns `true` if a low power GPU is available for rendering. Typically, this is true for
/// machines with two GPUs -- a dedicated discrete high-performance GPU and a lower power
/// integrated GPU.
#[cfg(not(target_family = "wasm"))]
pub async fn is_low_power_gpu_available() -> bool {
    let Some(instance) = try_get_wgpu_instance() else {
        return false;
    };
    instance
        .enumerate_adapters(::wgpu::Backends::all())
        .await
        .iter()
        .any(|adapter| adapter.get_info().device_type == ::wgpu::DeviceType::IntegratedGpu)
}

#[cfg(target_family = "wasm")]
pub async fn is_low_power_gpu_available() -> bool {
    // We return false here because we only support WebGL (not WebGPU) on the web and the former
    // does not allow configuration of a low or high power GPU.
    false
}

#[cfg(windows)]
fn get_dx12_shader_compiler() -> Option<wgpu::Dx12Compiler> {
    let dxc_path = crate::platform::windows::DXC_PATH.get()?;

    dxc_path
        .as_ref()
        .map(|dxc_path| wgpu::Dx12Compiler::DynamicDxc {
            dxc_path: dxc_path.dxc_path.clone(),
        })
}

#[cfg(not(windows))]
fn get_dx12_shader_compiler() -> Option<wgpu::Dx12Compiler> {
    None
}

/// Converts a [`wgpu::Backend`] to a [`GraphicsBackend`].
#[cfg_attr(target_os = "macos", expect(dead_code))]
pub(crate) fn from_wgpu_backend(backend: wgpu::Backend) -> GraphicsBackend {
    match backend {
        wgpu::Backend::Noop => GraphicsBackend::Empty,
        wgpu::Backend::Vulkan => GraphicsBackend::Vulkan,
        wgpu::Backend::Metal => GraphicsBackend::Metal,
        wgpu::Backend::Dx12 => GraphicsBackend::Dx12,
        wgpu::Backend::Gl => GraphicsBackend::Gl,
        wgpu::Backend::BrowserWebGpu => GraphicsBackend::BrowserWebGpu,
    }
}

/// Converts a [`GraphicsBackend`] to a [`wgpu::Backend`].
pub(crate) fn to_wgpu_backend(backend: GraphicsBackend) -> Option<wgpu::Backend> {
    Some(match backend {
        GraphicsBackend::Dx11 => return None,
        #[cfg(target_os = "linux")]
        GraphicsBackend::X11Software => return None,
        GraphicsBackend::Empty => wgpu::Backend::Noop,
        GraphicsBackend::Dx12 => wgpu::Backend::Dx12,
        GraphicsBackend::Vulkan => wgpu::Backend::Vulkan,
        GraphicsBackend::Gl => wgpu::Backend::Gl,
        GraphicsBackend::Metal => wgpu::Backend::Metal,
        GraphicsBackend::BrowserWebGpu => wgpu::Backend::BrowserWebGpu,
    })
}

/// Keep enumeration available on demand without paying for every graphics
/// driver when an application never opens its backend selector.
#[cfg(any(windows, target_os = "linux"))]
pub(crate) fn supported_with(
    window: Arc<winit::window::Window>,
    primary: GraphicsBackend,
) -> Vec<GraphicsBackend> {
    let mut supported = vec![primary];
    let instance = get_wgpu_instance();
    if let Ok(surface) = instance.create_surface(window) {
        for adapter in crate::r#async::block_on(instance.enumerate_adapters(wgpu_backend_options()))
        {
            let backend = from_wgpu_backend(adapter.get_info().backend);
            if !supported.contains(&backend) && adapter.is_surface_supported(&surface) {
                supported.push(backend);
            }
        }
    }
    supported
}
