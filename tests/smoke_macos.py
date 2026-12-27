"""Check the stripped Mach-O and run a native app/Metal observer on a private macOS desktop."""
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / "target"
RELEASE = TARGET / "release"
BINARY = RELEASE / "ferric-app"
PROBE = ROOT / "tests" / "smoke_macos.m"
ENTRIES = (b"rect_vertex_shader", b"glyph_vertex_shader", b"rect_fragment_shader",
           b"glyph_fragment_shader", b"image_fragment_shader")
FAILURES = {
    10: "No Metal device. Native validation requires a Metal-capable runner.",
    11: "Metal could not load the compiled library.",
    12: "Missing or incorrectly typed Metal function.",
    13: "Metal validation exceeded its time budget. No launch attempted.",
    20: "Native release launch failed.",
    21: "No stable on-screen release window. Check the runner's WindowServer session.",
    22: "The application declined the native quit request.",
    23: "The application failed to close cleanly.",
}


def directory(path):
    info = path.lstat()
    if not stat.S_ISDIR(info.st_mode) or getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT:
        raise ValueError("Expected an unlinked build directory")


def read(path, limit):
    info = path.lstat()
    if not stat.S_ISREG(info.st_mode) or not 0 < info.st_size <= limit:
        raise ValueError("Missing, linked, empty or oversized build file")
    with path.open("rb") as handle:
        data = handle.read(limit + 1)
    if len(data) != info.st_size:
        raise ValueError("Unexpected size change")
    return data


def check(image, report, library):
    if not isinstance(report, dict) or report.get("binary") != "ferric-app" or not image or (
        report.get("within_budget") is not True or report.get("bytes") != len(image)
        or report.get("sha256") != hashlib.sha256(image).hexdigest()
    ):
        raise ValueError("Release identity differs from size.json")
    if not library.startswith(b"MTLB") or any(name + b"\0" not in library for name in ENTRIES):
        raise ValueError("Missing Metal header or function names")
    if library not in image:
        raise ValueError("Release does not contain the compiled library")


def shader_library(build):
    # Cargo 1.101 keeps each package's output hashes under its own directory.
    directory(build)
    warpui = build / "warpui"
    directory(warpui)
    found = []
    for candidate in warpui.iterdir():
        if not re.fullmatch("[a-f0-9]{16}", candidate.name):
            raise ValueError("Unexpected Cargo build directory")
        directory(candidate)
        out = candidate / "out"
        library = out / "shaders.metallib"
        try:
            directory(out)
            if not stat.S_ISREG(library.lstat().st_mode):
                raise ValueError("Linked or non-regular Metal library")
            found.append(library)
        except FileNotFoundError:
            continue  # The build script executable also has a hash directory.
    if len(found) != 1:
        raise ValueError("Expected a clean release build with exactly one WarpUI Metal library")
    return found[0]


def inputs():
    directory(TARGET)
    directory(RELEASE)
    source = shader_library(RELEASE / "build")
    image = read(BINARY, 20_000_000)
    library = read(source, len(image))
    try:
        report = json.loads(read(RELEASE / "size.json", 16_384))
    except (json.JSONDecodeError, UnicodeError, RecursionError):
        raise ValueError("Malformed release size report") from None
    check(image, report, library)
    return source, hashlib.sha256(image).hexdigest(), hashlib.sha256(library).hexdigest()


def main():
    if sys.platform != "darwin" or os.environ.get("CARGO_TARGET_DIR"):
        raise ValueError("Run on macOS with the checkout's default target directory")
    original = inputs()
    print("Embedded Metal library and five names match the measured release.", flush=True)
    directory(PROBE.parent)
    read(PROBE, 65_536)
    with tempfile.TemporaryDirectory(prefix="macos-probe-", dir=TARGET) as private:
        helper = Path(private) / "observer"
        env = {"HOME": private, "CFFIXED_USER_HOME": private, "TMPDIR": private + "/",
               "PATH": "/usr/bin:/bin:/usr/sbin:/sbin", "MACOSX_DEPLOYMENT_TARGET": "13.0"}
        options = dict(cwd=private, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL)
        command = ["/usr/bin/xcrun", "--sdk", "macosx", "clang", "-fobjc-arc", "-Wall",
                   "-Wextra", "-Werror", "-framework", "AppKit", "-framework", "Metal",
                   "-framework", "CoreGraphics", str(PROBE), "-o", str(helper)]
        if subprocess.run(command, timeout=90, **options).returncode != 0:
            raise ValueError("Native macOS probe compilation failed")
        status = subprocess.run([str(helper), str(BINARY), str(original[0])],
                                stderr=subprocess.DEVNULL, timeout=75, **options).returncode
        if status:
            raise ValueError(FAILURES.get(status, "Native verification failed"))
        if inputs() != original:
            raise ValueError("Changed release or library during verification")
    print("PASS. Metal loaded five typed functions. A native release window appeared and closed normally.")


class ArtifactTests(unittest.TestCase):
    def setUp(self):
        self.library = b"MTLB" + b"\0".join(ENTRIES) + b"\0"
        self.image = b"synthetic" + self.library
        self.report = {"binary": "ferric-app", "within_budget": True, "bytes": len(self.image),
                       "sha256": hashlib.sha256(self.image).hexdigest()}

    def test_matching_library(self):
        check(self.image, self.report, self.library)

    def test_cargo_layout(self):
        directory(TARGET)
        with tempfile.TemporaryDirectory(prefix="macos-layout-", dir=TARGET) as private:
            build = Path(private) / "build"
            output = build / "warpui" / ("a" * 16) / "out"
            other = build / "warpui" / ("b" * 16) / "out"
            output.mkdir(parents=True)
            other.mkdir(parents=True)
            with self.assertRaises(ValueError):
                shader_library(build)
            source = output / "shaders.metallib"
            source.write_bytes(self.library)
            self.assertEqual(shader_library(build), source)
            (other / source.name).write_bytes(self.library)
            with self.assertRaises(ValueError):
                shader_library(build)

    def test_inconsistent_artifacts(self):
        for broken in (b"", b"MTLB", self.library[1:], self.library[:-1], self.library + b"stale"):
            with self.assertRaises(ValueError):
                check(self.image, self.report, broken)
        for key, value in (("sha256", "0" * 64), ("bytes", 0), ("within_budget", False), ("binary", "other")):
            with self.assertRaises(ValueError):
                check(self.image, self.report | {key: value}, self.library)


if __name__ == "__main__":
    if sys.argv[1:] == ["--test"]:
        unittest.main(argv=sys.argv[:1])
    if sys.argv[1:]:
        sys.exit("Usage: python3 -I -B tests/smoke_macos.py [--test]")
    try:
        main()
    except ValueError as error:
        sys.exit(str(error))
    except (OSError, subprocess.TimeoutExpired):
        sys.exit("Native verification failed to read the expected files or finish before timeout.")
