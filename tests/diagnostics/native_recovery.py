"""Inject local Windows transport failures only into a private copy of tracked sources."""
from pathlib import Path
import hashlib
import json
import os
import runpy
import subprocess


BUILD = runpy.run_path(str(Path(__file__).with_name("build.py")))
ROOT = BUILD["ROOT"]
PROBE = ROOT / "target" / "native-transport"
NATIVE = "crates/ferric-platform/src/windows/d3d11.rs"
RESOURCES = "vendor/warpui/src/rendering/wgpu/resources.rs"


def prepare():
    if os.name != "nt" or os.environ.get("CI"):
        raise RuntimeError("Local Windows diagnostic only")
    source = BUILD["stage_source"](PROBE)
    edit = BUILD["edit"]
    # A positive native marker is only emitted after a non-occluded Present.
    edit(NATIVE, [
        ("fn local_console() -> bool {", '''fn reject(at: &str) -> Result<()> {
    if std::env::var("FERRIC_LAB_FAILURE").as_deref() == Ok(at) {
        eprintln!("rejected {at}");
        return Err(Unavailable);
    }
    Ok(())
}
fn local_console() -> bool {'''),
        ("    pub fn probe() -> Result<Self> {",
         '    pub fn probe() -> Result<Self> {\n        reject("device")?;'),
        ("        canvas.create_target()?;", '        reject("target")?;\n        canvas.create_target()?;'),
        ("        if !valid_size(size) || !current || !local_console() {",
         '        let current = current && reject("composition").is_ok();\n'
         '        if !valid_size(size) || !current || !local_console() {'),
        ("                self.swap.ResizeBuffers(", '                reject("resize")?;\n                self.swap.ResizeBuffers('),
        ("            let status = self.swap.Present(0, DXGI_PRESENT(0));",
         '''            use std::sync::atomic::{AtomicBool, Ordering};
            static PRESENTED: AtomicBool = AtomicBool::new(false);
            reject(if PRESENTED.load(Ordering::Relaxed) { "after" } else { "first" })?;
            let status = self.swap.Present(0, DXGI_PRESENT(0));
            if status.is_ok() && status != DXGI_STATUS_OCCLUDED {
                eprintln!("presented Dx11 IntegratedGpu");
                PRESENTED.store(true, Ordering::Relaxed);
            }'''),
    ], source)
    edit(RESOURCES, [
        ("            on_gpu_device_selected(device_info_from_adapter_info(adapter_info));",
         '''            eprintln!("selected {:?} {:?}", adapter_info.backend, adapter_info.device_type);
            on_gpu_device_selected(device_info_from_adapter_info(adapter_info));''')
    ], source)
    # Keep the instrumented binary separate and retain only hashes in reports.
    env = dict(os.environ, CARGO_TARGET_DIR=str(PROBE), CARGO_PROFILE_DEV_DEBUG="0")
    subprocess.run(["cargo", "build", "--frozen", "-p", "ferric-app"], cwd=source, env=env,
                   check=True, timeout=1800)
    binary = PROBE / "debug/ferric-app.exe"
    for item in binary.parent, binary:
        BUILD["check_path"](item)
    def sha(path):
        return hashlib.sha256(path.read_bytes()).hexdigest()
    report = {"debug_sha256": sha(binary), "lock": sha(source / "Cargo.lock"),
              "modified": {path: sha(source / path) for path in (NATIVE, RESOURCES)}}
    with (PROBE / "probe.json").open("x", encoding="utf8") as output:
        json.dump(report, output, indent=2)


if __name__ == "__main__":
    prepare()
