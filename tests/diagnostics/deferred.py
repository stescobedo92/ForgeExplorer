"""Windows-only lab variant. Keep the original WarpUI path on retry and reset."""

import hashlib


def apply(edit, source):
    module = "vendor/warpui/src/rendering/wgpu/mod.rs"
    device = "vendor/warpui/src/rendering/wgpu/resources.rs"
    window = "vendor/warpui/src/windowing/winit/window.rs"
    # Never narrow an explicit environment choice. Every reset, including loss of a
    # device after a successful draw, goes through the full original adapter search.
    state = """use std::sync::atomic::{AtomicBool, Ordering};
static FULL_SEARCH: AtomicBool = AtomicBool::new(false);

pub(crate) fn first_attempt() -> bool {
    cfg!(windows) && !FULL_SEARCH.load(Ordering::SeqCst)
        && wgpu::Backends::from_env().is_none()
}

"""
    edit(module, [
        ("static WGPU_INSTANCE:", state + "static WGPU_INSTANCE:"),
        ("pub fn reset_wgpu_instance(display_handle: Box<dyn WgpuHasDisplayHandle>) {",
         "pub fn reset_wgpu_instance(display_handle: Box<dyn WgpuHasDisplayHandle>) {\n    FULL_SEARCH.store(true, Ordering::SeqCst);"),
        ("fn wgpu_backend_options() -> wgpu::Backends {",
         "fn wgpu_backend_options() -> wgpu::Backends {\n"
         "    if first_attempt() { return wgpu::Backends::DX12; }"),
    ], source)

    # Reject every downranked adapter in the fast path. In the injected failure
    # run, reject the whole first set before any device request, including CPU.
    guard = """        .filter(|adapter| {
            !super::first_attempt() ||
                (std::env::var_os("FERRIC_PROBE_REJECT_PRIMARY").is_none()
                && adapter_stability_sort_func(&adapter.get_info(), windowing_system,
                    downrank_non_nvidia_vulkan_adapters) == AdapterSupport::Supported)
        })
"""
    selected = """            if std::env::var_os("FERRIC_PROBE_REPORT").is_some() {
                eprintln!("selected {:?} {:?}", adapter_info.backend, adapter_info.device_type);
            }
"""
    edit(device, [
        ("        .filter_map(|adapter| {\n            let config = create_surface_config",
         guard + "        .filter_map(|adapter| {\n            let config = create_surface_config"),
        ("            on_gpu_device_selected(device_info_from_adapter_info(adapter_info));",
         selected + "            on_gpu_device_selected(device_info_from_adapter_info(adapter_info));"),
    ], source)

    retry = """            );
            let resources = match create() {
                Err(_) if crate::rendering::wgpu::first_attempt() => {
                    if std::env::var_os("FERRIC_PROBE_REPORT").is_some() {
                        eprintln!("retry");
                    }
                    crate::rendering::wgpu::reset_wgpu_instance(
                        Box::new(window_target.owned_display_handle())
                    );
                    create()?
                }
                result => result?,
            };

            enable_decorations_if_needed(&window, &resources.adapter.get_info());"""
    edit(window, [
        ("            let resources = Resources::new(\n                window.clone(),",
         "            let create = || Resources::new(\n                window.clone(),"),
        ("            )?;\n\n            enable_decorations_if_needed(&window, &resources.adapter.get_info());", retry),
    ], source)
    return {name: hashlib.sha256((source / name).read_bytes()).hexdigest()
            for name in (module, device, window)}
