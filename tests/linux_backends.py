"""Probe one accepted Linux release on an isolated, empty Xvfb display."""

import argparse
from contextlib import contextmanager
import json
import os
from pathlib import Path
import resource
import signal
import subprocess
import sys
import time
import unittest
from unittest.mock import patch

from Xlib import X, display

from measure_linux import BINARY, deadline, digest, ms, signature
from profile_linux import summarize
from smoke_linux import (
    close_window, focus_window, require_xvfb, send_key, verify_window, wait_for_window,
)

BASELINE_SHA256 = "10cdd2bef7f1d4805ac6900c3278b2409314111f33de0663487e733cbb28021e"
SHA256 = "91ad932fc54ed26d94161547681492f3f1d8d294e194f9727a30d5a0b8f7fca1"
MODES = ("default", "gl", "vulkan")
ICD = Path("/usr/share/vulkan/icd.d/lvp_icd.json")


class ChildExit(RuntimeError):
    def __init__(self, mode, code):
        super().__init__(f"Abnormal exit code {code} on {mode}")
        self.mode = mode
        self.code = code


def check_release(baseline):
    if digest(BINARY) != (BASELINE_SHA256 if baseline else SHA256):
        raise RuntimeError("Expected the accepted Phase 1 Linux build")


def environment(mode):
    if mode not in (*MODES, "softpipe") or not ICD.is_file():
        raise ValueError("Unknown mask or missing Mesa software Vulkan driver")
    keys = ("HOME", "PATH", "LANG", "LC_ALL", "DISPLAY", "XAUTHORITY", "XDG_RUNTIME_DIR",
            "DBUS_SESSION_BUS_ADDRESS", "XDG_CACHE_HOME", "TMPDIR")
    env = {key: os.environ[key] for key in keys if key in os.environ}
    env["VK_DRIVER_FILES"] = str(ICD)
    if mode != "default":
        env["WGPU_BACKEND"] = "vulkan" if mode == "vulkan" else "gl"
    if mode == "softpipe":
        env["GALLIUM_DRIVER"] = "softpipe"
    return env


@contextmanager
def isolated_display(*, baseline=False):
    require_xvfb()
    check_release(baseline)
    if resource.getrlimit(resource.RLIMIT_CORE)[0] != 0:
        raise RuntimeError("Require a zero core limit for the probe")
    if Path("/proc/sys/kernel/core_pattern").read_text().strip() != "core":
        raise RuntimeError("Expected ordinary local core-file handling")
    signal.signal(signal.SIGALRM, deadline)
    server = display.Display()
    try:
        if (server.screen().width_in_pixels, server.screen().height_in_pixels) != (1280, 1024):
            raise RuntimeError("Expected 1280x1024 Xvfb")
        yield server
    finally:
        server.close()
    check_release(baseline)


@contextmanager
def child(server, env):
    if server.screen().root.query_tree().children:
        raise RuntimeError("Expected an empty Xvfb")
    start = time.perf_counter_ns()
    with subprocess.Popen(
        [str(BINARY)], cwd=BINARY.parent, env=env,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    ) as app:
        try:
            signal.alarm(80)
            window = wait_for_window(server, app, poll_interval=0.005)
            visible = ms(start)
            bounds = window.get_geometry()
            if (bounds.width, bounds.height) != (1120, 720):
                raise RuntimeError("Unexpected client geometry")
            yield app, window, start, visible
            close_window(server, app, window)
            if app.wait(timeout=10) != 0:
                mode = env.get("GALLIUM_DRIVER", env.get("WGPU_BACKEND", "default"))
                raise ChildExit(mode, app.returncode)
        finally:
            signal.alarm(0)
            if app.poll() is None:
                app.kill()
                app.wait(timeout=5)


def full_client(server, app, window):
    verify_window(server, app, window)
    data = window.get_image(0, 0, 1120, 720, X.ZPixmap, 0xffffff).data
    if (len(data) != 1120 * 720 * 4 or server.screen().root_depth != 24
            or server.display.info.image_byte_order != X.LSBFirst):
        raise RuntimeError("Unexpected Xvfb pixel format")
    return data[0::4] + data[1::4] + data[2::4]


def calibrate(server, mode):
    states = []
    frames = []
    with child(server, environment(mode)) as (app, window, _, _):
        focus_window(server, app, window)
        for index in range(3):
            if index:
                send_key(server, app, window, "F6")
            time.sleep(3 if mode == "softpipe" else 1)
            states.append(signature(server, app, window))
            frames.append(full_client(server, app, window))
        if (states[0] == states[1] or frames[0] == frames[1]
                or frames[0] != frames[2] or states[0] != states[2]):
            raise RuntimeError(f"{mode} lacks a reversible painted input response")
    return states[:2], frames[:2]


def difference(reference, trial):
    """Diff RGB in memory. Neither images nor fingerprints leave the process."""
    changed = 0
    worst = 0
    for a, b in zip(reference, trial, strict=True):
        if a != b:
            changed += 1
            worst = max(worst, abs(a - b))
    return {"changed_channels": changed, "max_absolute_delta": worst}


def interactive(server, mode, reference):
    with child(server, environment(mode)) as (app, window, start, visible):
        focus_window(server, app, window)
        row = {"backend": mode, "viewable_window_ms": visible}
        for index, expected in enumerate(reference):
            if index:
                row["f6_dispatch_ms"] = ms(start)
                send_key(server, app, window, "F6")
            while True:
                observed = signature(server, app, window)
                captured = ms(start)
                if captured > 30000:
                    raise TimeoutError("No matching client paint")
                if observed == expected:
                    break
                time.sleep(0.005)
            row["focused_client_ms" if index else "initial_client_ms"] = captured
        return row


def timings(server):
    refs = {}
    diffs = {}
    for mode in MODES:
        refs[mode], frames = calibrate(server, mode)
        if mode == "default":
            baseline = frames
        diffs[mode] = [difference(a, b) for a, b in zip(baseline, frames, strict=True)]
    # Three cycles of six orders, then two more blocks with the default mask first.
    rows = []
    for block in range(20):
        order = (0, 1, 2) if block % 2 == 0 else (2, 1, 0)
        for index in order:
            mode = MODES[(index + block) % 3]
            rows.append({"block": block + 1, **interactive(server, mode, refs[mode])})
    return {"client_differences_vs_default": diffs, "samples": rows}


def memory(server, modes=MODES):
    result = []
    for mode in modes:
        with child(server, environment(mode)) as (app, window, _, _):
            clock = time.perf_counter_ns()
            samples = []
            for second in (1, 5, 15, 30):
                time.sleep(max(0, second - ms(clock) / 1000))
                verify_window(server, app, window)
                begin = ms(clock)
                with Path(f"/proc/{app.pid}/smaps").open("rb") as source:
                    counters = summarize(source)
                end = ms(clock)
                verify_window(server, app, window)
                shared = counters["rss_bytes"] - counters["private_resident_bytes"]
                samples.append({"target_second": second, "query_start_ms": begin,
                                "query_end_ms": end, "shared_resident_bytes": shared, **counters})
            result.append({"backend": mode, "snapshots": samples})
    return {"samples": result}


def shutdown(server):
    """Recheck the delayed close path. Preserve the first failing status and stop."""
    rows = []
    for round_number in (1, 2):
        for mode in MODES:
            try:
                memory(server, (mode,))
            except ChildExit as error:
                rows.append({"round": round_number, "backend": error.mode, "exit": error.code})
                return {"complete": False, "samples": rows}
            rows.append({"round": round_number, "backend": mode, "exit": 0})
    return {"complete": True, "samples": rows}


def softpipe(server):
    """Check the software fallback separately, including slower client paints."""
    states, frames = calibrate(server, "default")
    samples = []
    with child(server, environment("softpipe")) as (app, window, _, _):
        focus_window(server, app, window)
        for index in (0, 1, 0):
            clock = time.perf_counter_ns()
            if samples:
                send_key(server, app, window, "F6")
            time.sleep(3)
            actual = full_client(server, app, window)
            first = difference(frames[index], actual)
            while actual != frames[index] and ms(clock) < 10000:
                time.sleep(0.25)
                actual = full_client(server, app, window)
            samples.append({
                "state": "focused" if index else "initial",
                "difference_after_3s": first,
                "last_difference": difference(frames[index], actual),
                "home_matches": signature(server, app, window) == states[index],
            })
    return {"samples": samples}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    probes = {"timings": timings, "memory": memory, "shutdown": shutdown, "softpipe": softpipe}
    parser.add_argument("probe", choices=probes)
    args = parser.parse_args()
    with isolated_display() as server:
        report = probes[args.probe](server)
    print(json.dumps({"sha256": SHA256, **report}, indent=2))
    if report.get("complete") is False:
        raise SystemExit(1)
    if args.probe == "softpipe":
        print("Diagnostic only. Inspect all differences before judging equivalence.", file=sys.stderr)


class BackendTests(unittest.TestCase):
    def test_only_intended_overrides_reach_child(self):
        ambient = {"WGPU_BACKEND": "gl", "GALLIUM_DRIVER": "softpipe",
                   "LD_PRELOAD": "unexpected", "LP_NUM_THREADS": "2"}
        with patch.dict(os.environ, ambient), patch.object(Path, "is_file", return_value=True):
            self.assertTrue(set(ambient).isdisjoint(environment("default")))
            self.assertEqual(environment("vulkan")["WGPU_BACKEND"], "vulkan")
            self.assertNotIn("GALLIUM_DRIVER", environment("gl"))
            with self.assertRaises(ValueError):
                environment("unrecognized")

    def test_comparison_reports_only_counts(self):
        self.assertEqual(difference(b"\x10\x06\x10", b"\x10\x08\x09"),
                         {"changed_channels": 2, "max_absolute_delta": 7})
        with self.assertRaises(ValueError):
            difference(b"a", b"")

    def test_shutdown_records_and_stops_on_first_failure(self):
        with patch(__name__ + ".memory", side_effect=[None, ChildExit("gl", -11)]) as probe:
            result = shutdown(None)
        self.assertFalse(result["complete"])
        self.assertEqual(probe.call_count, 2)
        self.assertEqual(result["samples"][-1], {"round": 1, "backend": "gl", "exit": -11})


if __name__ == "__main__":
    main()
