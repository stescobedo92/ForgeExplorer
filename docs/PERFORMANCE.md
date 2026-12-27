# Performance and size

## Phase 0 scope

The application opens a single WarpUI welcome window. It has no folder model, file operations or benchmark targets yet. Binary size is the only product budget measurable with this surface. A responsive native window alone does not establish that the first frame has been painted or that input has been handled.

The reference machine runs Windows 11 Pro 10.0.26300 on a Core i9-12900K with 16 cores, 24 logical processors, 31.75 GiB visible RAM and a Samsung 980 PRO 1 TB NVMe drive. The display uses Intel UHD Graphics 770, driver 31.0.101.3959, at 1920 × 1080 and 60 Hz. Linux observations use Ubuntu 26.04.1 under WSL2 on the same computer, kernel 6.18.58.1-microsoft-standard-WSL2, 24 logical processors and 15.49 GiB visible RAM. WSL results describe this virtualized system only. MB is decimal throughout the budget.

## Release process

Rust 1.101.0 builds the locked workspace with `opt-level = 3`, fat link-time optimization, one codegen unit, stripped symbols and unwinding. This is the required initial profile. No comparison of `s`, `z` or `panic = "abort"` has been performed. Keep unwinding until cancellation, cleanup and error-path tests establish whether abort is safe.

Run from a trusted local workspace with Python 3.11+ and PowerShell 7.

```sh
python -I scripts/build-release.py --test
python -I scripts/build-release.py
pwsh -NoProfile -File scripts/ci/size.ps1
```

[The release driver](../scripts/build-release.py) uses Cargo's [encoded compiler flags](https://doc.rust-lang.org/cargo/reference/environment-variables.html) for this build process, overriding ambient Rust flags. It applies [source path remapping](https://doc.rust-lang.org/rustc/remap-source-paths.html) to the home directory, external Cargo and rustup homes and the workspace. It checks the executable Cargo reports. Use `--check-only` to recheck a native artifact in the default target directory or `CARGO_TARGET_DIR`. CI should run the same driver, then the size check. Each trial must retain its binary hash and toolchain version.

The initial Windows executable measured 10,657,792 bytes with zero COFF symbols, yet contained 504 UTF-8 references to the local Cargo tree and one to the checkout. The driver rejected that build. Its scan covers literal UTF-8 and UTF-16LE prefixes, including slash variants and common case variants. It cannot prove the absence of encoded strings, unlisted paths, alternate spellings or private information in debugging files. Keep PDBs and Cargo reports out of release packages. No claim of byte-for-byte reproducibility has been tested.

## Measurements

### Executable sizes

| Platform | Stripped bytes | 20 MB target | 12 MB stretch |
| --- | ---: | --- | --- |
| Windows 11 x86-64, MSVC | 10,660,352 | 9,339,648 below | 1,339,648 below |
| Ubuntu 26.04.1 x86-64, WSL2 | 15,313,592 | 4,686,408 below | 3,313,592 above |
| macOS and all ARM64 targets | Unmeasured | Pending native build | Pending native build |

Windows SHA-256 is `7d2e64c674f80b9645bd5a1cf7dde6eec04a435179812435abb8b1fdee18ea03`. LLVM reported zero COFF symbols and a basename-only CodeView reference to `ferric_app.pdb`. The raw file consists of 1,024 header bytes, 8,080,896 bytes of `.text`, 2,294,272 of `.rdata`, 4,608 of `.data`, 244,736 of `.pdata` and 34,816 of `.reloc`. The private path scan passed. A second count found zero local profile or workspace references, 503 remapped home prefixes and one remapped checkout prefix.

Linux SHA-256 is `e21922602d34b9099b3ac17cfede1caa02134be4dab6324af8dce307d5cee4cd`. The executable is a stripped, dynamically linked x86-64 ELF PIE. Its largest sections include 11,604,133 bytes of `.text`, 1,344,076 bytes of `.rodata`, 898,120 bytes of `.eh_frame` and 511,200 bytes of `.rela.dyn`. The private path scan passed.

For the Linux stretch gap, use a symbolized diagnostic companion build to attribute the code and read-only data before testing feature reductions. Investigate redundant graphics backends and unused asset decoders against the supported hardware matrix. Compare every change with the same release profile, startup, graphics and safety tests. No reduction is claimed. Preserve fallbacks, unwinding and input checks unless evidence establishes a safe alternative.

The first Windows prototype before lifecycle and privacy fixes was 10,657,792 bytes. The initial Linux prototype was 15,315,896 bytes. These historical measurements establish a baseline only. The revisions also change window behavior, so a difference between them and a later build cannot be attributed solely to remapping.

Use the following commands to inspect a Windows build with the pinned toolchain's `llvm-tools-preview` component.

```powershell
$llvm = Join-Path (rustc --print sysroot) 'lib/rustlib/x86_64-pc-windows-msvc/bin'
& "$llvm/llvm-readobj.exe" --file-headers --sections target/release/ferric-app.exe
Get-FileHash -Algorithm SHA256 -LiteralPath target/release/ferric-app.exe
```

For Linux use `file`, `stat -c %s`, `sha256sum` and `size -A` on `target/release/ferric-app` under the selected target directory. ELF section sizes can include zero-initialized storage without an on-disk payload. Compare actual file lengths to the cap.

### Dependency graph

The locked graph below counts distinct package IDs reported by `cargo tree`, including the executable itself. It is platform-specific dependency evidence. The macOS row comes from Cargo resolution on Windows and supplies no macOS binary measurement.

| x86-64 target | Normal edges | Normal and build edges |
| --- | ---: | ---: |
| Windows MSVC | 322 | 343 |
| Linux GNU | 375 | 393 |
| macOS | 244 | 265 |

Repeat for each triple with `cargo tree --locked -p ferric-app --target x86_64-pc-windows-msvc --edges normal --prefix none --format '{p}'`. Remove trailing ` (*)` markers and count unique lines. Repeat with `--edges normal,build`. Compiler plug-ins may appear along normal edges. These counts do not measure runtime library loads.

### Compile cost

The first Linux x86-64 build ran on 2026-12-26 at 23:38:48 UTC, with concurrent Windows build activity. `cargo build --release --locked --timings -p ferric-app` used six jobs, 534 build units and zero fresh units. Cargo reported 330.2 s wall time. This records the first welcome-window build before the final lifecycle changes. To repeat, use a fresh private target directory, this profile and the same remaps. Inspect the local Cargo timing report under `cargo-timings/`. Its source paths must remain private.

| Selected Linux build units | Cargo wall duration |
| --- | ---: |
| ferric-app, including final link | 142.52 s |
| warpui 0.0.0 | 44.76 s |
| warpui_core 0.1.0 | 34.76 s |
| naga 30.0.2 | 32.10 s |
| wgpu-core 30.0.2 | 30.12 s |
| winit 0.30.13 | 15.50 s |
| image 0.25.10 | 14.84 s |
| wgpu 30.0.2 | 7.73 s |
| cosmic-text 0.12.0 | 6.01 s |
| font-kit 0.12.0 | 1.23 s |
| rstar 0.14.0 | 0.42 s |
| ferric-ui | 0.39 s |
| tracing 0.1.45 | 0.25 s |
| Each of the seven local compatibility packages | 0.07–0.10 s |
| pathfinder_color 0.5.0 | 0.06 s |

Build units overlap. Their durations cannot be added to predict a speedup. Fat LTO combines and discards code across crate boundaries. A compiled library archive contains metadata and intermediate code, so its file length cannot establish marginal executable bytes. Inspect `cargo tree --locked -p ferric-app -e features` and the linked sections before requesting any new dependency. Compare two otherwise identical real builds to establish the effect of a feature change.

### Windows baseline

The [20 raw observations](measurements/windows-hello-baseline.json) are from the initial path-remapped Windows executable `7d2e64c6…ea03`, using PowerShell 7.7.0. The priming run and every measured child exited normally. The digest matched before and after sampling.

| Welcome window observation | Minimum | p50 | p95 | Maximum |
| --- | ---: | ---: | ---: | ---: |
| Warm start to responsive titled window, ms | 87.220 | 241.186 | 320.361 | 322.069 |
| Working set one second later, bytes | 150,003,712 | 150,716,416 | 152,883,200 | 152,965,120 |

Two warm launches exceeded 300 ms. All 20 working sets exceeded 80 MB, even before adding a folder model. Treat startup and memory as open performance risks. The actual cold interactive and one-tab medium-folder tests are still pending. Profile initialization and allocations separately, including font discovery and graphics resource creation. Distinguish private allocations from mapped and shared pages while keeping total RSS as the acceptance metric. Re-run the same probe and record the true workload before claiming a fix.

`pwsh -NoProfile -File scripts/measure-windows.ps1` opens a priming window followed by 20 measured launches on an interactive Windows desktop. It starts a monotonic timer before process creation and polls every 5 ms for a responsive main window titled **Ferric Files**. It samples the process working set one second later, requests closure and requires exit code zero. It fails on a timeout, failed launch, abnormal exit or changed executable. The JSON output includes all samples and SHA-256. The nearest ranks for p50 and p95 are the 10th and 19th ordered values. These are warm-cache observations subject to polling and scheduler delays. The working set includes shared resident pages.

### Residency and graphics profile

With `-Residency`, the [same script](../scripts/measure-windows.ps1) samples one untouched child after 1, 5, 15 and 30 seconds. It requests [Windows process counters](https://learn.microsoft.com/en-us/windows/win32/wmisdk/accessing-wmi-preinstalled-performance-classes) only for that process ID. Nonprivate bytes are total working set minus private working set. This includes shareable pages regardless of how many processes actually reference them. Private committed bytes can include memory outside the working set.

At 30 seconds, the [baseline sample](measurements/windows-residency-baseline.json) measured 136,556,544 resident bytes, with 58,339,328 private and 78,217,216 nonprivate. The peak working set was 152,850,432 bytes. Private commit measured 86,253,568 bytes.

The [backend profile](measurements/windows-backends.json) records five successive launches of that same baseline executable, one per configuration. Run the script with `-BackendProfile` to repeat. Only the launched process receives the requested `WGPU_BACKEND` override. The default comparison clears both backend and presentation overrides for that child. The final variant also sets `WARP_USE_DIRECT_COMPOSITION=0`. Three seconds after responsiveness the script samples memory and captures a restricted list of graphics module names and mapped image sizes. The latter are virtual sizes and must not be counted as resident memory.

| Backend request | RSS bytes | Private resident bytes | Private committed bytes | Loaded modules |
| --- | ---: | ---: | ---: | ---: |
| Default | 150,069,248 | 73,994,240 | 104,386,560 | 65 |
| DirectX 12 | 65,331,200 | 20,791,296 | 304,766,976 | 63 |
| Vulkan | 347,734,016 | 288,395,264 | 320,897,024 | 55 |
| OpenGL | 131,379,200 | 68,067,328 | 89,264,128 | 53 |
| DirectX 12 with composition disabled | 64,831,488 | 20,459,520 | 304,226,304 | 63 |

The unrestricted process mapped the Vulkan loader and Intel Vulkan driver alongside D3D12 and OpenGL modules. Neither Vulkan module appeared in the DirectX 12 samples. The DirectX 12 sample had 84,738,048 fewer resident bytes and 200,380,416 more private committed bytes than the unrestricted sample. The observations describe one driver and one workload. Loaded images alone cannot identify the presenting adapter or attribute all memory to it.

WarpUI selects [enabled backends during instance construction](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/rendering/wgpu/mod.rs#L33-L61). Its [backend mask](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/rendering/wgpu/mod.rs#L149-L152) uses the [wgpu environment parser](https://docs.rs/wgpu-types/30.0.2/wgpu_types/struct.Backends.html#method.from_env). A preferred backend affects ordering [after enumeration](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/rendering/wgpu/resources.rs#L282-L321). Restricting the mask changes which adapters can be tried at all. Keep a recovery path for unsupported hardware.

WarpUI flags [this Intel UHD 770 with DirectX 12 or Vulkan](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/rendering/wgpu/resources.rs#L526-L539) for a known presentation risk and [lowers their priority](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/rendering/wgpu/resources.rs#L786-L789). A legible frame and lower RSS leave frame pacing, fallback behavior and commit pressure to be checked before making a performance claim.

**Decision.** Retain WarpUI's default adapter selection. The memory result alone does not justify disabling the other backends. No production backend change or budget exception was made.

**Next experiment.** On the same binary, alternate the default and DirectX 12 configurations in isolated child processes. Record adapter selection, first presentation, acknowledged input and presentation intervals during a fixed redraw workload. Profile startup CPU and private allocations by stack. Capture both working set and committed bytes at 1, 5, 15 and 30 seconds. Repeat on a second GPU and test recovery when the preferred backend cannot initialize. Use the results to identify avoidable startup allocations while retaining a working fallback. Keep this experiment separate from the 20 genuine cold runs and the folder memory gate.

## Budget checks for subsequent gates

| Release metric | Required result | Measurement protocol |
| --- | --- | --- |
| Cold start to interactive window | ≤ 300 ms, p50 and p95 over 20 runs | Start one fresh process per cold machine session. Use the same display and dataset. Time process creation to the first presented frame with an acknowledged synthetic input. Record individual samples and nearest ranks. |
| Idle memory | ≤ 80 MB RSS on each OS | Open one tab on a fixed medium fixture. Record the dataset count and file types. Wait for background work to settle. Sample working set on Windows or resident memory on Linux and macOS. Report the steady interval and peak separately. |
| Open 10,000 entries | First paint ≤ 100 ms and sortable ≤ 500 ms | Time navigation intent to first presented populated frame and to the complete sortable model. Generate fixtures outside the timed region. |
| Open 100,000 entries | First paint ≤ 150 ms, no stall over 50 ms, scrolling at display refresh | Stream batches. Record frame presentation and event-loop heartbeat under continuous scrolling, including the longest input stall and dropped frames. Count laid-out rows and bound them by viewport size. |
| Sort 100,000 entries | ≤ 200 ms on a worker | Time the same shuffled snapshot and comparator from dispatch to published index. Verify order and sample foreground latency. |
| Recursive search of 100,000 files | First match ≤ 200 ms and cancellation ≤ 100 ms | Use a deterministic tree and known match locations. Time request to first presented result and cancellation request to worker acknowledgement. Verify stale batches are discarded. |
| Copy throughput | ≥ 90% of host file manager | Alternate paired trials on the same volumes, files, cache state and verification policy. Divide completed bytes by elapsed time, verify the result, and report the throughput ratio. |
| Stripped executable | ≤ 20,000,000 bytes, stretch ≤ 12,000,000 | Measure the exact on-disk executable on each OS. Inspect section sizes and feature graph. Document every excess MB, the proposed change and before/after evidence. |
| Installer and portable packages | Report each platform and format | Weigh the actual archives and installers separately. Compare their contents with the approved manifest. Exclude bundled runtimes. |

The [fixture generator](../scripts/fixtures.rs) supplies flat 10k and 100k presets. Recursive and medium-folder fixtures are still required. Criterion targets are planned for enumeration, sorting, filtering, search, icon lookup, thumbnail processing and operation planning. CI needs agreed regression thresholds and stored baselines before it can enforce those measurements. The current benchmark smoke command alone supplies no benchmark evidence.

Measure visible-only list and grid rendering, bounded queues, cancellation, cache hit rates, memory limits and lazy metadata access. Check for blocking I/O on the foreground thread. Profile a representative release workload with Windows Performance Analyzer, Linux perf or Instruments before optimizing. Retest the same workload and all affected security checks afterward.
