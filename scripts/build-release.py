"""Build the native Ferric Files executable and check it for local path leaks."""

import json
import runpy
import os
from pathlib import Path
import subprocess
import sys
import unittest


ROOT = Path(__file__).resolve().parents[1]
SEPARATOR = "\x1f"


def mappings():
    """rustc applies the last matching prefix. Keep the checkout most specific."""
    home = Path.home().resolve()
    paths = {home: "/home/builder"}
    for key, alias in (("CARGO_HOME", "/cargo"), ("RUSTUP_HOME", "/rustup")):
        if os.environ.get(key):
            directory = (ROOT / os.environ[key]).resolve()
            if not directory.is_relative_to(home) and not directory.is_relative_to(ROOT):
                paths[directory] = alias
    paths[ROOT] = "/project"
    if any(path == path.parent for path in paths):
        raise ValueError("A filesystem root cannot be a private source prefix")
    return {str(path): alias for path, alias in paths.items()}


def encoded_flags(paths):
    """Preserve spaces in individual path arguments without any shell quoting."""
    if any(SEPARATOR in path for path in paths):
        raise ValueError("Path contains Cargo's argument separator")
    return SEPARATOR.join(
        f"--remap-path-prefix={path}={alias}" for path, alias in paths.items()
    )


def build(paths):
    env = os.environ.copy()
    env["CARGO_ENCODED_RUSTFLAGS"] = encoded_flags(paths)
    result = subprocess.run(
        ["cargo", "build", "--release", "--locked", "-p", "ferric-app",
         "--message-format=json-render-diagnostics"],
        cwd=ROOT, env=env, stdout=subprocess.PIPE, check=True,
    )
    # Read the actual output reported by this build, including a custom target dir.
    for line in result.stdout.splitlines():
        event = json.loads(line)
        if (
            event["reason"] == "compiler-artifact"
            and event["target"]["name"] == "ferric-app"
            and event["target"]["kind"] == ["bin"]
            and event["executable"]
        ):
            return Path(event["executable"])
    raise ValueError("Cargo reported no Ferric Files executable")


def check_bytes(data, paths):
    """Scan UTF-8 and UTF-16LE literals in O(executable bytes) for fixed roots."""
    def normalized(raw):
        return raw.replace(b"\\", b"/").lower()

    haystack = normalized(data)
    for path, alias in paths.items():
        if path.replace("\\", "/") == alias:
            continue
        for encoding in ("utf-8", "utf-16le"):
            if any(normalized(p.encode(encoding)) in haystack
                   for p in {path, path.casefold(), path.upper()}):
                raise ValueError(f"Private source prefix found in binary ({encoding})")


def main(check_only):
    runpy.run_path(str(ROOT / "tests/check_vendor.py"))["verify_vendor"]()
    paths = mappings()
    if check_only:
        target = ROOT / os.environ.get("CARGO_TARGET_DIR", "target")
        binary = target / "release" / ("ferric-app.exe" if os.name == "nt" else "ferric-app")
    else:
        binary = build(paths)
    if binary.is_symlink() or not binary.is_file() or not binary.stat().st_size:
        raise ValueError("Expected a nonempty regular release executable")
    data = binary.read_bytes()
    check_bytes(data, paths)
    print(f"{binary.name} passed the private path scan ({len(data)} bytes).")


class PathTests(unittest.TestCase):
    def test_argument_boundaries(self):
        paths = {"/home/test user": "/home/builder", "/home/test user/app": "/project"}
        self.assertEqual(encoded_flags(paths).split(SEPARATOR), [
            "--remap-path-prefix=/home/test user=/home/builder",
            "--remap-path-prefix=/home/test user/app=/project",
        ])
        with self.assertRaises(ValueError):
            encoded_flags({"/private\x1f-C": "/project"})

    def test_reject_literal_paths(self):
        for prefix, literal in [
            ("/home/dev", "/home/dev/.cargo/src"),
            ("/Users/Enzo", "/Users/Enzo/Library"),
            (r"C:\Users\Taylor", r"c:\users\TAYLOR\src"),
            (r"D:\Team Space\é", "D:/Team Space/é/crates"),
            (r"D:\Équipe\李", "D:/équipe/李/crates"),
            (r"D:\Users\山", "D:/Users/山/file"),
            (r"E:\checkout", r"E:/checkout\src"),
        ]:
            for encoding in ("utf-8", "utf-16le"):
                with self.subTest(prefix=prefix, encoding=encoding), self.assertRaises(ValueError):
                    check_bytes(b"\0" + literal.encode(encoding) + b"\0", {prefix: "/project"})

    def test_public_paths(self):
        check_bytes(b"/project/src\0/home/builder/.cargo", {"/home/dev": "/home/builder"})


if __name__ == "__main__":
    if sys.argv[1:] == ["--test"]:
        unittest.main(argv=sys.argv[:1])
    elif sys.argv[1:] in ([], ["--check-only"]):
        try:
            main(check_only=len(sys.argv) == 2)
        except (OSError, RuntimeError, ValueError, subprocess.CalledProcessError) as error:
            sys.exit(f"Release validation failed ({error})")
    else:
        sys.exit("Usage: python -I scripts/build-release.py [--test | --check-only]")
