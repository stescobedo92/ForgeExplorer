"""Check the real X11 window on an isolated Xvfb display.

Run under xvfb-run. Only this process's child can be selected. The PNG comes
straight from the X window dump through lossless Netpbm format conversions.
"""

import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import time

from Xlib import X, XK, Xatom, display, protocol


ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / os.environ.get("CARGO_TARGET_DIR", "target")
BINARY = TARGET / "release" / "ferric-app"


def require_xvfb():
    """Reject ordinary desktop sessions before connecting to the X server."""
    auth = Path(os.environ.get("XAUTHORITY", ""))
    if (
        not re.fullmatch(r":[1-9][0-9]*", os.environ.get("DISPLAY", ""))
        or auth.name != "Xauthority"
        or not auth.parent.name.startswith("xvfb-run.")
        or not auth.is_file()
        or auth.is_symlink()
        or auth.parent.is_symlink()
        or any(p.stat().st_uid != os.getuid() or p.stat().st_mode & 0o077
               for p in (auth, auth.parent))
    ):
        raise RuntimeError("Use a private xvfb-run -a display")


def wait_for_window(server, app, *, poll_interval=0.05):
    """Poll the isolated display for at most 30 s, O(windows) per poll."""
    pid_atom = server.intern_atom("_NET_WM_PID")
    deadline = time.monotonic() + 30
    while time.monotonic() < deadline:
        if app.poll() is not None:
            raise RuntimeError(f"Application exited during startup ({app.returncode})")
        for window in server.screen().root.query_tree().children:
            prop = window.get_full_property(pid_atom, Xatom.CARDINAL)
            if prop and list(prop.value) == [app.pid] and window.get_wm_name() == "Ferric Files":
                if window.get_attributes().map_state == X.IsViewable:
                    return window
        time.sleep(poll_interval)
    raise TimeoutError("No visible Ferric Files window")


def verify_window(server, app, window):
    pid = window.get_full_property(server.intern_atom("_NET_WM_PID"), Xatom.CARDINAL)
    if (
        app.poll() is not None
        or not pid
        or list(pid.value) != [app.pid]
        or window.get_wm_name() != "Ferric Files"
        or window.get_attributes().map_state != X.IsViewable
    ):
        raise RuntimeError("The application process or window changed")


def focus_window(server, app, window):
    """A private Xvfb has no window manager to grant keyboard focus."""
    verify_window(server, app, window)
    if server.get_input_focus().focus not in (X.NONE, X.PointerRoot, window):
        raise RuntimeError("Another X11 client has input focus")
    window.set_input_focus(X.RevertToNone, X.CurrentTime)
    server.sync()
    if server.get_input_focus().focus != window:
        raise RuntimeError("Could not focus the isolated X11 client")


def send_key(server, app, window, keysym, modifiers=0):
    """Address the verified child directly. Never inject into the X server's input stream."""
    code = server.keysym_to_keycode(XK.string_to_keysym(keysym))
    if not code:
        raise ValueError(f"Unknown keysym {keysym}")
    verify_window(server, app, window)
    if server.get_input_focus().focus != window:
        raise RuntimeError("The child lost focus")
    for event in (protocol.event.KeyPress, protocol.event.KeyRelease):
        window.send_event(event(
            window=window, root=server.screen().root, child=X.NONE, time=X.CurrentTime,
            detail=code, state=modifiers, same_screen=1,
            root_x=0, root_y=0, event_x=0, event_y=0,
        ), propagate=False)
    server.flush()


def close_window(server, app, window):
    verify_window(server, app, window)
    close = server.intern_atom("WM_DELETE_WINDOW")
    if close not in window.get_wm_protocols():
        raise RuntimeError("Missing window close protocol")
    window.send_event(protocol.event.ClientMessage(
        window=window, client_type=server.intern_atom("WM_PROTOCOLS"),
        data=(32, [close, X.CurrentTime, 0, 0, 0]),
    ))
    server.flush()


def capture(window, *, shell=False):
    """O(client pixels) with a fixed upper bound for the isolated display."""
    geometry = window.get_geometry()
    max_width, max_height = (3360, 2160) if shell else (2048, 2048)
    if not (300 <= geometry.width <= max_width and 200 <= geometry.height <= max_height):
        raise RuntimeError("Unexpected client bounds")
    data = None
    for command in (["xwd", "-silent", "-id", str(window.id)], ["xwdtopnm"], ["pnmtopng"]):
        data = subprocess.run(
            command, input=data, stdout=subprocess.PIPE, check=True, timeout=10
        ).stdout
    if not data.startswith(b"\x89PNG\r\n\x1a\n"):
        raise RuntimeError("Invalid screenshot")
    return data


def check_shell(server, app, window, scale, images, theme):
    """Bounded polling of stable colors in the real client, then lossless evidence."""
    spec = json.loads(Path(__file__).with_name("shell_frames.json").read_text(encoding="utf-8"))
    screen = server.screen()
    width = min(round(1120 * scale), screen.width_in_pixels - round(40 * scale))
    height = min(round(720 * scale), screen.height_in_pixels - round(80 * scale))
    if width < 600 * scale or height < 280 * scale:
        raise RuntimeError("The test needs at least a 600x280 logical client")
    geometry = window.get_geometry()
    if (geometry.width, geometry.height) != (width, height):
        raise RuntimeError(
            f"Expected {width}x{height} at {scale:g}x, got {geometry.width}x{geometry.height}"
        )
    if (geometry.x < 0 or geometry.y < 0 or geometry.x + width > screen.width_in_pixels
            or geometry.y + height > screen.height_in_pixels):
        raise RuntimeError("The shell extends outside the virtual display")
    if (screen.root_depth != 24 or geometry.depth not in (24, 32)
            or server.display.info.image_byte_order != X.LSBFirst):
        raise RuntimeError("Use a little-endian 24-bit Xvfb screen")
    focus_window(server, app, window)
    print(f"{theme} client {width}x{height} at {scale:g}x on "
          f"{screen.width_in_pixels}x{screen.height_in_pixels}")
    tall = height / scale >= 360
    row_height = max(26, min(36, (height / scale - (196 if tall else 148)) / 10))

    def check(state, *keys, save=None, palette="light"):
        for key, modifiers in keys:
            send_key(server, app, window, key, modifiers)
        deadline = time.monotonic() + 5
        while True:
            verify_window(server, app, window)
            for (name, x, y), color in zip(spec["samples"], spec["states"][state], strict=True):
                compact = height / scale < 690 or width / scale < (940 if state == "details" else 760)
                if compact and name in ("homeRow", "desktopRow"):
                    # When hidden, check the newly exposed page margin away from labels.
                    x = 4 if state == "hidden-nav" else 44
                    y = (155 if tall else 107) + row_height * (0.5 if name == "homeRow" else 1.5)
                x = round(x * scale) + (width if x < 0 else 0)
                y = round(y * scale)
                pixel = window.get_image(x, y, 1, 1, X.ZPixmap, 0xFFFFFF)
                actual = pixel.data[:3][::-1].hex()
                expected = spec[palette][color]
                if actual != expected:
                    break
            else:
                break
            if time.monotonic() >= deadline:
                raise RuntimeError(f"{palette} {state} {name} expected {expected}, got {actual}")
            time.sleep(0.05)
        if save:
            images[save] = capture(window, shell=True)
            verify_window(server, app, window)

    if theme == "dark":
        check("home", save="dark", palette="dark")
        return
    check("home", save="x64")
    check("new-tab", ("t", X.ControlMask))
    check("desktop", ("F6", 0), ("Down", 0), ("Return", 0), save="tabs")
    check("home", ("Tab", X.ControlMask))
    check("desktop", ("Tab", X.ControlMask | X.ShiftMask))
    check("home", ("w", X.ControlMask))
    check("desktop", ("t", X.ControlMask | X.ShiftMask))
    check("new-tab", ("Left", X.Mod1Mask))
    check("desktop", ("Right", X.Mod1Mask))
    check("new-tab", ("Up", X.Mod1Mask))
    check("home", ("w", X.ControlMask))
    check("hidden-nav", ("b", X.ControlMask), save="hidden-nav")
    check("home", ("b", X.ControlMask))
    check("details", ("p", X.Mod1Mask | X.ShiftMask), save="details")
    check("home", ("p", X.Mod1Mask | X.ShiftMask))
    check("home", ("l", X.ControlMask | X.ShiftMask), palette="dark")


def fixture_home(root):
    """Use only a private, local fixture for all shell navigation screenshots."""
    home = Path(root)
    config = home / ".config"
    config.mkdir(mode=0o700)
    desktop = home / "Desktop"
    desktop.mkdir(mode=0o700)
    (desktop / "Projects").mkdir()
    for name in ("Notes.txt", "Checklist.md", "Map.png", "Projects/Readme.md"):
        (desktop / name).touch()
    (config / "user-dirs.dirs").write_text('XDG_DESKTOP_DIR="$HOME/Desktop"\n', encoding="ascii")
    return {"HOME": str(home), "XDG_CONFIG_HOME": str(config)}


def smoke(*, shell=False, scale=100, debug=False):
    with tempfile.TemporaryDirectory(prefix="ferric-home-") as home:
        _smoke(shell, scale, debug, fixture_home(home))


def _smoke(shell, scale, debug, fixture):
    binary = TARGET / "debug" / "ferric-app" if debug else BINARY
    if not binary.is_file() or binary.is_symlink() or not binary.stat().st_size:
        raise RuntimeError("Build a regular application executable first")
    env = os.environ.copy()
    env.pop("WAYLAND_DISPLAY", None)
    env.update(fixture)
    images = {}
    require_xvfb()
    server = display.Display()
    try:
        if shell:
            env["WINIT_X11_SCALE_FACTOR"] = str(scale / 100)
        for theme in (("light", "dark") if shell else (None,)):
            if server.screen().root.query_tree().children:
                raise RuntimeError("Use a fresh, empty Xvfb display")
            command = [str(binary)]
            if theme:
                command.append("--theme=" + theme)
            with subprocess.Popen(command, cwd=binary.parent, env=env) as app:
                try:
                    window = wait_for_window(server, app)
                    time.sleep(1)
                    verify_window(server, app, window)
                    if shell:
                        check_shell(server, app, window, scale / 100, images, theme)
                    else:
                        images["x64"] = capture(window)
                    close_window(server, app, window)
                    if app.wait(timeout=10) != 0:
                        raise RuntimeError(f"Abnormal exit ({app.returncode})")
                finally:
                    if app.poll() is None:
                        app.kill()
                        app.wait(timeout=5)
    finally:
        server.close()
    folder = Path(tempfile.mkdtemp(dir=TARGET, prefix="smoke-"))
    for name, png in images.items():
        with (folder / f"linux-{name}.png").open("xb") as image:
            image.write(png)
    if shell:
        print(f"PASS. {scale}% scale, independent tabs, navigation, details and themes.")
    print(f"PASS. Visible X11 window, PNG capture and normal exit. Evidence at {folder}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--shell", action="store_true", help="exercise Phase 1 keyboard controls")
    parser.add_argument("--scale", type=int, choices=range(100, 301, 25), default=100,
                        help="X11 scale in percent for --shell")
    parser.add_argument("--debug-build", action="store_true", help="exercise the debug binary")
    options = parser.parse_args()
    if options.scale != 100 and not options.shell:
        parser.error("--scale requires --shell")
    smoke(shell=options.shell, scale=options.scale, debug=options.debug_build)
