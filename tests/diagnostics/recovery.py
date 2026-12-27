"""Exercise live initialization fallback in a private Windows test build."""

import json
import os
from pathlib import Path
import runpy


PAIR = runpy.run_path(str(Path(__file__).with_name("pair.py")))
TARGET = PAIR["TARGET"]


def check_selection(root, expected, *, reject=False):
    flag = ["-RejectPrimary"] if reject else []
    raw = PAIR["run"](root, "diagnostics/windows.ps1", "-Mode", "recovery",
                      "-Backend", expected, *flag)
    result = json.loads(raw)
    row, = result["samples"][expected]
    if (result["mode"] != "recovery" or len(row["response_ms"]) != 24
            or (expected == "gl" and row["device"][0] != "Gl")):
        raise ValueError("Expected a complete, correctly routed recovery test")
    return result["sha256"], row


def main():
    if os.name != "nt":
        raise SystemExit("Windows only")
    control = PAIR["prepare"]()["memory"]
    path = PAIR["regular"](TARGET / "render-deferred/manifest.json")
    report = json.loads(path.read_bytes())
    if report["variant"] != "deferred" or any(
            control[key] != report[key] for key in
            ("tree", "graph", "manifest", "lock", "revision", "resource_before", "packages")):
        raise ValueError("Expected the matched deferred experiment")
    root = TARGET / "pair-deferred"
    PAIR["stage"](root, "deferred", report)
    output = {"build": report}
    for key, mask in (("first", "default"), ("rejected", "default"), ("explicit", "gl")):
        sha, row = check_selection(root, mask, reject=key == "rejected")
        if sha != report["sha256"]:
            raise ValueError("Unexpected recovery binary")
        output[key] = row
        print(key, row["device"], row["retried"], flush=True)
    for mode in ("interactive", "residency"):
        output[mode] = PAIR["measure"](root, report, "default", mode)
        print(mode, "complete", flush=True)
    reference = root / "reference"
    PAIR["stage"](reference, "memory", control)
    baseline = PAIR["capture"](reference, "default")
    PAIR["check_image"](reference / "target", control)
    candidate = PAIR["capture"](root, "default")
    output["visual"] = json.loads(PAIR["run"](
        PAIR["ROOT"], "diagnostics/windows_visual.ps1", "-Baseline", baseline, "-Compare", candidate
    ))
    PAIR["check_image"](root / "target", report)
    with (root / "report.json").open("x", encoding="utf8") as stream:
        json.dump(output, stream, indent=2)


if __name__ == "__main__":
    main()
