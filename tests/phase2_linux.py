"""Exercise the release on a fresh 1280x1024x24 xvfb-run display at 96 DPI."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import signal
import stat
import subprocess
import sys
import tempfile
import time

from Xlib import X, XK, display
from Xlib.ext import xtest

from browse_linux import click, wait
from measure_linux import deadline, digest, launch
from smoke_linux import (
    BINARY, TARGET, capture, fixture_home, focus_window, require_xvfb, send_key, verify_window,
)


FIXTURES = TARGET / "debug/examples/fixtures"
TINT = bytes.fromhex("edf3d9")  # X11 little-endian BGR
PAPER = b"\xff\xff\xff"
INK = bytes.fromhex("35291c")
FAINT = bytes.fromhex("ac9f92")
DOCUMENT = bytes.fromhex("756453")
WIDTH, HEIGHT = 1120, 720


def prepare(home, scale):
    env = fixture_home(home)
    env.update(WINIT_X11_SCALE_FACTOR="1", XDG_CACHE_HOME=str(home / ".cache"),
               XDG_DATA_HOME=str(home / ".local/share"), XDG_STATE_HOME=str(home / ".local/state"))
    subprocess.run([str(FIXTURES), scale], cwd=home, check=True, timeout=90,
                   stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL)
    directory = home / f"Ferric {scale}"
    if directory.is_symlink() or not directory.is_dir():
        raise RuntimeError("Expected a private regular fixture directory")
    count = {"10k": 10_000, "100k": 100_000}[scale]
    expected = {f"Survey {i}.txt" for i in range(1, count + 1)}
    with os.scandir(directory) as entries:
        for entry in entries:
            if entry.name not in expected or not entry.is_file(follow_symlinks=False):
                raise RuntimeError("Unexpected fixture entry")
            expected.remove(entry.name)
    if expected:
        raise RuntimeError("Incomplete fixture")
    with (home / ".config/user-dirs.dirs").open("a", encoding="ascii") as config:
        config.write(f'XDG_DOCUMENTS_DIR="$HOME/Ferric {scale}"\n')
    return env


class Frame:
    """One coherent client read. All coordinates refer to the fixed 96 DPI layout."""
    def __init__(self, data):
        if len(data) != WIDTH * HEIGHT * 4:
            raise RuntimeError("Expected four bytes per X11 pixel")
        self.data = data

    def pixel(self, x, y):
        at = 4 * (WIDTH * y + x)
        return self.data[at:at + 3]

    def area(self, x, y, width, height):
        stride = 4 * WIDTH
        start = 4 * (WIDTH * y + x)
        return b"".join(self.data[pos:pos + 4 * width]
                        for pos in range(start, start + height * stride, stride))

    def arrows(self, back, forward):
        return all(self.area(x, 159, 22, 24).count(INK if enabled else FAINT) >= 4
                   for x, enabled in ((1029, back), (1067, forward)))

    def rows(self, selected=(), *, compact=False):
        pitch, count = (30, 16) if compact else (37, 13)
        for i in range(count):
            y = 193 + pitch // 2 + pitch * i
            if self.pixel(650, y) != (TINT if i in selected else PAPER):
                return False
            if self.area(242, y - 9, 22, 19).count(DOCUMENT) < 20:
                return False
        return True

    def grid(self, selected=None):
        # Grid::fit(879, 493) gives 5 x 4 tiles, each 169 x 117 with 8 px gaps.
        for i in range(20):
            x, y = 229 + i % 5 * 177, 193 + i // 5 * 125
            if self.pixel(x + 12, y + 32) != (TINT if i == selected else PAPER):
                return False
            if i != selected and self.area(x + 55, y + 10, 60, 65).count(DOCUMENT) < 50:
                return False
        return True

    def status(self):
        return self.area(12, 690, 250, 26)

    def names(self):
        return self.area(270, 193, 155, 481)

    def sort_tool(self):
        return self.area(355, 106, 88, 38)

    def natural_order(self, ascending):
        # The fixed-width numerals in DejaVu Sans make the 9→10 and descending digit-count
        # transitions observable without OCR or assuming the native enumeration order.
        ends = []
        for row in range(13):
            y = 211 + 37 * row
            edge = next((x for x in range(420, 295, -1)
                         if any(self.pixel(x, j)[2] < 150 for j in range(y - 9, y + 10))), None)
            if edge is None:
                return False
            ends.append(edge)
        short, long = (ends[:9], ends[9:]) if ascending else (ends[1:], ends[:1])
        return (max(short) - min(short) <= 3 and max(long) - min(long) <= 3
                and 5 <= min(long) - max(short) <= 12)


def automatic_refresh(directory, ascending, home, key, read, stable):
    """Drive changes from outside the app. Never issue Refresh or navigate to publish a change."""
    observed = {}
    shifted = ascending.area(270, 193, 155, 12 * 37)

    def sorted_page(f):
        return (f.pixel(156, 342) == TINT and f.rows() and f.arrows(False, True)
                and f.sort_tool() == ascending.sort_tool())

    def restored(f):
        return sorted_page(f) and f.status() == ascending.status() and f.names() == ascending.names()

    def inserted(f):
        # The first 12 Survey labels move down exactly one row. The changed
        # count keeps its leading digits, excluding Loading and Sorting frames.
        return (sorted_page(f) and f.area(270, 230, 155, 12 * 37) == shifted
                and f.status() != ascending.status()
                and f.area(16, 695, 25, 16) == ascending.area(16, 695, 25, 16))

    def at_home(f):
        return (f.pixel(156, 180) == TINT and f.pixel(156, 342) != TINT
                and f.area(168, 55, 389, 29) == home.area(168, 55, 389, 29)
                and f.status() == home.status() and f.names() == home.names())

    def observe(name, start, test):
        frame = stable("automatic-" + name, test)
        observed[name] = round((time.perf_counter_ns() - start) / 1_000_000, 3)
        return frame

    key("s", X.ControlMask | X.ShiftMask)
    stable("watch-ascending", restored)
    # Only modify our own additional regular file in the private, generated
    # directory. Keep the directory and file pinned across the rename.
    original, renamed = "A.txt", "A renamed watch marker.txt"
    fd = os.open(directory, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC)

    def marker():
        flags = os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW | os.O_CLOEXEC
        return os.fdopen(os.open(original, flags, 0o600, dir_fd=fd), "wb")

    def owned(file, name):
        info = os.stat(name, dir_fd=fd, follow_symlinks=False)
        if (not stat.S_ISREG(info.st_mode) or info.st_nlink != 1
                or not os.path.samestat(info, os.fstat(file.fileno()))):
            raise RuntimeError("Watcher marker identity changed")

    try:
        info = os.fstat(fd)
        if info.st_uid != os.getuid() or info.st_mode & 0o077:
            raise RuntimeError("Expected a private fixture")
        started = time.perf_counter_ns()
        with marker() as file:
            created = observe("create", started, lambda f: inserted(f)
                              and min(f.area(272, 200, 40, 22)[2::4]) < 150
                              and min(f.area(325, 200, 165, 22)[2::4]) > 240)
            owned(file, original)
            try:
                os.stat(renamed, dir_fd=fd, follow_symlinks=False)
            except FileNotFoundError:
                pass
            else:
                raise RuntimeError("Unexpected existing rename target")
            started = time.perf_counter_ns()
            os.rename(original, renamed, src_dir_fd=fd, dst_dir_fd=fd)
            observe("rename", started, lambda f: inserted(f) and f.status() == created.status()
                    and min(f.area(420, 200, 80, 22)[2::4]) < 150)
            owned(file, renamed)
            started = time.perf_counter_ns()
            os.unlink(renamed, dir_fd=fd)
            observe("delete", started, restored)

        # Leave while a new change is pending, then mutate the old directory
        # again. Reject any stale publication across three 500 ms poll periods.
        with marker() as file:
            key("Left", X.Mod1Mask)
            stable("watch-away", at_home)
            owned(file, original)
            os.unlink(original, dir_fd=fd)
        until = time.monotonic() + 1.6

        def retained():
            if not at_home(read()):
                raise RuntimeError("A stale directory update replaced Home")
            return time.monotonic() >= until

        wait(retained, "Could not confirm stable Home after leaving the watched directory")
    finally:
        os.close(fd)
    return dict(stable_client_ms=observed, ascending_preserved=True, stayed_home=True)


def exercise(server, app, window, directory):
    screen = server.screen()
    if screen.root_depth != 24 or server.display.info.image_byte_order != X.LSBFirst:
        raise RuntimeError("Expected little-endian 24-bit Xvfb")
    focus_window(server, app, window)
    images = {}
    checks = []
    elapsed = {}

    def read():
        verify_window(server, app, window)
        geom = window.get_geometry()
        if ((geom.width, geom.height) != (WIDTH, HEIGHT) or geom.depth not in (24, 32)
                or server.get_input_focus().focus != window):
            raise RuntimeError("Client size or focus changed")
        return Frame(window.get_image(0, 0, WIDTH, HEIGHT, X.ZPixmap, 0xFFFFFF).data)

    def stable(name, test):
        previous = None

        def settled():
            nonlocal previous
            frame = read()
            ok = test(frame)
            matched = ok and previous is not None and previous.data == frame.data
            previous = frame if ok else None
            return matched

        wait(settled, f"Missing stable {name} state")
        return previous

    def expect(name, test, *, save=False, start=None):
        previous = stable(name, test)
        if start is not None:
            elapsed[name] = round((time.perf_counter_ns() - start) / 1_000_000, 3)
        if save:
            images[name] = capture(window, shell=True)
            if read().data != previous.data:
                raise RuntimeError(f"Client changed during {name} capture")
        checks.append(name)
        return previous

    def key(name, modifiers=0):
        send_key(server, app, window, name, modifiers)

    def view():
        click(server, app, window, 470, 125)

    # Xvfb initially places the pointer over Recent, changing its text color.
    # Match the resting position used by click() before saving the reference.
    require_xvfb()
    verify_window(server, app, window)
    if server.get_input_focus().focus != window:
        raise RuntimeError("Lost focus before Home calibration")
    window.warp_pointer(210, 140)
    server.sync()
    if screen.root.query_pointer().child != window:
        raise RuntimeError("Pointer left the private client")
    home = expect("home", lambda f: f.pixel(156, 180) == TINT and f.area(270, 450, 155, 65).count(INK) >= 75)
    opened = time.perf_counter_ns()
    click(server, app, window, 100, 342)
    # A complete count extends beyond the shorter "Loading…" status.
    base = expect("normal", lambda f: f.pixel(156, 342) == TINT and f.rows()
                  and f.arrows(False, True) and min(f.area(83, 695, 10, 15)[2::4]) < 170, save=True, start=opened)

    view()
    expect("icons", lambda f: f.grid() and f.arrows(False, True), save=True)
    key("Home")
    expect("first-icon", lambda f: f.grid(0))
    key("Right")
    expect("right-icon", lambda f: f.grid(1))
    key("Down")
    expect("down-icon", lambda f: f.grid(6))
    key("Escape")
    expect("clear-icons", lambda f: f.grid())
    view()
    expect("compact", lambda f: f.rows(compact=True) and f.arrows(False, True), save=True)
    view()
    expect("normal-restored", lambda f: f.rows() and f.names() == base.names())

    key("a", X.ControlMask)
    full = expect("all", lambda f: f.rows(range(13)) and f.status() != base.status(), save=True)
    key("Page_Down")
    expect("next-page", lambda f: f.rows(range(13)) and f.arrows(True, True)
           and f.names() != full.names() and f.status() == full.status(), save=True)
    key("Page_Up")
    expect("previous-page", lambda f: f.arrows(False, True) and f.names() == full.names())
    key("i", X.ControlMask)
    expect("invert-all", lambda f: f.rows() and f.status() == base.status())
    key("End")
    expect("end", lambda f: f.rows((12,)) and f.arrows(True, False), save=True)
    key("Home")
    expect("home-row", lambda f: f.rows((0,)) and f.arrows(False, True))
    key("Down", X.ShiftMask)
    pair = expect("range", lambda f: f.rows((0, 1)) and f.status() not in (base.status(), full.status()), save=True)
    key("i", X.ControlMask)
    expect("inverse", lambda f: f.rows(range(2, 13)) and f.status() not in (base.status(), pair.status(), full.status()),
           save=True)
    key("i", X.ControlMask)
    expect("range-restored", lambda f: f.rows((0, 1)) and f.status() == pair.status())
    key("Escape")
    expect("clear", lambda f: f.rows() and f.status() == base.status())

    def modified_click(name, index):
        # XTest is restricted to the same private Xvfb as the mouse test.
        require_xvfb()
        verify_window(server, app, window)
        if server.get_input_focus().focus != window:
            raise RuntimeError("Lost focus before modifier press")
        code = server.keysym_to_keycode(XK.string_to_keysym(name))
        if not code:
            raise ValueError("Missing modifier key")
        xtest.fake_input(server, X.KeyPress, code)
        try:
            server.sync()
            click(server, app, window, 460, 211 + 37 * index)
        finally:
            xtest.fake_input(server, X.KeyRelease, code)
            server.sync()

    click(server, app, window, 460, 211)
    expect("clicked", lambda f: f.rows((0,)))
    modified_click("Control_L", 3)
    expect("toggle", lambda f: f.rows((0, 3)) and f.status() == pair.status())
    modified_click("Shift_L", 6)
    expect("click-range", lambda f: f.rows(range(3, 7)))
    key("Escape")
    expect("clear-click", lambda f: f.rows() and f.status() == base.status())
    sorted_at = time.perf_counter_ns()
    click(server, app, window, 380, 125)
    asc = expect("ascending", lambda f: f.rows() and f.sort_tool() != base.sort_tool()
                 and f.status() == base.status() and f.natural_order(True), save=True, start=sorted_at)
    key("s", X.ControlMask | X.ShiftMask)
    expect("descending", lambda f: f.rows() and f.sort_tool() != asc.sort_tool()
           and f.status() == base.status() and f.natural_order(False), save=True)
    key("s", X.ControlMask | X.ShiftMask)
    expect("native-restored", lambda f: f.sort_tool() == base.sort_tool() and f.status() == base.status()
           and f.names() == base.names() and f.rows())
    refresh = automatic_refresh(directory, asc, home, key, read, stable)
    return images, checks, elapsed, refresh


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fixture", choices=("10k","100k"), default="10k")
    scale = parser.parse_args().fixture
    require_xvfb()
    signal.signal(signal.SIGALRM, deadline)
    for path in (TARGET, BINARY.parent, FIXTURES.parent.parent, FIXTURES.parent):
        if path.is_symlink() or not path.is_dir():
            raise RuntimeError("Expected local unlinked Cargo output directories")
    before = digest(BINARY), digest(FIXTURES)
    with tempfile.TemporaryDirectory(prefix="ferric-phase2-") as private:
        env = prepare(Path(private), scale)
        server = display.Display()
        try:
            with launch(server, BINARY, env) as (app, window, _, _):
                images, checks, elapsed, refresh = exercise(server, app, window, Path(private) / f"Ferric {scale}")
        finally:
            server.close()
    if before != (digest(BINARY), digest(FIXTURES)):
        raise RuntimeError("Application or fixture generator changed during the run")
    out = Path(tempfile.mkdtemp(dir=TARGET, prefix="phase2-"))
    hashes = {}
    for name, png in images.items():
        with (out / f"linux-{name}.png").open("xb") as output:
            output.write(png)
        hashes[name] = hashlib.sha256(png).hexdigest()
    print(f"Evidence at {out.name}", file=sys.stderr)
    print(json.dumps(dict(sha256=before[0], generator_sha256=before[1], fixture=scale,
                          stable_client_ms=elapsed, checks=checks, png_sha256=hashes,
                          automatic_refresh=refresh), indent=2))


if __name__ == "__main__":
    main()
