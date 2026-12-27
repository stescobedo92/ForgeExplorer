"""Run the existing Windows tests on an isolated renderer pair, in serial blocks."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import subprocess
import sys


HERE = Path(__file__).resolve().parent
BUILD = runpy.run_path(str(HERE / "build.py"))
ROOT = BUILD["ROOT"]
TARGET = ROOT / "target"
VARIANTS = ("control", "memory")
TESTS = (
    "tests/diagnostics/windows.ps1", "tests/measure_windows_focus.ps1",
    "tests/profile_windows.ps1", "tests/WindowsAllocationProfile.cs",
    "tests/load_windows_capture.ps1", "tests/WindowsCapture.cs",
    "tests/smoke_windows.ps1", "tests/shell_frames.json", "assets/icons/app-icon.ico",
)


def regular(path):
    for component in (path, *path.parents):
        if component == ROOT:
            break
        BUILD["check_path"](component)
    if not path.is_file() or not path.is_relative_to(ROOT):
        raise ValueError("Unexpected input path")
    return path


def copy(src, dst):
    regular(src)
    dst.parent.mkdir(parents=True, exist_ok=True)
    with dst.open("xb") as stream:
        stream.write(src.read_bytes())


def check_image(root, report):
    binary = regular(root / "release/ferric-app.exe")
    if hashlib.sha256(binary.read_bytes()).hexdigest() != report["sha256"]:
        raise ValueError("Unexpected image")
    return binary


def prepare():
    reports = {}
    for variant in VARIANTS:
        probe = TARGET / ("render-" + variant)
        report = json.loads(regular(probe / "manifest.json").read_bytes())
        if report["variant"] != variant:
            raise ValueError("Wrong experiment")
        check_image(probe, report)
        reports[variant] = report
    a, b = reports.values()
    for field in ("tree", "core_tree", "wgpu_only", "graph", "manifest", "lock", "revision", "resource_before", "packages"):
        if a[field] != b[field]:
            raise ValueError("Mismatched builds")
    if (a["resource_before"] != a["resource_after"] or a["resource_after"] == b["resource_after"]
            or a["sha256"] == b["sha256"]):
        raise ValueError("Expected one modified variant")
    return reports


def stage(root, variant, report):
    root.mkdir()
    probe = TARGET / ("render-" + variant)
    copy(check_image(probe, report), root / "target/release/ferric-app.exe")
    for name in TESTS:
        copy(ROOT / name, root / name)
    check_image(root / "target", report)
    env = dict(os.environ, CARGO_TARGET_DIR=str(root / "target"))
    subprocess.run([sys.executable, "-I", "tests/security_cli.py"], cwd=ROOT,
                   env=env, check=True, timeout=90)


def run(root, name, *args, mask="default"):
    env = os.environ.copy()
    for key in ("WGPU_BACKEND", "WARP_USE_DIRECT_COMPOSITION",
                "FERRIC_PROBE_REPORT", "FERRIC_PROBE_REJECT_PRIMARY"):
        env.pop(key, None)
    if mask != "default":
        env["WGPU_BACKEND"] = mask
    proc = subprocess.run(["pwsh", "-NoProfile", "-NonInteractive", "-File",
                           str(regular(root / "tests" / name)), *args],
                          cwd=root, env=env, check=True, stdout=subprocess.PIPE)
    return proc.stdout


def capture(root, mask):
    raw = run(root, "smoke_windows.ps1", "-Shell", "-Capture", "-HomeLayout", mask=mask)
    folder, = set(re.findall(rb"smoke-[0-9a-f]{32}", raw))
    name = folder.decode("ascii")
    src = root / "target" / name
    dst = TARGET / name
    BUILD["check_path"](src)
    dst.mkdir()
    frames = list(src.glob("windows-*.png"))
    names = ("x64", "dark", "system", "tabs", "hidden-nav", "details", "list", "collapsed", "no-recent")
    if {p.name for p in frames} != {f"windows-{name}.png" for name in names}:
        raise ValueError("Expected nine private client frames")
    for path in frames:
        copy(path, dst / path.name)
    return name


def measure(root, report, mask, mode):
    check_image(root / "target", report)
    if mode == "residency":
        raw = run(root, "profile_windows.ps1", "-Backend", mask)
        data = json.loads(raw)
        row, = data["runs"]
        if row["backend_request"] != mask or row["exit_code"] != 0 or "failure" in row:
            raise ValueError("Incomplete allocation run")
        result = row["samples"]
    else:
        raw = run(root, "diagnostics/windows.ps1", "-Mode", mode, "-Backend", mask)
        data = json.loads(raw)
        result = data["samples"][mask]
    if data["sha256"] != report["sha256"]:
        raise ValueError("Unexpected trial image")
    check_image(root / "target", report)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("residency", "interactive", "transitions", "visual"))
    mode = parser.parse_args().mode
    if os.name != "nt":
        raise SystemExit("Windows only")
    reports = prepare()
    folder = TARGET / ("pair-" + mode)
    folder.mkdir()
    for variant in VARIANTS:
        stage(folder / variant, variant, reports[variant])
    results = {}
    for mask, order in (("default", VARIANTS), ("dx12", VARIANTS[::-1])):
        results[mask] = rows = {}
        for variant in order:
            print(mode, mask, variant, flush=True)
            root = folder / variant
            report = reports[variant]
            if mode == "visual":
                rows[variant] = capture(root, mask)
                check_image(root / "target", report)
            else:
                rows[variant] = measure(root, report, mask, mode)
        if mode == "visual":
            diffs = json.loads(run(ROOT, "diagnostics/windows_visual.ps1",
                                   "-Baseline", rows["control"], "-Compare", rows["memory"]))
            change, = diffs["comparisons_in_input_order"]
            results[mask] = dict(control_vs_checked_in=diffs["baseline_vs_checked_in"],
                                 memory_vs_control=change)
    with (folder / "report.json").open("x", encoding="utf8") as stream:
        json.dump(dict(builds=reports, mode=mode, results=results), stream, indent=2)


if __name__ == "__main__":
    main()
