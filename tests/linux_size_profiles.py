"""Measure fixed Linux 3, s and z builds with identical default graphics settings."""

import json
import os
from pathlib import Path
import subprocess
import sys
from unittest.mock import patch

import linux_backends as probe
import security_cli

DIGESTS = {
    "3": probe.BASELINE_SHA256,
    "s": "7cbf5fc96c1438ccb6a1d47befbf89462eb2b6da4989bd59b5165855e8f7034a",
    "z": "13f261c8a25bec478b6917f9d67848c863b1d2c585c56abdfe7f2e5cc517bb96",
}
ROOT = Path(__file__).resolve().parents[1]


def verify():
    base = Path(os.environ["FERRIC_BUILD"])
    work = Path(os.environ["FERRIC_EXPERIMENT"])
    if work.parent != base or not work.name.startswith("p1-opt-"):
        raise RuntimeError("Expected the private release experiment")
    for path in (base, work):
        if (path.resolve() != path or path.stat().st_uid != os.getuid()
                or not path.is_dir() or path.stat().st_mode & 0o077):
            raise RuntimeError("Expected private build directories")
    binaries = {"3": base / "target/release/ferric-app",
                "s": work / "s/release/ferric-app", "z": work / "z/release/ferric-app"}
    if binaries["3"] != probe.BINARY:
        raise RuntimeError("Expected the accepted target directory")
    for level, binary in binaries.items():
        if binary.resolve() != binary or probe.digest(binary) != DIGESTS[level]:
            raise RuntimeError(f"Unexpected executable for opt-level {level}")
    return binaries


def check_cli(binary):
    env = probe.environment("default")
    env["CARGO_TARGET_DIR"] = str(binary.parent.parent)
    for args in (["scripts/build-release.py", "--check-only"], ["tests/security_cli.py"]):
        subprocess.run([sys.executable, "-I", *args], cwd=ROOT, env=env, timeout=75,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=True)
    return len(security_cli.CASES)


def order(block):
    # Each level occurs six or seven times per position across 20 blocks.
    permutations = ("3sz", "sz3", "z3s", "zs3", "s3z", "3zs")
    return permutations[block % len(permutations)]


def measure(level, binary, operation, *args):
    """Select a verified build for one synchronous call of the single-process probe."""
    with patch.object(probe, "BINARY", binary):
        try:
            return operation(*args)
        except probe.ChildExit as exc:
            raise RuntimeError(f"Abnormal opt-level {level} exit ({exc.code})") from None


def run(server):
    binaries = verify()
    profiles = {}
    for level, binary in binaries.items():
        cases = check_cli(binary)
        states, frames = measure(level, binary, probe.calibrate, server, "default")
        if level == "3":
            reference, baseline = states, frames
        changes = [probe.difference(a, b) for a, b in zip(baseline, frames, strict=True)]
        if states != reference or any(delta["changed_channels"] for delta in changes):
            raise RuntimeError(f"Client mismatch for opt-level {level}")
        profiles[level] = {"sha256": DIGESTS[level], "bytes": binary.stat().st_size,
                           "cli_rejections": cases, "client_differences_vs_3": changes}

    rows = []
    for block in range(20):
        for level in order(block):
            row = measure(level, binaries[level], probe.interactive, server, "default", reference)
            rows.append({"block": block + 1, "profile": level, **row})
    print("Warm timing complete", file=sys.stderr, flush=True)
    for level, binary in binaries.items():
        sample = measure(level, binary, probe.memory, server, ("default",))["samples"][0]
        profiles[level]["snapshots"] = sample["snapshots"]
    verify()
    return {"profiles": profiles, "samples": rows}


if __name__ == "__main__":
    try:
        with probe.isolated_display(baseline=True) as display:
            report = run(display)
    except (OSError, subprocess.SubprocessError) as exc:
        sys.exit(f"Local build or child check failed ({type(exc).__name__})")
    print(json.dumps(report, indent=2))
