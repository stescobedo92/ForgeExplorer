"""Exercise software-only X11 discovery on a private Mesa/Xvfb display."""
import json
import os
from pathlib import Path
import select
import signal
import subprocess
import tempfile
import time

from Xlib import display

from linux_backends import environment
from linux_shutdown import exercise, graphics
from measure_linux import deadline, digest
from smoke_linux import BINARY, close_window, fixture_home, require_xvfb, wait_for_window


def children(app):
    if app.poll() is not None:
        raise RuntimeError("Application exited before observation")
    return [int(pid) for file in Path(f"/proc/{app.pid}/task").glob("*/children")
            for pid in file.read_text().split()]


def observe_child(app, fault):
    """Signal only this test's own verified probe via a pinned process handle."""
    until = time.monotonic() + 6
    peak = 0
    seen = False
    while time.monotonic() < until:
        ids = children(app)
        if not ids:
            if seen:
                return peak
            time.sleep(0.001)
            continue
        if len(ids) != 1:
            raise RuntimeError("Expected a single discovery child")
        pid, = ids
        proc = Path(f"/proc/{pid}")
        try:
            fd = os.pidfd_open(pid)
            try:
                if (children(app) != [pid] or (proc / "exe").resolve() != BINARY
                        or app.poll() is not None):
                    continue
                seen = True
                if fault:
                    watcher = select.poll()
                    watcher.register(fd, select.POLLIN)
                    armed = time.monotonic()
                    try:
                        signal.pidfd_send_signal(fd, fault)
                        if not watcher.poll(5000):
                            raise TimeoutError("Probe did not exit after fault")
                        if fault == signal.SIGSTOP and time.monotonic() - armed < 1.8:
                            raise RuntimeError("Stopped probe exited before the timeout interval")
                    finally:
                        if fault == signal.SIGSTOP and not watcher.poll(0):
                            signal.pidfd_send_signal(fd, signal.SIGCONT)
                    return None
                for line in (proc / "status").read_text().splitlines():
                    if line.startswith("VmHWM:"):
                        peak = max(peak, int(line.split()[1]) * 1024)
            finally:
                os.close(fd)
        except (FileNotFoundError, ProcessLookupError):
            if fault:
                raise RuntimeError("Missed probe fault injection") from None
        time.sleep(0.001)
    raise TimeoutError("Discovery child missing or stuck")


def trial(server, mode, fault=None):
    if server.screen().root.query_tree().children:
        raise RuntimeError("Expected an empty test display")
    with tempfile.TemporaryDirectory(prefix="ferric-discovery-") as tmp:
        env = environment(mode)
        env.update(fixture_home(tmp))
        env.update(XDG_CACHE_HOME=tmp, XDG_DATA_HOME=tmp, XDG_STATE_HOME=tmp,
                   TMPDIR=tmp, XDG_RUNTIME_DIR=tmp)
        with subprocess.Popen([str(BINARY)], cwd=tmp, env=env, stdin=subprocess.DEVNULL,
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL) as app:
            try:
                signal.alarm(35)
                high_water = observe_child(app, fault) if mode == "default" else None
                window = wait_for_window(server, app)
                exercise(server, app, window)
                modules = graphics(app, mode)
                if children(app):
                    raise RuntimeError("A child was still present after interactive paint")
                if mode == "default" and fault is None:
                    if modules or not high_water:
                        raise RuntimeError("Requires CPU-only Mesa Vulkan and OpenGL")
                elif mode == "gl" and "libEGL" not in modules:
                    raise RuntimeError("Missing OpenGL override")
                elif mode == "vulkan" and "libvulkan_lvp" not in modules:
                    raise RuntimeError("Missing Vulkan override")
                elif not {"libvulkan_lvp", "libEGL"}.intersection(modules):
                    raise RuntimeError("Ordinary renderer did not load after override or probe failure")
                close_window(server, app, window)
                if app.wait(timeout=10) != 0:
                    raise RuntimeError("Abnormal shutdown")
                return dict(mode=mode, fault=fault.name if fault else None,
                            probe_sampled_high_water_bytes=high_water, loaded=modules,
                            children_after_interaction=0, exit=0)
            finally:
                signal.alarm(0)
                if app.poll() is None:
                    app.kill()
                    app.wait(timeout=5)


def main():
    require_xvfb()
    if BINARY.resolve() != BINARY:
        raise RuntimeError("Use an absolute canonical release path")
    sha = digest(BINARY)
    signal.signal(signal.SIGALRM, deadline)
    server = display.Display()
    try:
        env = environment("default")
        env["FERRIC_X11_ADAPTER_PARENT"] = "invalid"
        rejected = subprocess.run([str(BINARY)], env=env, timeout=10, stdin=subprocess.DEVNULL,
                                  stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        if rejected.returncode != 1:
            raise RuntimeError("Invalid helper request was accepted")
        rows = [trial(server, mode) for mode in ("default", "gl", "vulkan")]
        rows.extend(trial(server, "default", fault) for fault in (signal.SIGTERM, signal.SIGSTOP))
    finally:
        server.close()
    if sha != digest(BINARY):
        raise RuntimeError("Release changed")
    print(json.dumps(dict(sha256=sha, invalid_parent_exit=rejected.returncode, trials=rows), indent=2))


if __name__ == "__main__":
    main()
