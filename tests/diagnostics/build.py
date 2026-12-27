"""Build a diagnostic-only copy with request counts. Product sources and lock stay intact."""

import os
from pathlib import Path
import runpy
import stat
import subprocess


ROOT = Path(__file__).resolve().parents[2]
PROBE = ROOT / "target" / "diagnostics"
SOURCE = PROBE / "source"
RELEASE = runpy.run_path(str(ROOT / "scripts/build-release.py"))
COUNTER = """[[package]]
name = "stats_alloc"
version = "0.1.10"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "5c0e04424e733e69714ca1bbb9204c1a57f09f5493439520f9f68c132ad25eec"

"""


def check_path(path):
    info = path.lstat()
    if stat.S_ISLNK(info.st_mode) or getattr(info, "st_file_attributes", 0) & 0x400:
        raise ValueError("Refusing linked diagnostic paths")


def edit(name, replacements, source=SOURCE):
    file = source / name
    data = file.read_text(encoding="utf8")
    for old, new in replacements:
        if data.count(old) != 1:
            raise RuntimeError(f"Expected a unique instrumentation point in {name}")
        data = data.replace(old, new)
    file.write_text(data, encoding="utf8", newline="\n")


def stage_source(probe):
    """Copy tracked build inputs only, never the development output tree."""
    verify_vendor = runpy.run_path(str(ROOT / "tests/check_vendor.py"))["verify_vendor"]
    verify_vendor()
    check_path(ROOT / "target")
    probe.mkdir()
    check_path(probe)
    source = probe / 'source'
    source.mkdir()
    inputs = subprocess.check_output(
        ["git", "ls-files", "-z", "--", "Cargo.toml", "Cargo.lock", "rust-toolchain.toml",
         "assets", "crates", "support", "vendor/warpui", "vendor/warpui_core",
         "scripts/fixtures.rs"], cwd=ROOT
    ).split(b"\0")
    for entry in filter(None, inputs):
        rel = Path(os.fsdecode(entry))
        if rel.is_absolute() or rel.drive or ".." in rel.parts:
            raise ValueError("Invalid input path")
        src = ROOT / rel
        for item in (src, *src.parents):
            if item == ROOT:
                break
            check_path(item)
        if not src.is_file():
            raise ValueError("Expected a regular build input")
        output = source / rel
        output.parent.mkdir(exist_ok=True, parents=True)
        with output.open("xb") as stream:
            stream.write(src.read_bytes())

    verify_vendor(source)
    return source


def stage():
    stage_source(PROBE)
    edit("Cargo.lock", [
        (' "pathfinder_color",\n "warpui_core",', ' "pathfinder_color",\n "stats_alloc",\n "warpui_core",'),
        ('[[package]]\nname = "strict-num"', COUNTER + '[[package]]\nname = "strict-num"'),
    ])
    edit("crates/ferric-ui/Cargo.toml", [
        ("[dependencies]", '[dependencies]\nstats_alloc = "=0.1.10"'),
    ])
    module = Path(__file__).with_name("allocations.rs")
    check_path(module)
    if not module.is_file():
        raise ValueError("Expected the diagnostic source file")
    with (SOURCE / "crates/ferric-ui/src/allocations.rs").open("xb") as stream:
        stream.write(module.read_bytes())
    edit("crates/ferric-app/src/main.rs", [
        ("fn main() -> TerminationResult {", "fn main() -> TerminationResult {\n    ferric_ui::allocations::MAIN.record();"),
        ("    builder.run(move |app| {", "    ferric_ui::allocations::BUILDER.record();\n    builder.run(move |app| {"),
        ("            if app.window_ids()", "            ferric_ui::allocations::finish();\n            if app.window_ids()"),
    ])
    edit("crates/ferric-ui/src/lib.rs", [
        ("mod assets;", "pub mod allocations;\nmod assets;"),
        ("        title: Some(en::TITLE.into()),", "        on_gpu_driver_selected: Some(Box::new(allocations::selected)),\n        title: Some(en::TITLE.into()),"),
        ("    let font = Cache::handle", "    allocations::CONTEXT.record();\n    let font = Cache::handle"),
        ("    app.register_fixed_bindings(", "    allocations::FONT.record();\n    app.register_fixed_bindings("),
        ("    app.add_window(", "    allocations::APPEARANCE.record();\n    app.add_window("),
        ("            ctx.focus_self();", "            allocations::VIEW.record();\n            ctx.on_next_frame_drawn(|| allocations::DRAWN.record());\n            ctx.focus_self();"),
        ("        paint::render(self, size.x(), size.y(), native, maximized)",
         "        let elements = paint::render(self, size.x(), size.y(), native, maximized);\n        allocations::ELEMENTS.record();\n        elements"),
    ])


def main():
    stage()
    compile_probe()


def compile_probe(probe=PROBE, *, frozen=False):
    check_path(probe)
    source = probe / 'source'
    check_path(source)
    for path in (probe / "release", probe / "release" / "ferric-app.exe", probe / "release" / "ferric-app"):
        if os.path.lexists(path):
            check_path(path)
    paths = RELEASE["mappings"]()
    env = dict(os.environ, CARGO_TARGET_DIR=str(probe),
               CARGO_ENCODED_RUSTFLAGS=RELEASE["encoded_flags"](paths))
    subprocess.run(["cargo", "build", "--frozen" if frozen else "--locked", "--release", "-p", "ferric-app"],
                   cwd=source, env=env, check=True)
    binary = probe / "release" / ("ferric-app.exe" if os.name == "nt" else "ferric-app")
    check_path(binary.parent)
    check_path(binary)
    RELEASE["check_bytes"](binary.read_bytes(), paths)
    print(f"Diagnostic image {binary.stat().st_size} bytes, path check passed.")
    return binary


if __name__ == "__main__":
    main()
