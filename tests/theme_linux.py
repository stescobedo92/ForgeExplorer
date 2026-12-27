"""Exercise the release's live System appearance on a fresh Xvfb and private D-Bus."""

from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import threading
import time

from gi.repository import Gio, GLib
from Xlib import X, display

from smoke_linux import (
    BINARY, TARGET, capture, close_window, require_xvfb, verify_window, wait_for_window,
)

PORTAL = "org.freedesktop.portal.Desktop"
OBJECT = "/org/freedesktop/portal/desktop"
SETTINGS = "org.freedesktop.portal.Settings"
KEY = ("org.freedesktop.appearance", "color-scheme")
SCHEME = {"dark": 1, "light": 2}
INTERFACE = Gio.DBusNodeInfo.new_for_xml(f"""
<node>
  <interface name="{SETTINGS}">
    <method name="Read">
      <arg direction="in" type="s"/><arg direction="in" type="s"/>
      <arg direction="out" type="v"/>
    </method>
    <signal name="SettingChanged">
      <arg type="s"/><arg type="s"/><arg type="v"/>
    </signal>
  </interface>
</node>""")


def driver(bus, method, args):
    reply = bus.call_sync(
        "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus",
        method, args, GLib.VariantType.new("(u)"), Gio.DBusCallFlags.NO_AUTO_START, 1000,
    )
    return reply.unpack()[0]


def owner(bus, name):
    return driver(bus, "GetConnectionUnixProcessID", GLib.Variant("(s)", (name,)))


@contextmanager
def private_bus():
    """No inherited bus, service directories, auto-activation or well-known socket."""
    with tempfile.TemporaryDirectory(prefix="ferric-theme-", dir="/tmp") as tmp:
        socket = Path(tmp) / "bus"
        address = f"unix:path={socket}"
        config = Path(tmp) / "dbus.conf"
        config.write_text(f"""
<busconfig>
  <type>session</type>
  <listen>{address}</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow user="{os.getuid()}"/>
    <allow own="{PORTAL}"/>
    <allow send_destination="*"/>
    <allow receive_sender="*"/>
  </policy>
</busconfig>""", encoding="ascii")
        env = {k: v for k, v in os.environ.items() if not k.startswith(("DBUS_", "AT_SPI_"))}
        env.pop("WAYLAND_DISPLAY", None)
        env.update(DBUS_SESSION_BUS_ADDRESS=address, DBUS_SYSTEM_BUS_ADDRESS=address,
                   XDG_RUNTIME_DIR=tmp, WINIT_X11_SCALE_FACTOR="1")
        with subprocess.Popen(["/usr/bin/dbus-daemon", "--nofork", f"--config-file={config}"],
                              env=env, cwd=tmp) as daemon:
            try:
                deadline = time.monotonic() + 5
                while not socket.is_socket():
                    if daemon.poll() is not None or time.monotonic() > deadline:
                        raise RuntimeError("Private test bus failed to start")
                    time.sleep(0.01)
                flags = Gio.DBusConnectionFlags
                bus = Gio.DBusConnection.new_for_address_sync(
                    address, flags.AUTHENTICATION_CLIENT | flags.MESSAGE_BUS_CONNECTION,
                )
                try:
                    if owner(bus, "org.freedesktop.DBus") != daemon.pid:
                        raise RuntimeError("Not the test's private bus")
                    # DO_NOT_QUEUE. Require PRIMARY_OWNER on our new daemon only.
                    if driver(bus, "RequestName", GLib.Variant("(su)", (PORTAL, 4))) != 1:
                        raise RuntimeError("Could not register the private portal")
                    yield bus, env
                finally:
                    bus.close_sync()
            finally:
                if daemon.poll() is None:
                    daemon.terminate()
                    try:
                        daemon.wait(timeout=3)
                    except subprocess.TimeoutExpired:
                        daemon.kill()
                        daemon.wait(timeout=3)


class Appearance:
    """Only implement the two members used by the pinned WarpUI client."""

    def __init__(self, bus):
        self.bus = bus
        self.app = None
        self.value = SCHEME["dark"]
        self.read = threading.Event()

    def on_call(self, bus, sender, _path, _interface, method, params, invocation):
        if (method != "Read" or params.unpack() != KEY or self.app.poll() is not None
                or owner(bus, sender) != self.app.pid):
            invocation.return_dbus_error("org.freedesktop.DBus.Error.AccessDenied", "Unexpected Read")
            return
        # The legacy Settings.Read result has two nested variants.
        inner = GLib.Variant("v", GLib.Variant("u", self.value))
        invocation.return_value(GLib.Variant("(v)", (inner,)))
        self.read.set()

    def change(self, theme):
        self.value = SCHEME[theme]
        self.read.clear()
        signal = GLib.Variant("(ssv)", (*KEY, GLib.Variant("u", self.value)))
        self.bus.emit_signal(None, OBJECT, SETTINGS, "SettingChanged", signal)


def frame(server, app, window, settings, theme, spec):
    if not settings.read.wait(5):
        raise TimeoutError(f"The child did not read {theme} from the private portal")
    deadline = time.monotonic() + 5
    while True:
        verify_window(server, app, window)
        bounds = window.get_geometry()
        if (bounds.width, bounds.height) != (1120, 720) or bounds.depth not in (24, 32):
            raise RuntimeError("Unexpected System window dimensions or depth")
        for (name, x, y), color in zip(spec["samples"], spec["states"]["home"], strict=True):
            sample = window.get_image(x % bounds.width, y, 1, 1, X.ZPixmap, 0xFFFFFF)
            if sample.data[:3][::-1].hex() != spec[theme][color]:
                break
        else:
            png = capture(window, shell=True)
            verify_window(server, app, window)
            return png
        if time.monotonic() > deadline:
            raise TimeoutError(f"System {theme} did not repaint {name}")
        time.sleep(0.05)


def exercise(server, bus, env):
    settings = Appearance(bus)
    spec = json.loads(Path(__file__).with_name("shell_frames.json").read_text(encoding="utf-8"))
    # Newer Gio bindings fix method invocation ownership. Older Ubuntu ships the original API.
    register = getattr(bus, "register_object_with_closures2", bus.register_object)
    registration = register(OBJECT, INTERFACE.interfaces[0], settings.on_call)
    loop = GLib.MainLoop()
    worker = threading.Thread(target=loop.run, daemon=True)
    with subprocess.Popen([str(BINARY), "--theme=system"], cwd=BINARY.parent, env=env) as app:
        settings.app = app
        worker.start()
        try:
            window = wait_for_window(server, app)
            time.sleep(1)
            dark = frame(server, app, window, settings, "dark", spec)
            settings.change("light")
            light = frame(server, app, window, settings, "light", spec)
            settings.change("dark")
            restored = frame(server, app, window, settings, "dark", spec)
            if dark != restored or dark == light:
                raise RuntimeError("System appearance did not change reversibly")
            close_window(server, app, window)
            if app.wait(timeout=10) != 0:
                raise RuntimeError("Abnormal child exit")
            return {"dark": dark, "light": light}
        finally:
            if app.poll() is None:
                app.kill()
                app.wait(timeout=5)
            loop.quit()
            worker.join(timeout=3)
            if worker.is_alive():
                raise TimeoutError("Private portal did not stop")
            bus.unregister_object(registration)


def main():
    require_xvfb()
    if not BINARY.is_file() or BINARY.is_symlink() or not BINARY.stat().st_size:
        raise RuntimeError("Build a regular release executable first")
    server = display.Display()
    try:
        screen = server.screen()
        if (screen.root.query_tree().children or server.display.info.image_byte_order != X.LSBFirst
                or (screen.width_in_pixels, screen.height_in_pixels, screen.root_depth) != (1280, 800, 24)):
            raise RuntimeError("Expected an empty 1280x800x24 Xvfb")
        with private_bus() as (bus, env):
            images = exercise(server, bus, env)
    finally:
        server.close()
    output = Path(tempfile.mkdtemp(prefix="smoke-", dir=TARGET))
    for theme, data in images.items():
        path = output / f"linux-system-{theme}.png"
        with path.open("xb") as image:
            image.write(data)
        print(f"{hashlib.sha256(data).hexdigest()}  {path}")
    print("PASS. One System window followed dark, light and dark again, then exited normally.")


if __name__ == "__main__":
    main()
