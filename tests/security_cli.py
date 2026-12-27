"""Reject unsafe startup options using the trusted local release executable."""

import os
from pathlib import Path
import stat
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / os.environ.get("CARGO_TARGET_DIR", "target")
RELEASE = TARGET / "release"
BINARY = RELEASE / ("ferric-app.exe" if os.name == "nt" else "ferric-app")
USAGE = b"Use ferric-app with an optional --theme=system, --theme=light or --theme=dark."
DIAGNOSTICS = (USAGE + b"\n", USAGE + b"\r\n")
CASES = {
    "empty argument": [""],
    "missing value": ["--theme="],
    "wrong case": ["--theme=DARK"],
    "duplicate": ["--theme=light", "--theme=dark"],
    "trailing argument": ["--theme=system", "private"],
    "parent traversal": ["--theme=../private"],
    "drive relative": [r"--theme=C:private"],
    "UNC path": [r"\\private.invalid\share"],
    "URL": ["https://private.invalid/"],
    "shell punctuation": ['--theme="private name" & ; $()'],
    "control characters": ["--theme=light\x1b[2J\nprivate"],
    "bidirectional override": ["--theme=dark\u202eprivate"],
    "long value": ["--theme=" + "x" * 8192],
    "invalid native text": ["--theme=dark\ud800" if os.name == "nt" else b"--theme=dark\xff"],
}


def verify_release():
    """Use a regular binary in the private build tree, including Cargo hard links."""
    for path in (TARGET, RELEASE, BINARY):
        try:
            info = path.lstat()
        except OSError:
            raise SystemExit("Build the trusted release first") from None
        if getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT:
            raise SystemExit("Build paths must not contain reparse points")
        if path == BINARY:
            if not stat.S_ISREG(info.st_mode) or not info.st_size:
                raise SystemExit("Expected a nonempty regular release executable")
        elif not stat.S_ISDIR(info.st_mode):
            raise SystemExit("Expected a local build directory without links")


def main():
    verify_release()
    # Redirect ordinary profile paths for the child alone. No user settings are needed.
    with tempfile.TemporaryDirectory(prefix="security-cli-", dir=TARGET) as private:
        env = os.environ.copy()
        for key in ("HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "XDG_CONFIG_HOME",
                    "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME"):
            env[key] = private
        for name, args in CASES.items():
            try:
                result = subprocess.run(
                    [str(BINARY), *args], cwd=private, env=env, stdin=subprocess.DEVNULL,
                    capture_output=True, timeout=5,
                )
            except (subprocess.TimeoutExpired, OSError):
                raise SystemExit(f"{name} failed to complete") from None
            if result.returncode != 2 or result.stdout or result.stderr not in DIAGNOSTICS:
                raise SystemExit(f"{name} failed the exit code or fixed diagnostic check")
            if any(Path(private).iterdir()):
                raise SystemExit(f"{name} left unexpected profile or working directory files")
    print(f"PASS. {len(CASES)} invalid launches rejected with fixed usage and no profile output.")


if __name__ == "__main__":
    main()
