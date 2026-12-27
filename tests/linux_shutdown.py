"""Check last-window teardown on a private Linux Xvfb instance. No desktop access."""

import argparse
from contextlib import suppress
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time

import linux_backends as probe

GDB_SHA256 = "e5272927fc1b40345748dfa4133ec2a50caeb5f209a44099dd2c48679911c59c"
LIBRARIES = {
    "libbabeltrace.so.1": "fdf7e515da7037c94cc601b9e84ad834680725fe7a8c044a3593ad23429bf1dd",
    "libbabeltrace-ctf.so.1": "3dc9bd8a7d188ffd4b55c4a0a649613f2351225b7b9996f353e4252d4676c17b",
    "libdw.so.1": "90800ff93118a11d544273bc31a629587395f0d51d98465beb9cab67d85e183a",
    "libdebuginfod.so.1": "de47d33dc64fd76934e37507c49e1472a6ef0713ff550aa30665db75fb3b9ab6",
    "libipt.so.2": "e84115c10f587aebdf8fafdda9568c32f296c1244747b3f6c894c8c43757aba9",
    "libsource-highlight.so.4": "2128c588d7be1e12ea0e323942d4973301068900681d168a701f5ec63819b8c8",
}
MODES = (*probe.MODES, "gl_d3d12")
BUILDS = {
    "phase2": ("target",
               "281a1fb0efc93aee0fcd313d887eed73f13e762fda8a48672e0696a7c8d0280e"),
    "original": ("phase1-shutdown/original", probe.BASELINE_SHA256),
    "patched": ("phase1-shutdown/patched",
                "c46c07b1cacaac5c62693a8435dce46ce75f8982666b545db8a59ef5fffdfebd"),
    "integrated": ("target",
                   "91ad932fc54ed26d94161547681492f3f1d8d294e194f9727a30d5a0b8f7fca1"),
}

LABELS = {
    "libc.so": "libc", "ld-linux": "loader", "libGLX": "GLX", "libEGL": "EGL",
    "libgallium": "Gallium", "libd3d12": "D3D12", "libdxcore": "DXCore",
    "libxcb": "XCB", "libLLVM": "LLVM", "libvulkan": "Vulkan", "libexpat": "Expat", "libX11": "X11",
}
SYMBOLS = {"exit", "abort", "raise", "pthread_kill", "dlopen", "dlclose", "_fini",
           "DXCoreCreateAdapterFactory", "D3D12GetInterface", "driCreateNewScreen3",
           "eglInitialize", "eglTerminate", "vkCreateInstance", "vkDestroyInstance",
           "xcb_request_check", "XML_ParseBuffer", "pthread_mutex_lock", "getenv", "XCloseDisplay"}

# Runs inside GDB. The only persisted stack data are labels from these fixed lists.
GDB_PROBE = f"labels = {LABELS!r}\nsymbols = {SYMBOLS!r}\n" + r"""
import gdb, json, os

def trace(thread):
    thread.switch()
    frame = gdb.newest_frame()
    result = []
    for _ in range(48):
        if not frame:
            break
        try:
            module = os.path.basename(gdb.solib_name(frame.pc()) or "")
            label = next((tag for key, tag in labels.items() if module.startswith(key)),
                         "other" if module else "executable_or_unknown")
            name = frame.name()
            if name in symbols:
                label += "!" + name
            if not result or result[-1] != label:
                result.append(label)
            frame = frame.older()
        except gdb.error:
            break
    return result

workers = set()
signals = []
report = {}

def spawned(event):
    if os.path.exists("closing"):
        workers.add(event.inferior_thread.ptid[1])

def stopped(event):
    if isinstance(event, gdb.SignalEvent):
        signals.append(event.stop_signal)

if single:
    # Stop at exec before the app starts any workers. Leave GDB unconstrained.
    gdb.execute("starti")
    child = gdb.selected_inferior()
    if (len(gdb.inferiors()) != 1 or not child.pid
            or os.path.realpath(f"/proc/{child.pid}/exe") != child.progspace.filename):
        raise RuntimeError("Unexpected test process")
    os.sched_setaffinity(child.pid, {min(os.sched_getaffinity(0))})
gdb.events.new_thread.connect(spawned)
gdb.events.stop.connect(stopped)
gdb.execute("set breakpoint pending on")
gdb.execute("break exit")
gdb.execute("continue" if single else "run")
if not signals:
    main = gdb.selected_thread()
    if main is None or main.ptid[1] != gdb.selected_inferior().pid:
        raise RuntimeError("No primary exit breakpoint")
    hits = [thread for thread in gdb.selected_inferior().threads()
            if thread.ptid[1] in workers]
    report["workers_at_exit"] = [trace(thread) for thread in hits]
    report["new_threads_before_exit"] = len(workers)
    main.switch()
    gdb.execute("continue")
if signals:
    current = gdb.selected_thread()
    report["signal"] = signals[-1]
    report["fault_thread"] = trace(current)
    report["fault_after_close_spawn"] = current.ptid[1] in workers
    for thread in gdb.selected_inferior().threads():
        if thread.ptid[1] == gdb.selected_inferior().pid:
            report["main_thread"] = trace(thread)
            break
else:
    report["exit"] = int(gdb.parse_and_eval("$_exitcode"))
print("FerricShutdown " + json.dumps(report))
"""


def checked_build(name):
    base = Path(os.environ["FERRIC_BUILD"])
    if (base.resolve() != base or base.stat().st_uid != os.getuid()
            or base.stat().st_mode & 0o077 or any(c in str(base) for c in ":;$")
            or any(c.isspace() for c in str(base))):
        raise RuntimeError("A private canonical build root is required")
    relative, expected = BUILDS[name]
    binary = base / relative / "release/ferric-app"
    if binary.resolve() != binary or probe.digest(binary) != expected:
        raise RuntimeError("Unrecognized shutdown test build")
    if probe.BINARY != base / BUILDS["original"][0] / "release/ferric-app":
        raise RuntimeError("Point CARGO_TARGET_DIR at the preserved original")
    return base, binary


def debugger(base, directory, single):
    """Use only signed-package extracts with these exact bytes for the debugger."""
    prefix = base / "phase1-gdb/deps/usr"
    tool = prefix / "bin/gdb"
    if tool.resolve() != tool or probe.digest(tool) != GDB_SHA256:
        raise RuntimeError("Unexpected debugger")
    libs = directory / "tools"
    libs.mkdir(mode=0o700)
    for name, expected in LIBRARIES.items():
        library = (prefix / "lib/x86_64-linux-gnu" / name).resolve()
        if not library.is_relative_to(prefix) or probe.digest(library) != expected:
            raise RuntimeError("Unexpected debugger dependency")
        (libs / name).symlink_to(library)
    args = [str(tool), "-nx", "-nh", "--quiet", "--batch"]
    for command in (
        "set auto-load off", "set debuginfod enabled off", "set startup-with-shell off",
        "set disable-randomization off", "set confirm off", "set print frame-arguments none",
        "set print thread-events off", "unset environment LD_LIBRARY_PATH",
    ):
        args.extend(["-iex", command])
    program = f"single = {single!r}\n" + GDB_PROBE
    args.extend(["-ex", "python exec(" + repr(program) + ")", "--args"])
    return args


class DebugChild:
    """Accept the single direct inferior of this debugger, never attach to a PID."""

    def __init__(self, owner, binary):
        self.owner = owner
        self.binary = binary
        children = Path(f"/proc/{owner.pid}/task/{owner.pid}/children")
        end = time.monotonic() + 10
        while time.monotonic() < end and owner.poll() is None:
            kids = children.read_text().split()
            if len(kids) == 1:
                self.pid = int(kids[0])
                fd = os.pidfd_open(self.pid)
                try:
                    if children.read_text().split() == kids and self.poll() is None:
                        self.fd = fd
                        return
                finally:
                    if not hasattr(self, "fd"):
                        os.close(fd)
            time.sleep(0.01)
        raise RuntimeError("The debugger failed to launch the expected child")

    def poll(self):
        if self.owner.poll() is not None:
            return 1
        return None if Path(f"/proc/{self.pid}/exe").resolve() == self.binary else 1


def graphics(app, mode):
    if app.poll() is not None:
        raise RuntimeError("Child exited before graphics check")
    contents = Path(f"/proc/{app.pid}/maps").read_bytes()
    if app.poll() is not None:
        raise RuntimeError("Child exited during graphics check")
    labels = ("libvulkan_lvp", "libgallium", "libEGL", "libd3d12", "libdxcore")
    loaded = [key for key in labels if key.encode() in contents]
    if mode == "gl_d3d12" and not set(labels[1:]).issubset(loaded):
        raise RuntimeError("The required WSL bridge was not loaded")
    return loaded


def exercise(server, app, window):
    def stable(predicate):
        previous = None
        end = time.monotonic() + 12
        while time.monotonic() < end:
            current = probe.signature(server, app, window)
            if current == previous and len(set(current)) > 4 and predicate(current):
                return current
            previous = current
            time.sleep(0.08)
        raise RuntimeError("Expected a stable Home paint")

    probe.focus_window(server, app, window)
    initial = stable(lambda _: True)
    for focused in (True, False):
        probe.send_key(server, app, window, "F6")
        stable(lambda observed: (observed != initial) == focused)


def trace_status(data):
    prefix = b"FerricShutdown "
    reports = [row[len(prefix):] for row in data.splitlines() if row.startswith(prefix)]
    if len(reports) != 1:
        raise RuntimeError("Missing debugger summary")
    result = json.loads(reports[0])
    expected = {"new_threads_before_exit", "workers_at_exit"}
    if not isinstance(result, dict) or type(result.get("new_threads_before_exit")) is not int:
        raise ValueError("Invalid debugger counters")
    stacks = result.get("workers_at_exit")
    if not isinstance(stacks, list) or not 0 <= len(stacks) <= result["new_threads_before_exit"]:
        raise ValueError("Invalid worker count")
    if "signal" in result:
        expected |= {"signal", "fault_thread", "main_thread", "fault_after_close_spawn"}
        if (result["signal"] not in {"SIGABRT", "SIGSEGV", "SIGBUS", "SIGILL"}
                or type(result.get("fault_after_close_spawn")) is not bool):
            raise ValueError("Unexpected stop status")
        stacks = [*stacks, result.get("fault_thread"), result.get("main_thread")]
    else:
        expected.add("exit")
        if type(result.get("exit")) is not int:
            raise ValueError("Missing inferior exit status")
    if result.keys() != expected:
        raise ValueError("Unexpected debugger fields")
    allowed = set(LABELS.values()) | {"other", "executable_or_unknown"}
    for stack in stacks:
        if not isinstance(stack, list) or not 1 <= len(stack) <= 48:
            raise ValueError("Invalid stack")
        for entry in stack:
            if not isinstance(entry, str):
                raise ValueError("Unexpected frame")
            library, separator, symbol = entry.partition("!")
            if library not in allowed or (separator and symbol not in SYMBOLS):
                raise ValueError("Unrecognized frame")
    return result


def trial(server, binary, directory, mode, scenario, args, single):
    if server.screen().root.query_tree().children:
        raise RuntimeError("Expected an empty Xvfb display")
    env = probe.environment("gl" if mode == "gl_d3d12" else mode)
    for key in ("HOME", "XDG_CACHE_HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME",
                "XDG_STATE_HOME", "XDG_RUNTIME_DIR", "TMPDIR"):
        env[key] = str(directory)
    if mode == "gl_d3d12":
        env["GALLIUM_DRIVER"] = "d3d12"
    if args:
        env.update(LD_LIBRARY_PATH=str(directory / "tools"), DEBUGINFOD_URLS="")
    marker = directory / "closing"
    marker.unlink(missing_ok=True)
    prefix = []
    if single and not args:
        prefix = ["/usr/bin/taskset", "-c", str(min(os.sched_getaffinity(0)))]
    owner = subprocess.Popen(
        [*prefix, *args, str(binary)], cwd=directory, env=env, stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE if args else subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    app = None
    debug_finished = False
    try:
        signal.alarm(75)
        app = DebugChild(owner, binary) if args else owner
        window = probe.wait_for_window(server, app, poll_interval=0.005)
        if scenario == "idle":
            time.sleep(30)
        elif scenario == "burst":
            time.sleep(1.8 if single else 0.5)
        else:
            exercise(server, app, window)
        modules = graphics(app, mode)
        marker.touch(exist_ok=False)
        probe.close_window(server, app, window)
        data, _ = owner.communicate(timeout=15)
        if args:
            if owner.returncode:
                raise RuntimeError("Debugger failed")
            status = trace_status(data)
            debug_finished = True
        elif owner.returncode < 0:
            status = {"signal": signal.Signals(-owner.returncode).name}
        else:
            status = {"exit": owner.returncode}
        return {"mode": mode, "loaded": modules, **status}
    finally:
        signal.alarm(0)
        if isinstance(app, DebugChild):
            try:
                if not debug_finished:
                    with suppress(ProcessLookupError):
                        signal.pidfd_send_signal(app.fd, signal.SIGKILL)
            finally:
                os.close(app.fd)
        if owner.poll() is None:
            owner.kill()
            owner.wait(timeout=5)
        if owner.stdout is not None:
            owner.stdout.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("build", choices=BUILDS)
    parser.add_argument("scenario", choices=("trace", "focus", "idle", "burst"))
    parser.add_argument("--gl-single-cpu", action="store_true",
                        help="Run GL only with the test process restricted to one available CPU")
    parser.add_argument("--rounds", type=int, choices=(3, 12), help="Burst rounds, default 12")
    args = parser.parse_args()
    if args.rounds and args.scenario != "burst":
        parser.error("--rounds applies only to burst tests")
    modes = ("gl",) if args.gl_single_cpu else MODES
    base, binary = checked_build(args.build)
    rows = []
    repeats = (args.rounds or 12) if args.scenario == "burst" else 1
    with probe.isolated_display(baseline=True) as server, tempfile.TemporaryDirectory(dir=base) as tmp:
        directory = Path(tmp)
        command = debugger(base, directory, args.gl_single_cpu) if args.scenario == "trace" else []
        for index in range(repeats):
            for mode in modes:
                result = trial(server, binary, directory, mode, args.scenario, command,
                               args.gl_single_cpu)
                rows.append({"round": index + 1, **result})
                if result.get("exit") != 0:
                    break
            if result.get("exit") != 0:
                break
    checked_build(args.build)
    passed = (len(rows) == repeats * len(modes)
              and all(row.get("exit") == 0 and not row.get("new_threads_before_exit")
                      for row in rows))
    print(json.dumps({"sha256": BUILDS[args.build][1], "scenario": args.scenario,
                      "gl_single_cpu": args.gl_single_cpu, "passed": passed, "samples": rows}, indent=2))
    return 0 if passed else 1


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, RuntimeError, ValueError, subprocess.SubprocessError) as error:
        sys.exit(f"Incomplete shutdown run ({type(error).__name__})")
