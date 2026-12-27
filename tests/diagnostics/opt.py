"""Profile the three pinned Windows releases in serial blocks on a private desktop."""

import json
import os
from pathlib import Path
import re
import runpy
import subprocess
import sys
import tempfile


PAIR = runpy.run_path(str(Path(__file__).with_name("pair.py")))
ROOT, TARGET = PAIR["ROOT"], PAIR["TARGET"]
DIGESTS = {
    "3": "8b8375c6eba23567c5f304454d655cf97c8143d918ac14411f4a470aecd25ed2",
    "s": "096628907c3e019d9d00a91e81b8f478c5d4d68f3443afe4ca35248faeb8bb12",
    "z": "e13d2efbe3b61419aa48f4d47df788c7e44679e667062557a12f4eca018ca72c",
}


def stage(base, level, report):
    source = TARGET if level == "3" else TARGET / ("opt-" + level)
    image = PAIR["check_image"](source, report)
    root = base / level
    root.mkdir()
    PAIR["copy"](image, root / "target/release/ferric-app.exe")
    for name in PAIR["TESTS"]:
        PAIR["copy"](ROOT / name, root / name)
    PAIR["check_image"](root / "target", report)
    env = dict(os.environ, CARGO_TARGET_DIR=str(root / "target"))
    for command in (["scripts/build-release.py", "--check-only"], ["tests/security_cli.py"]):
        subprocess.run([sys.executable, "-I", *command], cwd=ROOT, env=env,
                       check=True, timeout=90)
    report["bytes"] = image.stat().st_size
    report["cli_rejections"] = len(runpy.run_path(str(ROOT / "tests/security_cli.py"))["CASES"])


def compact_idle(sample):
    snapshot = sample["snapshot"]
    sources = snapshot["by_source"]
    if sum(s["resident_bytes"] for s in sources.values()) != snapshot["all"]["resident_bytes"]:
        raise ValueError("Unreconciled allocation classes")
    return {k: v for k, v in sample.items() if k != "snapshot"} | {
        "before": snapshot["before"], "after": snapshot["after"],
        "resident_by_source_bytes": {k: v["resident_bytes"] for k, v in sources.items()},
    }


def compact_diff(diff, count):
    frames = diff.pop("frames")
    changed = {k: v for k, v in frames.items() if v["changed_pixels"]}
    if len(frames) != count or sum(v["changed_pixels"] for v in changed.values()) != diff["changed_pixels"]:
        raise ValueError("Incomplete frame comparison")
    return diff | {"compared": list(frames), "differences": changed}


def main():
    if (os.name != "nt" or len(sys.argv) != 1 or len(set(DIGESTS.values())) != 3
            or any(not re.fullmatch("[0-9a-f]{64}", s) for s in DIGESTS.values())):
        raise SystemExit("Expected three distinct pinned Windows builds")
    PAIR["BUILD"]["check_path"](TARGET)
    base = Path(tempfile.mkdtemp(dir=TARGET, prefix="opt-probe-"))
    print("Private run:", base.name, flush=True)
    profiles = {k: {"sha256": v} for k, v in DIGESTS.items()}
    for level, row in profiles.items():
        stage(base, level, row)
    for mode in ("interactive", "residency", "visual"):
        for level, row in profiles.items():
            root = base / level
            print(mode, level, flush=True)
            PAIR["check_image"](root / "target", row)
            if mode == "visual":
                data = PAIR["capture"](root, "default")
            else:
                data = PAIR["measure"](root, row, "default", mode)
            PAIR["check_image"](root / "target", row)
            with (root / (mode + ".json")).open("x", encoding="utf8") as raw:
                json.dump(data, raw)
            if mode == "interactive":
                if [s["run"] for s in data] != list(range(1, 21)):
                    raise ValueError("Incomplete launch block")
                row["samples"] = data
            elif mode == "residency":
                if [s["target_second"] for s in data] != [3, 30]:
                    raise ValueError("Incomplete idle samples")
                row["snapshots"] = [compact_idle(s) for s in data]
            elif level == "3":
                baseline = data
            else:
                diffs = json.loads(PAIR["run"](ROOT, "diagnostics/windows_visual.ps1",
                                              "-Baseline", baseline, "-Compare", data))
                reference = compact_diff(diffs["baseline_vs_checked_in"], 8)
                previous = profiles["3"].setdefault("vs_checked_in", reference)
                if previous != reference:
                    raise ValueError("Reference comparison changed")
                comparison, = diffs["comparisons_in_input_order"]
                row["vs_3"] = compact_diff(comparison, 9)
    with (base / "report.json").open("x", encoding="utf8", newline="\n") as output:
        json.dump({"backend_request": "default", "order_per_mode": list(profiles),
                   "profiles": profiles}, output, indent=2)
        output.write("\n")


if __name__ == "__main__":
    main()
