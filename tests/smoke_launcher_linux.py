"""Capture the original app icon from Rofi's real desktop-entry browser on Xvfb."""

import os
from pathlib import Path
import shutil
import struct
import subprocess
import tempfile
import time

from Xlib import X, Xatom, display

from smoke_linux import BINARY, ROOT, TARGET, require_xvfb


def stage(home):
    """Stage only the project entry and its hicolor assets. Never install on the host."""
    if BINARY.is_symlink() or not BINARY.is_file() or not os.access(BINARY, os.X_OK):
        raise RuntimeError("Build the release first")
    env = os.environ.copy()
    env.pop("WAYLAND_DISPLAY", None)
    env.update(HOME=str(home), PATH=f"{BINARY.parent}:{os.environ['PATH']}")
    for key in ("CONFIG_HOME", "DATA_HOME", "CACHE_HOME", "RUNTIME_DIR", "STATE_HOME"):
        folder = home / key
        folder.mkdir(mode=0o700)
        env["XDG_" + key] = str(folder)
    env["XDG_DATA_DIRS"] = env["XDG_DATA_HOME"]
    env["XDG_CONFIG_DIRS"] = env["XDG_CONFIG_HOME"]
    # Keep MIME recognition and the host's image decoders without exposing desktop entries.
    for name in ("mime", "glycin-loaders"):
        source = Path("/usr/share") / name
        if source.is_dir():
            (home / "DATA_HOME" / name).symlink_to(source, target_is_directory=True)
    apps = home / "DATA_HOME/applications"
    apps.mkdir()
    entry = ROOT / "assets/linux/ferric-files.desktop"
    subprocess.run(["desktop-file-validate", entry], check=True, timeout=5)
    shutil.copyfile(entry, apps / entry.name)
    icons = home / "DATA_HOME/icons/hicolor"
    icons.mkdir(parents=True)
    shutil.copyfile("/usr/share/icons/hicolor/index.theme", icons / "index.theme")
    for size in (16, 24, 32, 48, 64):
        directory = icons / f"{size}x{size}/apps"
        directory.mkdir(parents=True)
        shutil.copyfile(ROOT / f"assets/icons/png/{size}.png", directory / "ferric-files.png")
    return env


def owned_window(server, child):
    windows = [w for w in server.screen().root.query_tree().children
               if w.get_attributes().map_state == X.IsViewable]
    if child.poll() is not None or len(windows) != 1:
        raise RuntimeError("Expected a single visible launcher")
    window = windows[0]
    pid = window.get_full_property(server.intern_atom("_NET_WM_PID"), Xatom.CARDINAL)
    bounds = window.get_geometry()
    if (not pid or list(pid.value) != [child.pid] or window.get_wm_class() != ("rofi", "Rofi")
            or window.get_wm_name() != "rofi - drun" or bounds.width != 400
            or not 40 <= bounds.height <= 180 or bounds.depth not in (24, 32)
            or server.display.info.image_byte_order != X.LSBFirst):
        raise RuntimeError("Unexpected Rofi window")
    return window, (bounds.x, bounds.y, bounds.width, bounds.height)


def capture(server, child):
    """Check for the mint and petrol icon colors in the result gutter before saving."""
    window, geometry = owned_window(server, child)
    width, height = geometry[2:]
    pixels = window.get_image(0, 0, 36, height, X.ZPixmap, 0xFFFFFF)
    # The launcher's 32-bit X visual may use the opposite channel order to WarpUI.
    visual, = (v for d in server.screen().allowed_depths for v in d.visuals
               if v.visual_id == pixels.visual)
    masks = (visual.red_mask, visual.green_mask, visual.blue_mask)
    if set(masks) != {0xFF, 0xFF00, 0xFF0000}:
        raise RuntimeError("Expected eight-bit color channels")
    r, g, b = (mask.bit_length() // 8 - 1 for mask in masks)
    mint = petrol = 0
    for pixel in struct.iter_unpack("4B", pixels.data):
        red, green, blue = pixel[r], pixel[g], pixel[b]
        mint += red < 140 and green > 190 and 155 < blue < 225
        petrol += red < 25 and 25 < green < 78 and 32 < blue < 95
    if mint < 35 or petrol < 140:
        raise RuntimeError("No Ferric icon in the launcher")
    data = None
    for command in (["xwd", "-silent", "-id", str(window.id)], ["xwdtopnm"], ["pnmtopng"]):
        data = subprocess.run(
            command, input=data, stdout=subprocess.PIPE, check=True, timeout=5
        ).stdout
    if (owned_window(server, child) != (window, geometry)
            or not data.startswith(b"\x89PNG\r\n\x1a\n")
            or struct.unpack_from(">II", data, 16) != (width, height)):
        raise RuntimeError("Launcher changed during capture or invalid PNG")
    return data


def main():
    require_xvfb()
    server = display.Display()
    try:
        if server.screen().root.query_tree().children:
            raise RuntimeError("Expected an empty Xvfb session")
        with tempfile.TemporaryDirectory(dir=TARGET, prefix="rofi-") as profile:
            env = stage(Path(profile))
            launcher = shutil.which("rofi")
            if not launcher or not Path(launcher).is_absolute():
                raise RuntimeError("Use an absolute launcher search path")
            command = [
                launcher, "-no-config", "-no-plugins",
                "-show", "drun", "-show-icons", "-icon-theme", "hicolor", "-disable-history",
                "-filter", "Ferric", "-theme-str",
                "window { width: 400px; } listview { lines: 1; } element-icon { size: 24px; }",
            ]
            with subprocess.Popen(command, env=env, cwd=profile) as child:
                try:
                    time.sleep(1)
                    png = capture(server, child)
                finally:
                    if child.poll() is None:
                        child.terminate()
                        try:
                            child.wait(timeout=5)
                        except subprocess.TimeoutExpired:
                            child.kill()
    finally:
        server.close()
    folder = Path(tempfile.mkdtemp(dir=TARGET, prefix="smoke-"))
    with (folder / "linux-launcher.png").open("xb") as image:
        image.write(png)
    print(f"Rofi desktop-entry capture saved to {folder}")


if __name__ == "__main__":
    main()
