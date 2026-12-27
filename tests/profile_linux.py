"""Group resident mappings of the isolated Linux test child. Never export mapping paths."""

import argparse
from collections import Counter
import json
from pathlib import Path
import re
import signal
import sys
import tempfile
import time
import unittest

from measure_linux import BINARY, deadline, digest, launch
from smoke_linux import TARGET, X, capture, display, focus_window, require_xvfb, send_key, verify_window

HEADER = re.compile(rb"^[0-9a-f]+-[0-9a-f]+ ")
COUNTER = re.compile(rb"^(Rss|Private_Clean|Private_Dirty):\s+(\d+) kB$")
GRAPHICS = (b"libLLVM", b"libvulkan", b"libgallium", b"libGL", b"libEGL", b"libdrm")


def category(path):
    name = path.rsplit(b"/", 1)[-1]
    if not path or path.startswith(b"["):
        return "unnamed_or_special"
    if name == b"ferric-app":
        return "application"
    if name.startswith(GRAPHICS) and b".so" in name:
        return "graphics_or_llvm"
    if name.lower().endswith((b".ttf", b".ttc", b".otf")):
        return "font_files"
    if b".so" in name:
        return "other_libraries"
    return "other_mappings"


def summarize(lines):
    """One pass over /proc/PID/smaps and constant-size counters."""
    totals = Counter()
    private = 0
    fields = None

    def validate():
        if fields is not None and len(fields) != 3:
            raise ValueError("Incomplete mapping counters")

    for line in lines:
        if HEADER.match(line):
            validate()
            parts = line.rstrip(b"\n").split(None, 5)
            group = category(parts[5] if len(parts) == 6 else b"")
            fields = set()
        elif match := COUNTER.match(line):
            key, value = match.groups()
            if fields is None or key in fields:
                raise ValueError("Unexpected mapping counter")
            fields.add(key)
            if key == b"Rss":
                totals[group] += int(value) * 1024
            else:
                private += int(value) * 1024
    validate()
    if not 0 < private <= totals.total() or not totals["application"]:
        raise ValueError("Inconsistent resident totals")
    return dict(rss_by_mapping_bytes=dict(sorted(totals.items())),
                rss_bytes=totals.total(), private_resident_bytes=private)


class ProfileTests(unittest.TestCase):
    def test_only_fixed_categories_leave_the_probe(self):
        row = b"Rss: 2 kB\nPrivate_Clean: 0 kB\nPrivate_Dirty: 1 kB\n"
        data = (b"01-02 r-xp 0 00:00 1 /tmp/hidden name/ferric-app\n" + row +
                b"02-03 rw-p 0 00:00 0\n" + row +
                b"03-04 r-xp 0 00:00 2 /private/\xff/libLLVM.so.1\n" + row)
        result = summarize(data.splitlines())
        self.assertEqual(result["rss_bytes"], 6144)
        self.assertEqual(result["private_resident_bytes"], 3072)
        self.assertEqual(result["rss_by_mapping_bytes"],
                         {"application": 2048, "unnamed_or_special": 2048, "graphics_or_llvm": 2048})

    def test_incomplete_or_duplicate_counters_fail(self):
        for data in (b"", b"Rss: 1 kB", b"01-02 r-xp 0 00:00 1 /ferric-app\nRss: 2 kB",
                     b"01-02 rw-p 0 00:00 0\nRss: 2 kB\nRss: 1 kB"):
            with self.assertRaises(ValueError):
                summarize(data.splitlines())


def profile_tabs(server, app, window):
    """Use Desktop as a sentinel so either missed opens or missed closes fail the round."""
    focus_window(server, app, window)
    send_key(server, app, window, "F6")
    send_key(server, app, window, "Down")
    send_key(server, app, window, "Return")
    send_key(server, app, window, "Escape")
    samples = []
    overflow = None
    for tabs in (1, 257, 1, 257, 1, 257, 1):
        if samples:
            key = "t" if tabs > 1 else "w"
            for i in range(256):
                send_key(server, app, window, key, X.ControlMask)
                if i % 8 == 7:
                    time.sleep(0.025)
        time.sleep(1)
        verify_window(server, app, window)
        # A full cycle must restore the original Desktop row, with no extra tab.
        def pixel(x, y):
            return window.get_image(x, y, 1, 1, X.ZPixmap, 0xFFFFFF).data[:3]
        if tabs == 1:
            selection = (156, 262)
            active = (154, 20)
        else:
            selection = (156, 180)
            active = (846, 20)
        if (server.display.info.image_byte_order != X.LSBFirst
                or pixel(*selection) != bytes.fromhex("edf3d9") or pixel(*active) != b"\xff" * 3):
            raise RuntimeError(f"Wrong active tab or navigation state at {tabs} tabs")
        if tabs == 1 and pixel(365, 20) != bytes.fromhex("f2eee9"):
            raise RuntimeError("Expected only the original tab after closing the batch")
        with Path(f"/proc/{app.pid}/smaps").open("rb") as stream:
            samples.append(dict(tabs=tabs, **summarize(stream)))
        if tabs > 1:
            current = capture(window, shell=True)
            verify_window(server, app, window)
            if overflow is not None and overflow != current:
                raise RuntimeError("Overflow status or tab strip changed between cycles")
            overflow = current
    return {"cycles": 3, "samples": samples}, overflow


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tabs", action="store_true", help="Exercise repeated tab overflow")
    args = parser.parse_args()
    require_xvfb()
    before = digest(BINARY)
    signal.signal(signal.SIGALRM, deadline)
    server = display.Display()
    try:
        from smoke_linux import fixture_home
        with (tempfile.TemporaryDirectory(prefix="ferric-tabs-") as home,
              launch(server, BINARY, fixture_home(home) if args.tabs else None) as (app, window, _, _)):
            if args.tabs:
                memory, overflow = profile_tabs(server, app, window)
            else:
                time.sleep(30)
                verify_window(server, app, window)
                with Path(f"/proc/{app.pid}/smaps").open("rb") as stream:
                    memory = dict(target_second=30, **summarize(stream))
            verify_window(server, app, window)
    finally:
        server.close()
    if before != digest(BINARY):
        raise RuntimeError("Release changed during profiling")
    if args.tabs:
        folder = Path(tempfile.mkdtemp(prefix="smoke-", dir=TARGET))
        with (folder / "linux-overflow.png").open("xb") as image:
            image.write(overflow)
        print(f"Check the tab count on the status bar in {folder}", file=sys.stderr)
    print(json.dumps(dict(sha256=before, **memory), indent=2))


if __name__ == "__main__":
    main()
