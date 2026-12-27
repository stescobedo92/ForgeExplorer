# Linux shutdown regression

The original Phase 1 build launched a new graphics worker as its last window was closing. **The isolated repair completed 70 clean closes and the integrated release completed 20.** All ten repaired-build traces recorded zero threads starting between the close marker and the main thread reaching `exit`. No graphics fallback was disabled.

## What failed

The [first investigation](LINUX_PROFILING.md#failures-and-controls) found an unidentified SIGSEGV after closing an idle window and SIGABRT with the WSL Direct3D 12 bridge. These later experiments used the same Ubuntu 26.04.1 x86-64 WSL2 test host and private Xvfb configuration.

- **Direct3D 12.** In the [original trace](measurements/linux-p1-shutdown-original-trace.json), the new EGL worker entered Gallium's `driCreateNewScreen3` and DXCore's `DXCoreCreateAdapterFactory` before aborting. The main thread was already in `exit` and running LLVM's finalizer. A separate [untraced 30-second check](measurements/linux-p1-shutdown-original-idle.json) reproduced SIGABRT. Both runs used the OpenGL mask and `GALLIUM_DRIVER=d3d12` for the test child only. The test required both Direct3D 12 and DXCore mappings. It never connected to an existing WSLg display.
- **Software OpenGL.** Restricting the test app to one available CPU made a second failure reproducible. With no Direct3D 12 or DXCore mappings, the [untraced burst](measurements/linux-p1-shutdown-original-burst-gl1.json) ended on SIGSEGV at close eight. A [separate exit trace](measurements/linux-p1-shutdown-original-trace-gl1.json) showed an EGL worker in `xcb_request_check` when the main thread entered `exit`. The [30-second control](measurements/linux-p1-shutdown-original-idle-gl1.json) closed normally. The crash is timing-sensitive. The trace captured the overlapping worker. The faulting instruction remains unknown. The first historical SIGSEGV had no recorded mask or stack, so it cannot be attributed conclusively to a particular driver.
- **Default and Vulkan.** The [original trace](measurements/linux-p1-shutdown-original-trace.json) also found a new worker inside `dlopen` on both paths. The Vulkan stack includes `vkCreateInstance`. A successful exit alone would have missed this overlap.

## Lifecycle change

At the [pinned revision](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/windowing/winit/window.rs#L903-L921), dropping the renderer reset the shared instance. That [initializer](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/rendering/wgpu/mod.rs#L114-L129) waited only for a lock signal.

The local [window close handler](../vendor/warpui/src/windowing/winit/event_loop/mod.rs) now [releases the rendering surface](../vendor/warpui/src/windowing/winit/window.rs) before the last native window is destroyed. It skips starting a replacement on final close. Recovery can still recreate a renderer. The [instance owner](../vendor/warpui/src/rendering/wgpu/mod.rs) retains and joins a pending initialization thread before replacement or termination. [Font startup failure](../crates/ferric-app/src/main.rs) also waits for initialization before exiting.

## Isolated comparison

Both binaries used the Phase 1 shell. The second isolates the renderer and early-exit changes from the later application work. The [driver](../tests/linux_shutdown.py) validates the executable digests before and after each series.

| Build | SHA-256 | Stripped bytes |
| --- | --- | ---: |
| Original | `10cdd2bef7f1d4805ac6900c3278b2409314111f33de0663487e733cbb28021e` | 17,468,720 |
| Patched | `c46c07b1cacaac5c62693a8435dce46ce75f8982666b545db8a59ef5fffdfebd` | 17,454,672 |

| Check | Original | Patched |
| --- | --- | --- |
| New workers at main exit across four modes | [One per mode](measurements/linux-p1-shutdown-original-trace.json), bridge aborted | [Zero in all four](measurements/linux-p1-shutdown-patched-trace.json) |
| New workers with one-CPU GL | [One](measurements/linux-p1-shutdown-original-trace-gl1.json) | [Zero](measurements/linux-p1-shutdown-patched-trace-gl1.json) |
| Idle 30 seconds across four modes | [Bridge aborted](measurements/linux-p1-shutdown-original-idle.json) | [4/4 clean](measurements/linux-p1-shutdown-patched-idle.json) |
| Idle 30 seconds with one-CPU GL | [1/1 clean](measurements/linux-p1-shutdown-original-idle-gl1.json) | [1/1 clean](measurements/linux-p1-shutdown-patched-idle-gl1.json) |
| Twelve one-CPU GL closes | [SIGSEGV at 8](measurements/linux-p1-shutdown-original-burst-gl1.json) | [12/12 clean](measurements/linux-p1-shutdown-patched-burst-gl1.json) |
| Twelve rounds across four modes | Stopped repeating the failing bridge | [48/48 clean](measurements/linux-p1-shutdown-patched-burst.json) |

## Integrated release

The integrated Linux executable measured 17,505,488 bytes and passed the private-path scan. Its SHA-256 was `91ad932fc54ed26d94161547681492f3f1d8d294e194f9727a30d5a0b8f7fca1`. Both the [four-mode trace](measurements/linux-p1-shutdown-integrated-trace.json) and [single-CPU GL trace](measurements/linux-p1-shutdown-integrated-trace-gl1.json) confirmed normal exits with zero new threads after the close marker. The [four-mode burst](measurements/linux-p1-shutdown-integrated-burst.json) completed 12 direct closes and the [single-CPU GL burst](measurements/linux-p1-shutdown-integrated-burst-gl1.json) completed three. These integrated checks used three rounds per mode. The 30-second controls above apply to the isolated comparison.

## Reproduction

Use the [Linux test prerequisites](LINUX_PROFILING.md#reproduction). Set `FERRIC_BUILD` to the private build root. Preserve the original and patched executables under its `phase1-shutdown/original/release` and `phase1-shutdown/patched/release` directories. For traces, privately extract the signed Resolute main packages under `phase1-gdb/deps`. The reference used GDB 17.1-2ubuntu1, libbabeltrace1 1.5.11-5build1, libdw1t64 and libdebuginfod1t64 0.194-4, libipt2 2.1.2-3 and libsource-highlight4t64 3.1.9-4.3build2. Independent verification covered the Ubuntu archive signature, index, six package hashes and extracted files.

```sh
export CARGO_TARGET_DIR="$FERRIC_BUILD/phase1-shutdown/original"
run_shutdown_check() {
  timeout --kill-after=10s 255s xvfb-run -a -s '-screen 0 1280x1024x24 -nolisten tcp -dpi 96' \
    dbus-run-session -- python3 -B tests/linux_shutdown.py "$@"
}
run_shutdown_check patched trace
run_shutdown_check patched trace --gl-single-cpu
run_shutdown_check patched idle
run_shutdown_check patched idle --gl-single-cpu
run_shutdown_check patched burst
run_shutdown_check patched burst --gl-single-cpu

# With the pinned integrated build at $FERRIC_BUILD/target/release/ferric-app
run_shutdown_check integrated trace
run_shutdown_check integrated trace --gl-single-cpu
run_shutdown_check integrated burst --rounds 3
run_shutdown_check integrated burst --rounds 3 --gl-single-cpu
```

Each series uses a new temporary profile and an isolated display. The driver requires a zero core limit and a local `core` pattern. It verifies the child's X11 identity and sends `WM_DELETE_WINDOW` directly. The ordinary modes are default, OpenGL, Vulkan and the WSL bridge. Bursts wait 0.5 seconds after the window becomes viewable, or 1.8 seconds for the one-CPU GL schedule. An abnormal exit stops the series and returns failure with partial results. The original is a failing control.

GDB launches only the pinned executable, with startup files, script auto-loading and remote symbol fetching disabled. The test verifies F6 changed and restored the Home pixels. It sets a marker immediately before requesting close, then counts newly observed threads up to a breakpoint on `exit`. This interval begins before application receipt of the request. A new thread fails the check even if it finishes before the breakpoint. Only allowlisted module and function labels are retained. No core dumps, process IDs, addresses, file paths or captured pixels are saved.

The first one-CPU traces restricted both debugger and application. Additional diagnostic attempts showed debugger failures and timeouts under that restriction. Those attempts were excluded from application results. The current trace controller sets affinity only on the verified test process at its first instruction. Untraced checks have always limited only the application. These observations cover this WSL host and its tested drivers.
