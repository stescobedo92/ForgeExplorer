"""Private Xvfb interaction test. No real home or volume contents are recorded."""
import json
import argparse
import subprocess
import sys
from pathlib import Path
import signal
import tempfile
import time

from Xlib import X, display
from Xlib.ext import xtest

from measure_linux import deadline, digest, launch, ms, resident_sample
from smoke_linux import (
    BINARY, TARGET, capture, fixture_home, focus_window, require_xvfb, send_key, verify_window,
)


def click(server, app, window, x, y):
    """Address only the verified window on the private display."""
    verify_window(server, app, window)
    if server.get_input_focus().focus != window:
        raise RuntimeError("Window lost focus")
    require_xvfb()
    window.warp_pointer(x, y)
    server.sync()
    if server.screen().root.query_pointer().child != window:
        raise RuntimeError("Pointer is outside the verified private client")
    xtest.fake_input(server, X.ButtonPress, 1)
    xtest.fake_input(server, X.ButtonRelease, 1)
    window.warp_pointer(210, 140)
    server.sync()


def wait(test, description):
    until = time.monotonic() + 5
    while time.monotonic() < until:
        if test():
            return
        time.sleep(0.05)
    raise TimeoutError(description)


def exercise(server, app, window, home):
    def pixels(x, y, w=1, h=1):
        verify_window(server, app, window)
        return window.get_image(x, y, w, h, X.ZPixmap, 0xffffff).data

    def tap(x, y):
        click(server, app, window, x, y)

    def key(name, modifiers=0):
        send_key(server, app, window, name, modifiers)

    def folder(index):
        return bytes.fromhex("606c00") in pixels(240, 195 + 37 * index, 27, 30)

    def frame():
        return pixels(232, 195, 485, 148)

    selected = bytes.fromhex("edf3d9")
    focus_window(server, app, window)
    wait(lambda: pixels(156, 180)[:3] == selected, "Home never became active")
    time.sleep(0.15)
    tap(98, 262)
    wait(lambda: pixels(156, 262)[:3] == selected, "Desktop click failed")
    wait(lambda: any(folder(i) for i in range(4)), "Missing live directory row")
    # Determine row kind from the icon, independent of readdir ordering.
    rows = [i for i in range(4) if folder(i)]
    if len(rows) != 1:
        raise RuntimeError("Unexpected folder count")
    directory = rows[0]
    initial = frame()
    screens = {"files": capture(window, shell=True)}
    item = next(i for i in range(4) if i != directory)
    tap(440, 211 + 37 * item)
    wait(lambda: pixels(650, 211 + 37 * item)[:3] == selected, "File did not select")
    key("Return")
    key("Escape")
    wait(lambda: frame() == initial, "File activation changed the listing")
    tap(440, 211 + 37 * directory)
    wait(lambda: not any(folder(i) for i in range(4))
         and pixels(244, 201, 21, 22) != pixels(244, 238, 21, 22), "Nested folder did not open")
    screens["nested"] = capture(window, shell=True)
    key("Left", X.Mod1Mask)
    wait(lambda: frame() == initial, "Back did not restore file list")
    key("Right", X.Mod1Mask)
    wait(lambda: frame() != initial, "Forward did not restore folder")
    key("Up", X.Mod1Mask)
    wait(lambda: frame() == initial, "Up did not return to shortcut")
    # The fifth file exists only after the initial read. No watcher is needed.
    (home / "Desktop" / "Update.txt").touch()
    fifth = pixels(240, 345, 28, 29)
    key("F5")
    wait(lambda: pixels(240, 345, 28, 29) != fifth, "Refresh did not show the new file")
    tap(96, 539)
    wait(lambda: pixels(156, 539)[:3] == selected and folder(0), "No local drive on This PC")
    # Only the toolbar is sampled after opening a drive.
    before = pixels(186, 60, 240, 22)
    tap(348, 211)
    wait(lambda: pixels(186, 60, 240, 22) != before, "Drive click had no effect")
    key("Up", X.Mod1Mask)
    wait(lambda: pixels(186, 60, 240, 22) == before, "Drive Up did not restore This PC")
    return screens


def measure(server, app, window, scale, paired):
    """Actual one-tab listing with deterministic files and native input."""
    focus_window(server, app, window)
    def region(x, y, w, h):
        verify_window(server, app, window)
        return window.get_image(x, y, w, h, X.ZPixmap, 0xffffff).data

    wait(lambda: region(156, 180, 1, 1)[:3] == bytes.fromhex("edf3d9"), "Home inactive")
    home = []
    start = time.perf_counter_ns()
    if paired:
        for second in (1, 5, 15, 30):
            time.sleep(max(0, second - ms(start) / 1000))
            home.append(resident_sample(server, app, window, start, second))
    else:
        time.sleep(1)
    start = time.perf_counter_ns()
    click(server, app, window, 100, 342)
    # The Documents rail selection and left edge of a document icon must coexist.
    while ms(start) < 5000:
        if (region(156, 342, 1, 1)[:3] == bytes.fromhex("edf3d9") and
                bytes.fromhex("756453") in region(241, 195, 25, 34)):
            break
        time.sleep(0.002)
    else:
        raise TimeoutError("Missing live Documents listing")
    elapsed = ms(start)
    samples = []
    for second in (1, 5, 15, 30):
        time.sleep(max(0, second - ms(start) / 1000))
        samples.append(resident_sample(server, app, window, start, second))
    screens = {scale: capture(window, shell=True)}
    first = region(270, 195, 221, 410)
    send_key(server, app, window, "Page_Down")
    wait(lambda: region(270, 195, 221, 410) != first, "Page Down failed")
    send_key(server, app, window, "Page_Up")
    wait(lambda: region(270, 195, 221, 410) == first, "Page Up failed")
    # Interrupt an active scan and leave the original tab on Home.
    send_key(server, app, window, "F5")
    send_key(server, app, window, "Left", X.Mod1Mask)
    wait(lambda: region(156, 180, 1, 1)[:3] == bytes.fromhex("edf3d9"), "Back during scan")
    time.sleep(.25)
    if region(156, 180, 1, 1)[:3] != bytes.fromhex("edf3d9"):
        raise RuntimeError("Stale navigation")
    result = dict(fixture=scale, first_observed_rows_ms=elapsed, residency=samples)
    if paired:
        result["home"] = home
    return screens, result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fixture", choices=["10k", "100k"])
    parser.add_argument("--paired", action="store_true", help="Also sample Home in the same process")
    args = parser.parse_args()
    if args.paired and not args.fixture:
        parser.error("--paired requires --fixture")
    require_xvfb()
    signal.signal(signal.SIGALRM, deadline)
    server = display.Display()
    sha = digest(BINARY)
    try:
        with tempfile.TemporaryDirectory(prefix="ferric-browse-") as tmp:
            env = fixture_home(tmp)
            if args.fixture:
                binary = TARGET / "debug/examples/fixtures"
                digest(binary)
                subprocess.run([str(binary), args.fixture], cwd=tmp, timeout=90, check=True,
                               stdout=subprocess.DEVNULL)
                directory = f"Ferric {args.fixture}"
                if len(list((Path(tmp) / directory).iterdir())) != int(args.fixture[:-1]) * 1000:
                    raise RuntimeError("Wrong fixture size")
                with (Path(tmp) / ".config/user-dirs.dirs").open("a", encoding="ascii") as conf:
                    conf.write(f'XDG_DOCUMENTS_DIR="$HOME/{directory}"\n')
            with launch(server, BINARY, env) as (app, window, _, _):
                if args.fixture:
                    screens, report = measure(server, app, window, args.fixture, args.paired)
                else:
                    screens = exercise(server, app, window, Path(tmp))
                    report = {"files": True, "nested": True, "drive": True, "refresh": True}
    finally:
        server.close()
    if digest(BINARY) != sha:
        raise RuntimeError("Executable changed")
    out = Path(tempfile.mkdtemp(dir=TARGET, prefix="browse-"))
    for name, png in screens.items():
        with (out / f"linux-{name}.png").open("xb") as image:
            image.write(png)
    print(f"Evidence at {out}", file=sys.stderr)
    print(json.dumps({"sha256": sha, **report}, indent=2))


if __name__ == "__main__":
    main()
