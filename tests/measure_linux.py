"""Measure the Linux shell on a private 1280x1024 Xvfb display at 96 DPI."""

import argparse
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import time

from Xlib import X, display

from smoke_linux import (
    BINARY,
    TARGET,
    close_window,
    focus_window,
    require_xvfb,
    send_key,
    verify_window,
    wait_for_window,
)


def digest(binary):
    if binary.is_symlink() or not binary.is_file() or not binary.stat().st_size:
        raise RuntimeError("Expected a nonempty regular build")
    with binary.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def deadline(_signal, _frame):
    raise TimeoutError("X11 probe exceeded its deadline")


def ms(start):
    return round((time.perf_counter_ns() - start) / 1_000_000, 3)


@contextmanager
def launch(server, binary, fixture=None):
    screen = server.screen()
    dimensions = screen.width_in_pixels, screen.height_in_pixels
    if dimensions != (1280, 1024) or screen.root.query_tree().children:
        raise RuntimeError("Expected an empty 1280x1024 display")
    env = os.environ.copy()
    if fixture is not None:
        env.update(fixture)
    for name in ("WAYLAND_DISPLAY", "WAYLAND_SOCKET", "WGPU_BACKEND",
                 "WGPU_ADAPTER_NAME", "WGPU_POWER_PREF"):
        env.pop(name, None)
    start = time.perf_counter_ns()
    with subprocess.Popen([str(binary)], cwd=binary.parent, env=env) as app:
        try:
            signal.alarm(75)
            window = wait_for_window(server, app, poll_interval=0.005)
            visible = ms(start)
            bounds = window.get_geometry()
            if (bounds.width, bounds.height) != (1120, 720):
                raise RuntimeError("Unexpected initial client size")
            yield app, window, start, visible
            close_window(server, app, window)
            if app.wait(timeout=10) != 0:
                raise RuntimeError("The measured process exited abnormally")
        finally:
            signal.alarm(0)
            if app.poll() is None:
                app.kill()
                app.wait(timeout=5)


def signature(server, app, window):
    verify_window(server, app, window)
    # Only the 25 x 129 client region containing the left edge of Home.
    data = window.get_image(18, 96, 25, 129, X.ZPixmap, 0xffffffff).data
    if not data:
        raise RuntimeError("Cannot read the child client")
    return data


def calibrate(server, binary):
    with launch(server, binary) as (app, window, _, _):
        focus_window(server, app, window)
        time.sleep(1)
        initial = signature(server, app, window)
        send_key(server, app, window, "F6")
        time.sleep(0.5)
        focused = signature(server, app, window)
        send_key(server, app, window, "F6")
        time.sleep(0.5)
        if initial == focused or signature(server, app, window) != initial:
            raise RuntimeError("F6 must cause a visible, reversible focus change")
        return initial, focused


def interactive(server, binary, reference, run):
    with launch(server, binary) as (app, window, start, visible):
        focus_window(server, app, window)
        row = {"run": run, "viewable_window_ms": visible}
        labels = ("initial_client_ms", "focused_client_ms")
        for label, expected in zip(labels, reference, strict=True):
            while True:
                image = signature(server, app, window)
                captured = ms(start)
                if captured > 30000:
                    raise TimeoutError("No matching client paint")
                if image == expected:
                    break
                time.sleep(0.005)
            row[label] = captured
            if label == "initial_client_ms":
                row["f6_dispatch_ms"] = ms(start)
                send_key(server, app, window, "F6")
        return row


def resident_sample(server, app, window, start, second):
    verify_window(server, app, window)
    begin = ms(start)
    data = Path(f"/proc/{app.pid}/smaps_rollup").read_text(encoding="ascii")
    end = ms(start)
    verify_window(server, app, window)
    pattern = r"^(Rss|Pss|Private_Clean|Private_Dirty):\s+(\d+) kB$"
    fields = {
        key: int(value) * 1024
        for key, value in re.findall(pattern, data, re.MULTILINE)
    }
    private = fields["Private_Clean"] + fields["Private_Dirty"]
    if not (0 < private <= fields["Rss"] and 0 < fields["Pss"] <= fields["Rss"]):
        raise RuntimeError("Inconsistent Linux memory counters")
    return {
        "target_second": second,
        "query_start_ms": begin,
        "query_end_ms": end,
        "rss_bytes": fields["Rss"],
        "private_resident_bytes": private,
        "proportional_resident_bytes": fields["Pss"],
    }


def residency(server, binary, seconds):
    samples = []
    with launch(server, binary) as (app, window, _, _):
        start = time.perf_counter_ns()
        for second in seconds:
            time.sleep(max(0, second - ms(start) / 1000))
            samples.append(resident_sample(server, app, window, start, second))
    return samples


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check-debug", action="store_true", help="Check input on debug, no metrics")
    check = parser.parse_args().check_debug
    require_xvfb()
    binary = TARGET / "debug/ferric-app" if check else BINARY
    before = digest(binary)
    signal.signal(signal.SIGALRM, deadline)
    server = display.Display()
    try:
        reference = calibrate(server, binary)
        runs = 1 if check else 20
        samples = [interactive(server, binary, reference, run) for run in range(1, runs + 1)]
        memory = residency(server, binary, (1,) if check else (1, 5, 15, 30))
    finally:
        server.close()
    if before != digest(binary):
        raise RuntimeError("The measured executable changed")
    if check:
        print("PASS. Debug client accepted F6 and restored the Home row.")
        return
    result = {"sha256": before, "client_geometry_px_at_dpi": "1120x720@96"}
    for key in ("viewable_window", "initial_client", "focused_client"):
        times = sorted(row[key + "_ms"] for row in samples)
        result[f"warm_{key}_p50_ms"] = times[9]
        result[f"warm_{key}_p95_ms"] = times[18]
    print(json.dumps(dict(result, samples=samples, residency=memory), indent=2))


if __name__ == "__main__":
    main()
