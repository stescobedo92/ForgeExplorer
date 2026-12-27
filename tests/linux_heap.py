"""Attribute the live heap of the Phase 1 child using Ubuntu Heaptrack 1.5.0."""

from collections import Counter
import gzip
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from linux_backends import MODES, SHA256, child, environment, isolated_display
from measure_linux import digest
from smoke_linux import verify_window

# Exact tools extracted from the signed Ubuntu 26.04 amd64 archive.
TOOLS = {
    "lib/heaptrack/libheaptrack_preload.so":
        "e7304fb4e62b8cb99228f7d86a4a1b1adb9de61770712ad3b0c2a211f436fb0f",
    "lib/heaptrack/libexec/heaptrack_interpret":
        "2a9cee138a829fe7d72b8452ed0ca1d4a7273825789a962eae996b87e40ebc49",
    "bin/heaptrack_print":
        "99022bd2333c4d503c7b11db69a4d8f2801d900caf3ef957a0030b2c334ec118",
}
LIBRARIES = {
    "libdw-0.194.so":
        "90800ff93118a11d544273bc31a629587395f0d51d98465beb9cab67d85e183a",
    "libboost_filesystem.so.1.90.0":
        "8092f4e043bd199619cd4d2a759edeab53bfee30bee1004dd07ce43b5107ecd6",
    "libboost_iostreams.so.1.90.0":
        "b5e56950ef7d16cac95eb13c82a862c3545e1da7b65ca87896c3f4f5dd28343b",
    "libboost_program_options.so.1.90.0":
        "75529301ff03bb97322e324aa0bce48abf3cc24d7e56ac2b5bb4d75d71e841bd",
}


def component(raw):
    """Only fixed group labels leave the parser. Drop all symbol and path text."""
    name = raw.rsplit(b"/", 1)[-1]
    if name == b"ferric-app":
        return "application"
    for prefix, group in (
        (b"libLLVM", "llvm"),
        (b"libvulkan_lvp", "lavapipe"),
        (b"libvulkan", "vulkan_loader"),
        (b"libgallium", "gallium"),
        ((b"libGL", b"libEGL", b"libdrm", b"libglapi"), "graphics"),
        ((b"libX", b"libxcb", b"libxkb"), "x11"),
        ((b"libfontconfig", b"libfreetype", b"libharfbuzz"), "font_system"),
        ((b"libc.", b"libstdc++", b"libgcc_s", b"ld-linux", b"libpthread"), "runtime"),
    ):
        if name.startswith(prefix):
            return group
    return "other"


def summarize(lines, sample_ms=29000):
    """Replay the version 3 interpreted stream in one pass, excluding all addresses."""
    # Strings, instruction pointers and trace nodes reserve index zero.
    strings, frames, traces = ["unknown"], ["unknown"], ["unknown"]
    allocations = []
    live = Counter()
    current = count = requested = peak = timestamp = 0
    idle = None
    version = False
    for line in lines:
        kind = line[:1]
        if kind == b"v":
            if version or line.split() != [b"v", b"10500", b"3"]:
                raise ValueError("Unexpected Heaptrack format")
            version = True
        elif kind == b"s":
            strings.append(component(line.split(b" ", 2)[2].rstrip(b"\n")))
        elif kind == b"i":
            frames.append(strings[int(line.split()[2], 16)])
        elif kind == b"t":
            frame, parent = (int(x, 16) for x in line[2:].split())
            group = frames[frame]
            # Attribute runtime wrappers to their nearest caller when known.
            if group in ("runtime", "unknown") and traces[parent] != "unknown":
                group = traces[parent]
            traces.append(group)
        elif kind == b"a":
            size, trace = (int(x, 16) for x in line[2:].split())
            allocations.append((size, traces[trace]))
        elif kind in (b"+", b"-"):
            size, group = allocations[int(line[2:], 16)]
            if kind == b"-":
                size = -size
            else:
                count += 1
                requested += size
            live[group] += size
            if live[group] < 0:
                raise ValueError("Unbalanced heap records")
            current += size
            if current > peak:
                peak = current
                at_peak = dict(live)
        elif kind == b"c":
            timestamp = int(line[2:], 16)
            if idle is None and timestamp >= sample_ms:
                idle = {"at_ms": timestamp, "live_bytes": current, "groups": dict(live)}
    if not version or not peak or not idle or not 0 < idle["live_bytes"] <= peak:
        raise ValueError("Missing peak or live sample")
    return {
        "allocation_events": count,
        "cumulative_requested_bytes": requested,
        "peak_live_bytes": peak,
        "peak_groups": at_peak,
        "idle": idle,
    }


def tools():
    base = Path(os.environ["FERRIC_BUILD"]) / "phase1-linux-profiler"
    if (any(c.isspace() or c in ":;$" for c in str(base)) or not base.is_absolute()
            or base.resolve() != base or base.stat().st_uid != os.getuid()
            or base.stat().st_mode & 0o077):
        raise RuntimeError("Require a private profiler directory")
    prefix = base / "deps/usr"
    libs = prefix / "lib/x86_64-linux-gnu"
    if ({p.name for p in libs.iterdir()} != set(LIBRARIES) | {"libdw.so.1"}
            or (libs / "libdw.so.1").resolve() != libs / "libdw-0.194.so"):
        raise RuntimeError("Unexpected analyzer libraries")
    for directory, expected_files in ((prefix, TOOLS), (libs, LIBRARIES)):
        for name, expected in expected_files.items():
            path = directory / name
            if path.resolve() != path or digest(path) != expected:
                raise RuntimeError("Unverified Heaptrack tool")
    return base, prefix


def analyze(prefix, directory, raw):
    # The analyzer processes have no inherited loader, network symbol service or display.
    env = {
        "PATH": "/usr/bin:/bin",
        "LD_LIBRARY_PATH": str(prefix / "lib/x86_64-linux-gnu"),
        "HOME": str(directory),
        "TMPDIR": str(directory),
    }
    data = directory / "interpreted"
    with raw.open("rb") as source, data.open("xb") as output:
        subprocess.run(
            [prefix / "lib/heaptrack/libexec/heaptrack_interpret"],
            stdin=source, stdout=output, stderr=subprocess.DEVNULL,
            check=True, timeout=45, env=env,
        )
    with data.open("rb") as stream:
        report = summarize(stream)
    # Independently verify the exact global peak using the standard collapsed stacks.
    gzip_path = directory / "data.gz"
    with data.open("rb") as source, gzip.open(gzip_path, "xb", compresslevel=1) as compressed:
        while block := source.read(65536):
            compressed.write(block)
    flame = directory / "stacks"
    subprocess.run(
        [prefix / "bin/heaptrack_print", "-f", gzip_path, "-m", "0", "-p", "0", "-a", "0",
         "-T", "0", "-F", flame, "--flamegraph-cost-type", "peak"],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=True, timeout=45, env=env,
    )
    with flame.open("rb") as lines:
        checked = sum(int(line.rsplit(b" ", 1)[1]) for line in lines)
    if checked != report["peak_live_bytes"]:
        raise ValueError("Heaptrack stack total disagrees with replay")
    report["heaptrack_print_peak_bytes"] = checked
    return report


def record(server, mode, base, prefix):
    # The temporary directory is private and deleted before any report is emitted.
    with tempfile.TemporaryDirectory(dir=base) as scratch:
        directory = Path(scratch)
        raw = directory / "allocations"
        raw.touch(mode=0o600, exist_ok=False)
        env = environment(mode)
        env["LD_PRELOAD"] = str(prefix / "lib/heaptrack/libheaptrack_preload.so")
        env["DUMP_HEAPTRACK_OUTPUT"] = str(raw)
        with child(server, env) as (app, window, _, _):
            try:
                app.wait(timeout=30)
            except subprocess.TimeoutExpired:
                verify_window(server, app, window)
            else:
                raise RuntimeError("Early exit of the measured process")
        if not 0 < raw.stat().st_size <= 128 * 1024 * 1024:
            raise RuntimeError("Missing or excessive trace")
        try:
            return {"backend": mode, **analyze(prefix, directory, raw)}
        except (ValueError, IndexError, OSError, subprocess.SubprocessError):
            raise RuntimeError("Heap trace validation failed") from None


class HeapTests(unittest.TestCase):
    DATA = (
        b"v 10500 3\ns 17 /private/dir/ferric-app\ns 9 libc.so.6\n"
        b"i 100 1\ni 110 2\nt 1 0\nt 2 1\na 40 2\na 10 1\n"
        b"+ 0\n+ 1\n- 1\nc 20\n"
    )

    def test_runtime_wrapper_delegates_without_paths(self):
        report = summarize(self.DATA.splitlines(), 32)
        self.assertEqual(report["peak_groups"], {"application": 80})
        self.assertEqual(report["idle"]["groups"], {"application": 64})
        self.assertNotIn("private", json.dumps(report))

    def test_reject_missing_and_invalid_records(self):
        for data in (b"", self.DATA.replace(b"10500", b"10501"), self.DATA + b"- 0\n- 0\n"):
            with self.assertRaises(ValueError):
                summarize(data.splitlines(), 32)

    def test_reject_loader_separators_and_noncanonical_paths(self):
        for base in ("relative", "/a b", "/a\tb", "/a:b", "/a;b", "/a$LIB", "/a/../b"):
            with patch.dict(os.environ, {"FERRIC_BUILD": base}), self.assertRaises(RuntimeError):
                tools()


if __name__ == "__main__":
    base, prefix = tools()
    with isolated_display() as server:
        rows = [record(server, mode, base, prefix) for mode in MODES]
    print(json.dumps({"sha256": SHA256, "samples": rows}, indent=2, sort_keys=True))
