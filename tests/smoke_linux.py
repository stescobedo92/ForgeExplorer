"""Check the real X11 welcome window on an isolated Xvfb display.

Run under xvfb-run. Only this process's child can be selected. The PNG comes
straight from the X window dump through lossless Netpbm format conversions.
"""

import os
from pathlib import Path
import subprocess
import tempfile
import time

from Xlib import X, Xatom, display, protocol


ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / os.environ.get("CARGO_TARGET_DIR", "target")
BINARY = TARGET / "release" / "ferric-app"


def wait_for_window(server, app):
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
        time.sleep(0.05)
    raise TimeoutError("No visible Ferric Files window")


def capture(window):
    """O(client pixels) with a fixed upper bound for the isolated display."""
    geometry = window.get_geometry()
    if not (300 <= geometry.width <= 2048 and 200 <= geometry.height <= 2048):
        raise RuntimeError("Unexpected welcome window bounds")
    data = None
    for command in (["xwd", "-silent", "-id", str(window.id)], ["xwdtopnm"], ["pnmtopng"]):
        data = subprocess.run(
            command, input=data, stdout=subprocess.PIPE, check=True, timeout=10
        ).stdout
    if not data.startswith(b"\x89PNG\r\n\x1a\n"):
        raise RuntimeError("Invalid screenshot")
    return data


def smoke():
    if not BINARY.is_file() or BINARY.is_symlink() or not BINARY.stat().st_size:
        raise RuntimeError("Build a regular release executable first")
    env = os.environ.copy()
    env.pop("WAYLAND_DISPLAY", None)
    server = display.Display()
    try:
        with subprocess.Popen([str(BINARY)], cwd=BINARY.parent, env=env) as app:
            try:
                window = wait_for_window(server, app)
                time.sleep(1)
                if app.poll() is not None:
                    raise RuntimeError("The window disappeared before capture")
                png = capture(window)
                close = server.intern_atom("WM_DELETE_WINDOW")
                if close not in window.get_wm_protocols():
                    raise RuntimeError("Missing window close protocol")
                window.send_event(protocol.event.ClientMessage(
                    window=window, client_type=server.intern_atom("WM_PROTOCOLS"),
                    data=(32, [close, X.CurrentTime, 0, 0, 0]),
                ))
                server.flush()
                if app.wait(timeout=10) != 0:
                    raise RuntimeError(f"Abnormal exit ({app.returncode})")
            finally:
                if app.poll() is None:
                    app.kill()
                    app.wait(timeout=5)
    finally:
        server.close()
    output = Path(tempfile.mkdtemp(dir=TARGET, prefix="smoke-")) / "linux-x64.png"
    with output.open("xb") as image:
        image.write(png)
    print(f"PASS. Visible X11 window, PNG capture and normal exit. Evidence at {output}")


if __name__ == "__main__":
    smoke()
