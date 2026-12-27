"""Exercise the real WarpUI window with a private AppKit click driver on macOS CI."""
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import runpy
import struct
import subprocess
import sys
import tempfile
import unittest
import zlib

ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / "target"
FRAMES = tuple("macos-" + label + ".png" for label in
               "home documents folder selection details drives volume portfolio disk-selection".split())
STATES = "home documents folder selection details close-details back forward up drives volume portfolio disk-selection disk-up picker-again".split()
FINISHED = b"PASS. 14 native clicks, 28 mouse events, 15 states, 9 screenshots."
VOLUME = runpy.run_path(str(ROOT / "tests/volume_macos.py"))
RELEASE = runpy.run_path(str(ROOT / "tests/smoke_macos.py"))
BUILD = runpy.run_path(str(ROOT / "scripts/build-release.py"))


def build(work):
    # Use the actual binary target and its normal Rust sources. Only the link
    # for this one target adds a local event driver. No global compiler flags.
    obj = work / "driver.o"
    env = dict(os.environ, MACOSX_DEPLOYMENT_TARGET="15.0")
    subprocess.run(["/usr/bin/xcrun", "--sdk", "macosx", "clang", "-fobjc-arc", "-fblocks",
                    "-Wall", "-Wextra", "-Wshadow", "-Werror", "-c", ROOT / "tests/navigation_macos.m",
                    "-o", obj], check=True, timeout=60, env=env)
    env["CARGO_ENCODED_RUSTFLAGS"] = BUILD["encoded_flags"](BUILD["mappings"]())
    target = work / "build"
    options = ["-C", f"link-arg={obj}"]
    for framework in ("AppKit", "ImageIO", "QuartzCore", "ScreenCaptureKit"):
        options.extend(["-C", f"link-arg=-Wl,-framework,{framework}"])
    subprocess.run(["cargo", "rustc", "--quiet", "--frozen", "--release", "--bin", "ferric-app",
                    "-p", "ferric-app", "--target-dir", target, "--", *options],
                   cwd=ROOT, env=env, check=True, timeout=1800)
    return target / "release" / "ferric-app"


def fixture(home):
    folder = home / "Documents" / "Workshop"
    folder.mkdir(parents=True, mode=0o700)
    for title in ("Briefing.txt", "Equipment.txt", "Schedule.txt"):
        with (folder / title).open("xb") as f:
            f.write(b"Sample for the workshop.\n")


def check_events(data):
    states = re.findall(rb"(?m)^Verified native macOS state ([-a-z]+)$", data)
    if states != [s.encode("ascii") for s in STATES] or data.splitlines().count(FINISHED) != 1:
        raise ValueError("Missing, duplicated or out-of-order click evidence")


def geometry(data):
    records = re.findall(rb"(?m)^Window (\d+) (\d+) view (-?\d+) (-?\d+) (\d+) (\d+) scale ([12])$", data)
    if len(records) != 1:
        raise ValueError("Missing or ambiguous window geometry")
    w, h, x, y, vw, vh, scale = map(int, records[0])
    if not (x >= 0 and y >= 0 and 900 <= vw <= w-x <= w <= 1440 and 600 <= vh <= h-y <= h <= 1000):
        raise ValueError("Unsupported view coordinates")
    return w * scale, h * scale


def check_png(raw):
    """Validate bounded non-interlaced RGB(A) output including its compressed scanlines."""
    if not raw.startswith(b"\x89PNG\r\n\x1a\n") or len(raw) > 8 * 1024**2:
        raise ValueError("Invalid window image")
    offset = 8
    size = None
    compressed = bytearray()
    while offset + 12 <= len(raw):
        length, tag = struct.unpack_from(">I4s", raw, offset)
        end = offset + 8 + length
        if end + 4 > len(raw) or zlib.crc32(raw[offset+4:end]) != struct.unpack_from(">I", raw, end)[0]:
            raise ValueError("Broken PNG chunk")
        block = raw[offset+8:end]
        if tag == b"IHDR":
            if offset != 8 or length != 13:
                raise ValueError("Invalid PNG header")
            w, h, bits, mode, method, filtering, interlace = struct.unpack(">IIBBBBB", block)
            size = (w, h)
            if (not (900 <= w <= 2880 and 600 <= h <= 2000) or bits not in (8, 16)
                    or mode not in (2, 6) or method or filtering or interlace):
                raise ValueError("Unexpected window format")
            stride = 1 + w * (bits // 8) * (3 if mode == 2 else 4)
        elif size is None:
            raise ValueError("Missing PNG header")
        elif tag == b"IDAT":
            compressed.extend(block)
        elif tag == b"IEND":
            if length or end + 4 != len(raw):
                raise ValueError("Trailing bytes")
            stream = zlib.decompressobj()
            try:
                scanlines = stream.decompress(compressed, h * stride + 1)
            except zlib.error as error:
                raise ValueError("Bad image data") from error
            if (not stream.eof or stream.unused_data or len(scanlines) != h * stride
                    or max(scanlines[::stride]) > 4):
                raise ValueError("Incomplete PNG scanlines")
            return size, hashlib.sha256(scanlines).digest()
        offset = end + 4
    raise ValueError("No PNG end marker")


def check_images(images, expected):
    if set(images) != set(FRAMES):
        raise ValueError("Unexpected set of captures")
    frames = [check_png(raw) for raw in images.values()]
    if {size for size, _ in frames} != {expected} or len({data for _, data in frames}) != len(FRAMES):
        raise ValueError("Scale change or repeated window image")
    return {name: hashlib.sha256(raw).hexdigest() for name, raw in images.items()}


def capture(program, work, mount, folder_index):
    home = work / "home"
    tmp = work / "tmp"
    output = work / "output"
    for path in (home, tmp, output):
        path.mkdir(mode=0o700)
    fixture(home)
    if not mount.is_mount() or not os.statvfs(mount).f_flag & os.ST_RDONLY:
        raise ValueError("Lost the private read-only mount")
    env = {"HOME": str(home), "CFFIXED_USER_HOME": str(home), "TMPDIR": str(tmp) + "/",
           "FERRIC_PRIVATE_DISK": str(mount), "FERRIC_PRIVATE_DEVICE": str(mount.stat().st_dev),
           "FERRIC_PRIVATE_TEST_ROW": folder_index, "PATH": "/usr/bin:/bin:/usr/sbin:/sbin"}
    run = subprocess.run([program, "--theme=light"], env=env, cwd=output,
                         stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE,
                         timeout=120)
    # Never forward application diagnostics, filenames or unrelated output.
    for line in run.stderr.splitlines():
        if re.fullmatch(rb"(?:Window [0-9 ]+view [0-9 -]+scale [12]|Probe flags [01 ]+)", line):
            print(line.decode("ascii"), flush=True)
        if re.fullmatch(rb"(?:Verified native macOS state [-a-z]+|Navigation failed at [-a-z]+ \([a-z -]+\), pairs \d+, events \d+)", line):
            print(line.decode("ascii"), flush=True)
    if run.returncode:
        raise RuntimeError(f"Click driver exited with status {run.returncode}")
    check_events(run.stderr)
    if not mount.is_mount() or {p.name for p in output.iterdir()} != set(FRAMES):
        raise ValueError("Unexpected fixture or outputs")
    images = {name: RELEASE["read"](output / name, 8 * 1024**2) for name in FRAMES}
    return images, geometry(run.stderr)


def hosted():
    if (sys.platform != "darwin" or os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted"
            or os.environ.get("GITHUB_ACTIONS") != "true" or Path.cwd().resolve() != ROOT):
        raise RuntimeError("Requires a disposable hosted macOS checkout")
    original = RELEASE["inputs"]()
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
    if not re.fullmatch("[a-f0-9]{40}", revision) or revision != os.environ.get("GITHUB_SHA"):
        raise ValueError("Unexpected revision")
    with tempfile.TemporaryDirectory(dir=TARGET, prefix="click-test-") as tmp:
        work = Path(tmp).resolve(strict=True)
        program = build(work)
        digest = hashlib.sha256(RELEASE["read"](program, 24 * 1024**2)).hexdigest()
        if digest == original[1]:
            raise ValueError("Click driver is missing")
        results = []
        VOLUME["exercise"](lambda mount, row: results.append(capture(program, work, mount, row)))
        [(images, dimensions)] = results
        hashes = check_images(images, dimensions)
        if (RELEASE["inputs"]() != original or
                hashlib.sha256(RELEASE["read"](program, 24 * 1024**2)).hexdigest() != digest):
            raise ValueError("Changed application during verification")
    result = dict(commit=revision, arch=platform.machine(), release=original[1], driver_build=digest,
                  screen="own-window", pixels=dimensions, clicks=14, mouse_events=28, states=STATES, images=hashes)
    destination = TARGET / "macos-navigation"
    destination.mkdir(mode=0o700)
    for name, raw in images.items():
        with (destination / name).open("xb") as file:
            file.write(raw)
    with (destination / "navigation.json").open("x", encoding="ascii") as file:
        json.dump(result, file, indent=2)
    print(FINISHED.decode("ascii"))


class EvidenceTests(unittest.TestCase):
    def test_window_and_content_have_independent_bounds(self):
        self.assertEqual(geometry(b"Window 1120 742 view 0 0 1120 720 scale 2"), (2240, 1484))
        self.assertEqual(geometry(b"Window 984 688 view 0 0 984 688 scale 1"), (984, 688))
        for record in (b"", b"Window 960 700 view 0 2 960 700 scale 1",
                       b"Window 900 620 view -1 0 900 620 scale 2",
                       b"Window 1120 720 view 0 0 1120 720 scale 3"):
            with self.assertRaises(ValueError):
                geometry(record)

    def test_frame_sequence(self):
        events = [b"Verified native macOS state " + state.encode() for state in STATES]
        check_events(b"\n".join(events + [FINISHED]))
        for sequence in (events, events[1:] + [FINISHED], list(reversed(events)) + [FINISHED],
                         events + [FINISHED, FINISHED]):
            with self.assertRaises(ValueError):
                check_events(b"\n".join(sequence))

    def test_missing_duplicate_or_inconsistent_frames(self):
        def png(name, scale=1):
            def chunk(kind, data):
                return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

            w, h = 1120 * scale, 720 * scale
            header = struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)
            lines = (b"\x00" + name.encode("ascii").ljust(3 * w, b" ")) * h
            return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
                    + chunk(b"IDAT", zlib.compress(lines)) + chunk(b"IEND", b""))

        sample = png("trial")
        for data in (sample[:-12], sample + b"extra", sample[:20] + b"bad!" + sample[24:]):
            with self.assertRaises(ValueError):
                check_png(data)
        all_files = {n: png(n) for n in FRAMES}
        self.assertEqual(len(check_images(all_files, (1120, 720))), 9)
        for change in ({"private.png": png("other")}, {FRAMES[0]: b"bad"},
                       {FRAMES[0]: png("other", 2)}, {FRAMES[0]: all_files[FRAMES[1]]}):
            with self.assertRaises(ValueError):
                check_images(all_files | change, (1120, 720))
        del all_files[FRAMES[1]]
        with self.assertRaises(ValueError):
            check_images(all_files, (1120, 720))


if __name__ == "__main__":
    if sys.argv[1:] == ["--test"]:
        unittest.main(argv=[sys.argv[0]])
    elif sys.argv[1:] == ["--hosted"]:
        hosted()
    else:
        sys.exit("Use --test or --hosted")
