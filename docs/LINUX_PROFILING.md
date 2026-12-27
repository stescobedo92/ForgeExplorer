# Phase 1 Linux rendering and heap profile

**Keep WarpUI's default adapter selection.** Vulkan alone had the smallest measured working set, 134,041,600 bytes. It still exceeded 80 MB by 54,041,600 bytes on the empty Home tab and removed the OpenGL fallback. No renderer, driver setting or budget changed in production.

These runs used the [accepted Phase 1 release](PERFORMANCE.md#phase-1-shell-measurements) from `6fb3e8ef4a941100e00056b69044d7961ebbd485` with SHA-256 `10cdd2bef7f1d4805ac6900c3278b2409314111f33de0663487e733cbb28021e`. The [reference host](PERFORMANCE.md#phase-0-scope) ran Ubuntu 26.04.1 x86-64 under WSL2, Mesa 26.2.4, LLVM 22.1.2 and a private 1280 × 1024 Xvfb display at 96 DPI. The client was 1120 × 720. Mesa's independent GLX probe reported software llvmpipe on this display. The Vulkan loader was given the local lavapipe ICD. These measurements describe a virtual software-rendered setup. They cannot establish native Linux desktop performance.

## Where resident memory went

The [untraced samples](measurements/linux-p1-residency.json) come from one untouched child per configuration. Totals were stable within each process at 1, 5, 15 and 30 seconds after its X11 window became viewable. The table reports the 30-second snapshots. All numbers are bytes.

| Requested mask | RSS | Private | Shared | Graphics and LLVM images within RSS |
| --- | ---: | ---: | ---: | ---: |
| Default | 158,601,216 | 79,716,352 | 78,884,864 | 82,542,592 |
| OpenGL | 146,710,528 | 67,035,136 | 79,675,392 | 77,627,392 |
| Vulkan | 134,041,600 | 66,027,520 | 68,014,080 | 70,021,120 |

The [mapping counter](../tests/profile_linux.py) adds resident pages in the child’s [Linux smaps](https://docs.kernel.org/filesystems/proc.html). Private includes clean and dirty private pages. Shared is RSS less private. Sharing depends on other processes mapping the same pages, so the private split can change between sessions. Graphics and LLVM image pages overlap the private and shared columns. Subtracting the Vulkan trial from the default yields a 24,559,616-byte RSS difference. A single process per mask does not bound variation between launches.

## Heap allocation attribution

The [Heaptrack series](measurements/linux-p1-heap.json) used three fresh children. Each remained untouched for 30 seconds after its window became viewable and exited normally. After each exit, the [parser](../tests/linux_heap.py) replayed the trace to identify the first clock tick at or after 29 seconds from trace start. That tick preceded the close request. The module columns report outstanding allocation requests in bytes at that tick.

| Requested mask | Live heap | Mesa lavapipe | Mesa Gallium | Linked application | Whole-run peak heap |
| --- | ---: | ---: | ---: | ---: | ---: |
| Default | 79,235,922 | 45,648,313 | 29,714,194 | 2,130,162 | 79,237,224 |
| OpenGL | 53,143,356 | 0 | 49,207,440 | 2,134,190 | 58,672,315 |
| Vulkan | 49,273,364 | 45,644,985 | 0 | 2,129,021 | 49,274,666 |

The two Mesa groups account for 75,362,507 bytes or 95.1% of the default live heap. OpenGL alone reduced live heap by 26,092,566 bytes and Vulkan alone by 29,962,558. The linked application group stayed near 2.13 MB in each case. Smaller groups such as X11, the Vulkan loader, LLVM and runtime code are included in the raw totals. The masks identify which backends could be tried. Loading a library does not identify the presenting adapter.

The parser replays [Heaptrack 1.5.0 interpreted records](https://github.com/KDE/heaptrack/blob/v1.5.0/src/interpret/heaptrack_interpret.cpp). Each request is counted once against the module nearest the allocator, stepping past runtime wrappers when caller information exists. A free subtracts the original size from the same group. Static Rust dependencies and app code share one stripped executable. This method cannot split their individual costs. It also cannot measure unused allocator capacity, all direct mappings or GPU memory. Requested bytes can include untouched pages. Do not add these totals to RSS. The peak in each replay matched the sum of the corresponding `heaptrack_print -m 0 --flamegraph-cost-type peak` collapsed stacks exactly. Only aggregate counts were retained.

## Warm response

The [60 observations](measurements/linux-p1-timings.json) use 20 blocks of three processes. The script cycles all six orders three times. The last two blocks both begin with default, giving it eight first positions and each other mask six. One untimed calibration per mask verifies a reversible F6 focus change and compares all RGB channels of both initial and focused clients against the default. All differences were zero. Timed trials poll the Home region every 5 ms and require the calibrated initial and focused pixels. A Windows idle-memory observation shared the host. The timing series ran outside the concurrent build window.

| Requested mask | X11 viewable p50 / p95, ms | Initial Home p50 / p95, ms | Focus after F6 p50 / p95, ms |
| --- | ---: | ---: | ---: |
| Default | 27.682 / 30.448 | 86.580 / 99.362 | 99.344 / 118.075 |
| OpenGL | 28.036 / 34.796 | 85.283 / 97.316 | 95.232 / 111.222 |
| Vulkan | 27.646 / 30.525 | 75.479 / 91.523 | 87.992 / 107.309 |

Timings start immediately before process creation and include polling, focus and capture overhead. Percentiles use nearest ranks 10 and 19. Within blocks, Vulkan reached the focused capture earlier than default in 19 of 20 trials, with a median difference of −11.4115 ms and median absolute deviation of 2.956 ms. OpenGL was earlier in 18 of 20, with a median difference of −5.950 ms and deviation of 4.5235 ms. These paired statistics average the two central values. Timings use warm caches and X11 client pixels. The cold-start and medium-folder gates remain open.

## Failures and controls

These observations predate the [Linux shutdown repair](LINUX_SHUTDOWN.md). The follow-up reproduced both signal types under controlled conditions and tested the fix against the original build.

- **Unresolved shutdown failure.** The [first idle series](measurements/linux-p1-pilots.json) stopped on SIGSEGV after the harness requested an ordinary window close. That early harness did not identify the failing mask. It retained no partial memory results. We added per-mask error reporting and restarted the series from scratch with the same release and arguments. All three direct 30-second observations, three instrumented runs and [six additional delayed close checks](measurements/linux-p1-shutdown.json) completed normally. The failure remains open. The evidence cannot establish whether the cause is in app, toolkit, runtime or driver teardown.
- **WSL graphics bridge.** An independent `glxinfo -B` probe on a fresh private Xvfb reported accelerated Direct3D 12 on Intel UHD 770 when given `GALLIUM_DRIVER=d3d12`. In one child-only OpenGL pilot, Direct3D 12 and DXCore libraries were mapped, F6 changed the Home row and a second F6 restored it. The process aborted on close with SIGABRT. We stopped testing this path. It was excluded from the driver and all comparisons. We did not connect to an existing WSLg display. No core dumps were collected.
- **Softpipe.** The first short probe saw no transition after 350 ms. A separate longer probe saw a reversible change, but a subsequent full-client calibration failed. We corrected the image comparison to ignore X11 padding and restarted the three main modes. In the [separate RGB diagnostic](measurements/linux-p1-softpipe.json), softpipe still differed in 19,064 initial and 19,118 focused channels after up to ten seconds, with a maximum channel difference of 58. It failed all three Home references. Its performance is excluded.
- **Worker count.** A short child-only pilot set [Mesa's LP_NUM_THREADS](https://docs.mesa3d.org/envvars.html) to 2 with the default mask. Its early working set was 159,830,016 bytes. The corresponding instrumented peak was 78,950,414 bytes versus 79,396,008 in an independent short default pilot. This short check during other host work does not establish an improvement. The formal series inherits no worker override.

The actionable upstream question is whether WarpUI can defer initialization of unused backends until needed, preserving the same fallback sequence. The pinned toolkit [constructs the enabled instance](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/rendering/wgpu/mod.rs#L33-L61) and [enumerates adapters before choosing a device](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/rendering/wgpu/resources.rs#L282-L321). A production change must preserve recovery when an adapter cannot initialize. First reproduce the delayed close issue with named backend diagnostics on a dedicated test host. Repeat memory and presentation traces on native Linux hardware before generalizing these results.

One shutdown path merits a targeted trace on an isolated reproduction. For an initialized GPU window, WarpUI's [close handler](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/windowing/winit/event_loop/mod.rs#L1484-L1501) calls [`drop_renderer`](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/windowing/winit/window.rs#L903-L921). That releases rendering resources and [resets the shared wgpu instance](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/rendering/wgpu/mod.rs#L18-L30). The [native initializer](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/rendering/wgpu/mod.rs#L114-L129) starts a new thread and waits for the lock signal. It drops the [thread handle](https://doc.rust-lang.org/stable/std/thread/struct.JoinHandle.html) without waiting for initialization to finish. Checking the order of initialization, driver teardown and final process exit could narrow the investigation. This source path alone cannot explain either failure.

## Reproduction

Use a trusted Ubuntu 26.04 amd64 workspace, Python 3.11+, Python Xlib 0.33, Xvfb, xauth, D-Bus and the accepted executable. Supply `FERRIC_BUILD` as the absolute path of a private build directory containing `target/release/ferric-app`. The X11 checks require the local core pattern `core` and a zero soft core limit. The reference system already satisfied both conditions. No OS settings were changed.

The [backend driver](../tests/linux_backends.py) allows only the accepted digest, an empty private Xvfb and a fixed application path. It clears ambient backend options by constructing the child environment from an allowlist. OpenGL receives `WGPU_BACKEND=gl`, Vulkan receives `WGPU_BACKEND=vulkan` and default receives neither. The isolated diagnostic uses `GALLIUM_DRIVER=softpipe` on OpenGL. Inputs are directed to the verified child window. Warm times, idle residency and instrumented allocations are separate runs.

Run each command separately from the repository root. The private test host supplied Python Xlib through `$FERRIC_BUILD/deps/usr/lib/python3/dist-packages`. Use the system package if already present.

```sh
export CARGO_TARGET_DIR="$FERRIC_BUILD/target"
xvfb-run -a -s '-screen 0 1280x1024x24 -nolisten tcp -dpi 96' dbus-run-session -- python3 -B tests/linux_backends.py timings
xvfb-run -a -s '-screen 0 1280x1024x24 -nolisten tcp -dpi 96' dbus-run-session -- python3 -B tests/linux_backends.py memory
xvfb-run -a -s '-screen 0 1280x1024x24 -nolisten tcp -dpi 96' dbus-run-session -- python3 -B tests/linux_backends.py shutdown
xvfb-run -a -s '-screen 0 1280x1024x24 -nolisten tcp -dpi 96' dbus-run-session -- python3 -B tests/linux_backends.py softpipe
```

The shutdown check stops at the first abnormal close, emits the partial status list and fails. The softpipe command reports visual differences. Successful execution of that diagnostic alone does not mean the pixels matched.

### Private profiler tools

The reference run checked the Ubuntu archive signature on the local Resolute `InRelease` with `gpgv` and `/usr/share/keyrings/ubuntu-archive-keyring.gpg`. It compared each complete uncompressed amd64 package index to the signed sizes and SHA-256 values. The main index digest was `92eb335c0ed27983d41a5a0efdf0edce3e67bfa34e8e987af9df260ca72d9bf9` and universe was `9c009342905706a05822f6e751f5b1ac34b687f054bfca9a0a652178445fc44c`.

Use the exact package paths in those verified indexes under `https://archive.ubuntu.com/ubuntu/`. Verify each archive size and SHA-256 before private extraction. The required versions were `heaptrack` and `libheaptrack` 1.5.0+dfsg1-6ubuntu1, `libdw1t64` 0.194-4, and `libboost-filesystem1.90.0`, `libboost-iostreams1.90.0` and `libboost-program-options1.90.0` 1.90.0-6ubuntu1. The independent GLX check used `mesa-utils-bin` 9.0.0-2build1. Extract each verified archive with `dpkg-deb -x` under `$FERRIC_BUILD/phase1-linux-profiler/deps`. Keep the profiler directory owner-only. No package installation, maintainer scripts or elevated privileges are needed.

```sh
(cd tests && python3 -B -m unittest linux_backends linux_heap)
xvfb-run -a -s '-screen 0 1280x1024x24 -nolisten tcp -dpi 96' dbus-run-session -- python3 -B tests/linux_heap.py
```

The driver checks the tools, private library directory and library digests. It uses the [Heaptrack launch mechanism](https://github.com/KDE/heaptrack/blob/v1.5.0/src/track/heaptrack.sh.cmake) only in the child it creates. It never attaches to another process. Interpreters receive no inherited preload or remote symbol settings. Temporary traces and collapsed stacks stay in a private temporary directory and are removed before aggregate JSON is printed. The security review independently verified the signed indexes, seven downloads, extracted tools and measurement totals.

## Linux release size experiment

The [three-profile comparison](measurements/linux-p1-size.json) set Cargo's optimization level for the whole release profile in each build process. All builds use Rust 1.101.0, the same locked application sources, fat LTO, one codegen unit, unwinding, symbol stripping and path remaps. The [driver](../tests/linux_size_profiles.py) pins all three executable digests and keeps the default graphics settings. Each build passed the private-path scan and 14 CLI rejection checks. Both full-window calibrations matched the accepted build in every RGB channel, before and after F6. All 66 GUI children closed normally.

| Level | Stripped bytes | ELF `.text` bytes | First Home p50 / p95, ms | After F6 p50 / p95, ms | RSS at 30 s, bytes |
| --- | ---: | ---: | ---: | ---: | ---: |
| `3` | 17,468,720 | 13,411,606 | 92.516 / 108.678 | 106.603 / 124.463 | 157,851,648 |
| `s` | 13,698,104 | 9,851,574 | 92.051 / 114.149 | 106.006 / 128.904 | 155,668,480 |
| `z` | 12,628,152 | 8,277,542 | 99.197 / 114.822 | 113.012 / 128.867 | 155,127,808 |

The 20 warm blocks used all six orders with each level in each position six or seven times. A Windows link and idle observation may have overlapped the start of these trials. Both times start before process creation. The paired median difference in time to focused capture relative to `3` was +0.747 ms for `s` (median absolute deviation 3.218 ms, earlier in 8 blocks) and +6.467 ms for `z` (deviation 2.6275 ms, earlier in 1 block). Each level used one separate untouched Home process for all four RSS samples. Graphics and LLVM mappings alone exceeded 82 MB in every sample.

**Keep `3` for this release.** `s` saved 3,770,616 bytes with an inconclusive timing difference. Reconsider it if a representative workload confirms throughput. `z` saved 4,840,568 bytes but delayed the focused capture in 19 of 20 blocks and remained 628,152 bytes above the 12 MB stretch target. Neither profile resolved the memory overrun.

Use the same private setup described above with a populated Cargo cache. Read section sizes with `size -A`. These commands leave the accepted target intact.

```sh
(
  set -eu
  umask 077
  FERRIC_EXPERIMENT=$(mktemp -d "$FERRIC_BUILD/p1-opt-XXXXXXXX")
  export FERRIC_EXPERIMENT
  flags=$(python3 -I -c 'import runpy; h=runpy.run_path("scripts/build-release.py"); print(h["encoded_flags"](h["mappings"]()))')
  for level in s z
  do
    dest="$FERRIC_EXPERIMENT/$level"
    CARGO_TARGET_DIR="$dest" CARGO_BUILD_BUILD_DIR="$dest" CARGO_ENCODED_RUSTFLAGS="$flags" \
      CARGO_PROFILE_RELEASE_OPT_LEVEL="$level" timeout --kill-after=20s 710s cargo build --release --frozen -p ferric-app --jobs 6
  done
  timeout --kill-after=10s 260s xvfb-run -a -s '-screen 0 1280x1024x24 -nolisten tcp -dpi 96' dbus-run-session -- python3 -B tests/linux_size_profiles.py
)
```
